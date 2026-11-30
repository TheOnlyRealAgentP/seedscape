//! Seedscape engine: Minecraft world generation (26.x data-driven noise router, aquifers,
//! material rules), jigsaw structures from the game's templates, and chunk meshing with the
//! game's block models. Built for wasm32 with a plain C ABI (no bindgen):
//! the page hands over the data it downloaded from Mojang, then asks for chunks and layouts.
pub mod aquifer;
pub mod biome;
pub mod biome_tables;
pub mod blocks;
pub mod data;
pub mod density;
pub mod features;
pub mod mesh;
pub mod models;
pub mod noise;
pub mod rng;
pub mod structures;
pub mod surface;
pub mod world;

use serde_json::{json, Value};

pub struct Engine {
    pub data: data::Data,
    pub reg: blocks::Registry,
    pub models: models::Models,
    pub kinds: mesh::Kinds,
    pub structs: structures::Structures,
    pub world: Option<world::World>,
    pub world_key: (i64, i32, bool),
    /// 0 off, 1 ores and structures, 2 structures only
    pub xray: u8,
    pub out: Option<mesh::Output>,
    pub text: Vec<u8>,
    pub pending_files: Vec<(String, Vec<u8>)>,
}

impl Engine {
    pub fn new(bundle: &str) -> Result<Engine, String> {
        Ok(Engine {
            data: data::Data::from_bundle(bundle)?,
            reg: blocks::Registry::new(),
            models: models::Models::new(),
            kinds: mesh::Kinds::new(),
            structs: structures::Structures::new(),
            world: None,
            world_key: (0, 99, false),
            xray: 0,
            out: None,
            text: vec![],
            pending_files: vec![],
        })
    }
    pub fn set_world(&mut self, seed: i64, dim: i32, large: bool) -> Result<(), String> {
        if self.world.is_some() && self.world_key == (seed, dim, large) {
            return Ok(());
        }
        self.world = Some(world::World::new(&self.data, &mut self.reg, seed, dim, large)?);
        self.world_key = (seed, dim, large);
        Ok(())
    }
    pub fn chunk(&mut self, cx: i32, cz: i32, cut: Option<i32>, pieces: &[Value]) -> Result<(), String> {
        let w = self.world.as_mut().ok_or("no world")?;
        let o = mesh::build(&self.data, &mut self.reg, &mut self.models, &mut self.kinds, &mut self.structs, w, cx, cz, cut, pieces, self.xray);
        self.out = Some(o);
        Ok(())
    }
    /// Building plan for the structure the map shows at block (x, z).
    pub fn layout(&mut self, key: &str, x: i32, z: i32, lenient_always: bool) -> Result<Value, String> {
        let w = self.world.as_mut().ok_or("no world")?;
        let (cx, cz) = (x.div_euclid(16), z.div_euclid(16));
        let mut cands: Vec<&str> = match key {
            "village" => vec!["village_plains", "village_desert", "village_savanna", "village_snowy", "village_taiga"],
            "outpost" => vec!["pillager_outpost"],
            "ancient_city" => vec!["ancient_city"],
            "trail_ruins" => vec!["trail_ruins"],
            "trial_chambers" => vec!["trial_chambers"],
            "bastion" => vec!["bastion_remnant"],
            _ => vec![],
        };
        if cands.len() > 1 {
            // the game tries a set's structures in weighted random order and keeps the first that fits
            let mut r = rng::JavaRandom::large_feature(w.seed, cx, cz);
            let mut left = cands.clone();
            let mut order = vec![];
            while !left.is_empty() {
                let k = r.next_int_bound(left.len() as i32) as usize;
                order.push(left.remove(k));
            }
            cands = order;
        }
        for id in &cands {
            if let Some(v) = self.structs.assemble(&self.data, &mut self.reg, w, id, cx, cz, false) {
                return Ok(v);
            }
        }
        if lenient_always || cands.len() == 1 {
            for id in &cands {
                if let Some(v) = self.structs.assemble(&self.data, &mut self.reg, w, id, cx, cz, true) {
                    return Ok(v);
                }
            }
        }
        Ok(json!({ "pieces": [] }))
    }
}

// ---------------- C ABI ----------------
static mut ENG: Option<Engine> = None;
#[allow(static_mut_refs)]
fn eng() -> Option<&'static mut Engine> {
    unsafe { ENG.as_mut() }
}
static mut TEXT: Vec<u8> = Vec::new();
#[allow(static_mut_refs)]
fn set_text(s: &str) -> i32 {
    unsafe {
        TEXT = s.as_bytes().to_vec();
        TEXT.len() as i32
    }
}
unsafe fn slice<'a>(p: *const u8, n: usize) -> &'a [u8] {
    if n == 0 { &[] } else { std::slice::from_raw_parts(p, n) }
}

#[no_mangle]
pub extern "C" fn alloc(n: usize) -> *mut u8 {
    let mut v = Vec::<u8>::with_capacity(n.max(1));
    let p = v.as_mut_ptr();
    std::mem::forget(v);
    p
}
#[no_mangle]
pub unsafe extern "C" fn dealloc(p: *mut u8, n: usize) {
    drop(Vec::from_raw_parts(p, 0, n.max(1)));
}
#[no_mangle]
#[allow(static_mut_refs)]
pub extern "C" fn text_ptr() -> *const u8 {
    unsafe { TEXT.as_ptr() }
}

/// Hand over the JSON data bundle. Returns 0 on success, else the error text length.
#[no_mangle]
pub unsafe extern "C" fn eng_init(p: *const u8, n: usize) -> i32 {
    let s = String::from_utf8_lossy(slice(p, n)).into_owned();
    match Engine::new(&s) {
        Ok(mut e) => {
            let slot = &mut *std::ptr::addr_of_mut!(ENG);
            if let Some(old) = slot.take() {
                e.data.nbt = old.data.nbt;
            }
            *slot = Some(e);
            0
        }
        Err(e) => set_text(&e),
    }
}
/// Add a binary file (structure template) by path.
#[no_mangle]
pub unsafe extern "C" fn eng_add_file(np: *const u8, nn: usize, dp: *const u8, dn: usize) -> i32 {
    let name = String::from_utf8_lossy(slice(np, nn)).into_owned();
    let bytes = slice(dp, dn).to_vec();
    match eng() {
        Some(e) => {
            e.data.nbt.insert(name, bytes);
            0
        }
        None => 1,
    }
}
#[no_mangle]
pub extern "C" fn eng_set_world(seed_lo: u32, seed_hi: u32, dim: i32, large: i32) -> i32 {
    let seed = ((seed_hi as u64) << 32 | seed_lo as u64) as i64;
    match eng() {
        Some(e) => match e.set_world(seed, dim, large != 0) { Ok(()) => 0, Err(s) => set_text(&s) },
        None => set_text("engine not initialised"),
    }
}
/// Build a chunk mesh. `cut` = i32::MIN for none; pieces is a JSON array. Returns 0 or error length.
#[no_mangle]
pub unsafe extern "C" fn eng_chunk(cx: i32, cz: i32, cut: i32, pp: *const u8, pn: usize) -> i32 {
    let pieces: Vec<Value> = if pn == 0 { vec![] } else { serde_json::from_slice(slice(pp, pn)).unwrap_or_default() };
    match eng() {
        Some(e) => match e.chunk(cx, cz, if cut == i32::MIN { None } else { Some(cut) }, &pieces) { Ok(()) => 0, Err(s) => set_text(&s) },
        None => set_text("engine not initialised"),
    }
}
/// X-ray meshing for the following chunks: 0 off, 1 ores and structures, 2 structures only.
#[no_mangle]
pub extern "C" fn eng_set_xray(on: i32) {
    if let Some(e) = eng() {
        e.xray = on.clamp(0, 2) as u8;
    }
}
/// Output arrays of the last chunk: layer 0..3 (opaque, cut-out, translucent, ghost) and 9 for
/// the column heights; which 0 positions 1 uvs 2 colours 3 indices.
#[no_mangle]
pub extern "C" fn out_ptr(layer: usize, which: usize) -> *const u8 {
    let o = match eng().and_then(|e| e.out.as_ref()) { Some(o) => o, None => return std::ptr::null() };
    if layer == 9 {
        return o.heights.as_ptr() as *const u8;
    }
    let l = &o.layers[layer.min(3)];
    match which { 0 => l.p.as_ptr() as *const u8, 1 => l.uv.as_ptr() as *const u8, 2 => l.c.as_ptr() as *const u8, _ => l.i.as_ptr() as *const u8 }
}
#[no_mangle]
pub extern "C" fn out_len(layer: usize, which: usize) -> usize {
    let o = match eng().and_then(|e| e.out.as_ref()) { Some(o) => o, None => return 0 };
    if layer == 9 {
        return o.heights.len();
    }
    let l = &o.layers[layer.min(3)];
    match which { 0 => l.p.len(), 1 => l.uv.len(), 2 => l.c.len(), _ => l.i.len() }
}
#[no_mangle]
pub extern "C" fn out_sky() -> u32 {
    eng().and_then(|e| e.out.as_ref()).map(|o| o.sky).unwrap_or(0x78a7ff)
}
/// Structure layout as JSON text (read with text_ptr). Returns the text length, or -len on error.
#[no_mangle]
pub unsafe extern "C" fn eng_layout(kp: *const u8, kn: usize, x: i32, z: i32, lenient: i32) -> i32 {
    let key = String::from_utf8_lossy(slice(kp, kn)).into_owned();
    match eng() {
        Some(e) => match e.layout(&key, x, z, lenient != 0) {
            Ok(v) => set_text(&v.to_string()),
            Err(s) => -set_text(&s),
        },
        None => -set_text("engine not initialised"),
    }
}
#[no_mangle]
pub extern "C" fn eng_base_height(x: i32, z: i32) -> i32 {
    eng().and_then(|e| e.world.as_mut()).map(|w| w.base_height(x, z, false)).unwrap_or(0)
}
#[no_mangle]
pub extern "C" fn eng_biome(x: i32, y: i32, z: i32) -> i32 {
    eng().and_then(|e| e.world.as_mut()).map(|w| w.block_biome(x, y, z)).unwrap_or(-1)
}
