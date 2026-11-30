//! Decoration: the game's placed and configured features (trees, plants, rocks, ...) read from
//! the data pack JSON and placed with the game's per-chunk, per-feature random seeding.
//!
//! A chunk's decoration reads the terrain of the 3x3 chunks around it and may write into them,
//! so every rendered chunk collects the writes of the 9 decorations around it. Terrain for
//! decoration comes from cached "band" chunks: the noise terrain between a little below the
//! preliminary surface and well above it (the overworld), which is all surface features touch.
pub mod misc;
pub mod trees;

use crate::blocks::{Registry, AIR};
use crate::data::Data;
use crate::noise::{NoiseParams, Simplex, Stack};
use crate::rng::{JavaRandom, Rand, Xoroshiro};
use crate::world::{Chunk, World};
use serde_json::Value;
use std::collections::{HashMap, HashSet, VecDeque};
use std::rc::Rc;

pub type P = [i32; 3];

#[inline]
pub fn add(a: P, b: P) -> P {
    [a[0] + b[0], a[1] + b[1], a[2] + b[2]]
}
#[inline]
pub fn up(a: P, n: i32) -> P {
    [a[0], a[1] + n, a[2]]
}
/// Horizontal directions in the game's order (NORTH, EAST, SOUTH, WEST).
pub const HORIZ: [P; 4] = [[0, 0, -1], [1, 0, 0], [0, 0, 1], [-1, 0, 0]];
/// All directions in the game's order (DOWN, UP, NORTH, SOUTH, WEST, EAST).
pub const ALL_DIRS: [P; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
pub fn dir_name(d: P) -> &'static str {
    match d {
        [0, -1, 0] => "down",
        [0, 1, 0] => "up",
        [0, 0, -1] => "north",
        [0, 0, 1] => "south",
        [-1, 0, 0] => "west",
        _ => "east",
    }
}
pub fn dir_of(s: &str) -> P {
    match s.trim_start_matches("minecraft:") {
        "down" => [0, -1, 0],
        "up" => [0, 1, 0],
        "north" => [0, 0, -1],
        "south" => [0, 0, 1],
        "west" => [-1, 0, 0],
        _ => [1, 0, 0],
    }
}
pub fn axis_of(d: P) -> &'static str {
    if d[0] != 0 { "x" } else if d[1] != 0 { "y" } else { "z" }
}

// ---------------------------------------------------------------- random

/// `WorldgenRandom` over Xoroshiro: java.util.Random-style methods built on `next(bits)`,
/// where `next(bits)` takes the top bits of the next 64-bit output.
pub struct WgRand {
    x: Xoroshiro,
    gauss: Option<f64>,
}
impl WgRand {
    pub fn new(seed: i64) -> Self {
        WgRand { x: Xoroshiro::new(seed), gauss: None }
    }
    pub fn set_seed(&mut self, seed: i64) {
        self.x = Xoroshiro::new(seed);
        self.gauss = None;
    }
    #[inline]
    fn next(&mut self, bits: u32) -> i32 {
        (self.x.next_u64() >> (64 - bits)) as i32
    }
    pub fn int(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        if bound & (bound - 1) == 0 {
            return ((bound as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let i = self.next(31);
            let j = i % bound;
            if i.wrapping_sub(j).wrapping_add(bound - 1) >= 0 {
                return j;
            }
        }
    }
    pub fn long(&mut self) -> i64 {
        let a = self.next(32) as i64;
        let b = self.next(32) as i64;
        (a << 32).wrapping_add(b)
    }
    pub fn float(&mut self) -> f32 {
        self.next(24) as f32 * 5.9604645e-8
    }
    pub fn double(&mut self) -> f64 {
        let a = self.next(26) as i64;
        let b = self.next(27) as i64;
        ((a << 27) + b) as f64 * 1.1102230246251565e-16
    }
    pub fn boolean(&mut self) -> bool {
        self.next(1) != 0
    }
    /// `nextIntBetweenInclusive` / `Mth.nextInt`.
    pub fn between(&mut self, lo: i32, hi: i32) -> i32 {
        if lo >= hi { lo } else { self.int(hi - lo + 1) + lo }
    }
    pub fn gaussian(&mut self) -> f64 {
        if let Some(g) = self.gauss.take() {
            return g;
        }
        loop {
            let a = 2.0 * self.double() - 1.0;
            let b = 2.0 * self.double() - 1.0;
            let s = a * a + b * b;
            if s < 1.0 && s != 0.0 {
                let m = (-2.0 * s.ln() / s).sqrt();
                self.gauss = Some(b * m);
                return a * m;
            }
        }
    }
    /// `Util.shuffle`.
    pub fn shuffle<T>(&mut self, v: &mut [T]) {
        let mut i = v.len();
        while i > 1 {
            let j = self.int(i as i32) as usize;
            v.swap(i - 1, j);
            i -= 1;
        }
    }
    pub fn horizontal(&mut self) -> P {
        HORIZ[self.int(4) as usize]
    }
}

/// `Mth.sin` / `Mth.cos` (the game's 65536-entry table).
pub fn mth_sin(f: f32) -> f32 {
    let i = ((f * 10430.378) as i32) & 65535;
    (i as f64 * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32
}
pub fn mth_cos(f: f32) -> f32 {
    let i = ((f * 10430.378 + 16384.0) as i32) & 65535;
    (i as f64 * std::f64::consts::PI * 2.0 / 65536.0).sin() as f32
}

/// Iteration order of a java.util.HashSet<BlockPos> filled in this order (then stable-sorted
/// by the caller where the game sorts).
pub fn java_set_order(items: &[P]) -> Vec<P> {
    let mut seen = HashSet::new();
    let uniq: Vec<P> = items.iter().copied().filter(|p| seen.insert(*p)).collect();
    let mut cap = 16usize;
    while uniq.len() as f64 > cap as f64 * 0.75 {
        cap *= 2;
    }
    let bucket = |p: &P| -> usize {
        let h = (p[1].wrapping_add(p[2].wrapping_mul(31))).wrapping_mul(31).wrapping_add(p[0]);
        let h = h ^ ((h as u32) >> 16) as i32;
        (h as u32 as usize) & (cap - 1)
    };
    let mut idx: Vec<(usize, usize)> = uniq.iter().enumerate().map(|(i, p)| (bucket(p), i)).collect();
    idx.sort();
    idx.into_iter().map(|(_, i)| uniq[i]).collect()
}

// ---------------------------------------------------------------- terrain cache

/// Terrain of one chunk (16x16) between `lo` and `hi`; below is `below`, above is air.
pub struct Proto {
    lo: i32,
    hi: i32,
    below: u16,
    b: Vec<u16>,
}
impl Proto {
    #[inline]
    fn get(&self, lx: i32, y: i32, lz: i32) -> u16 {
        if y < self.lo {
            self.below
        } else if y >= self.hi {
            AIR
        } else {
            self.b[(((y - self.lo) * 16 + lz) * 16 + lx) as usize]
        }
    }
}

pub struct Cache {
    protos: HashMap<(i32, i32), Rc<Proto>>,
    porder: VecDeque<(i32, i32)>,
    decor: HashMap<(i32, i32), Rc<Vec<(P, u16, bool)>>>,
    dorder: VecDeque<(i32, i32)>,
    pub fx: Option<Box<Feats>>,
}
impl Cache {
    pub fn new() -> Self {
        Cache { protos: HashMap::new(), porder: VecDeque::new(), decor: HashMap::new(), dorder: VecDeque::new(), fx: None }
    }
}
const PROTO_CAP: usize = 160;
const DECOR_CAP: usize = 200;

fn proto(w: &mut World, cx: i32, cz: i32) -> Rc<Proto> {
    if let Some(p) = w.deco.protos.get(&(cx, cz)) {
        return p.clone();
    }
    let (lo, hi) = w.band(cx, cz);
    let ch: Chunk = w.fill_range(cx, cz, lo, hi, false);
    let mut b = vec![AIR; (16 * 16 * (hi - lo)) as usize];
    for y in lo..hi {
        for lz in 0..16 {
            for lx in 0..16 {
                b[(((y - lo) * 16 + lz) * 16 + lx) as usize] = ch.get(lx, y, lz);
            }
        }
    }
    let p = Rc::new(Proto { lo, hi, below: w.default_block, b });
    if w.deco.porder.len() >= PROTO_CAP {
        if let Some(k) = w.deco.porder.pop_front() {
            w.deco.protos.remove(&k);
        }
    }
    w.deco.porder.push_back((cx, cz));
    w.deco.protos.insert((cx, cz), p.clone());
    p
}

// ---------------------------------------------------------------- per-world feature data

/// Overworld biomes in the order the game's parameter list first names them (feature sorting
/// depends on it). The 26.x additions are placed at the end.
const OVERWORLD_ORDER: &[&str] = &[
    "mushroom_fields", "deep_frozen_ocean", "frozen_ocean", "deep_cold_ocean", "cold_ocean", "deep_ocean", "ocean", "deep_lukewarm_ocean",
    "lukewarm_ocean", "warm_ocean", "stony_shore", "swamp", "mangrove_swamp", "snowy_slopes", "snowy_plains", "snowy_beach", "grove",
    "snowy_taiga", "taiga", "plains", "meadow", "beach", "forest", "old_growth_spruce_taiga", "flower_forest", "birch_forest", "dark_forest",
    "savanna", "savanna_plateau", "jungle", "badlands", "desert", "wooded_badlands", "jagged_peaks", "windswept_gravelly_hills",
    "windswept_hills", "windswept_forest", "stony_peaks", "river", "frozen_river", "ice_spikes", "old_growth_pine_taiga", "sunflower_plains",
    "windswept_savanna", "old_growth_birch_forest", "pale_garden", "sparse_jungle", "bamboo_jungle", "eroded_badlands", "cherry_grove",
    "frozen_peaks", "dappled_forest", "dripstone_caves", "lush_caves", "deep_dark", "sulfur_caves",
];
const NETHER_ORDER: &[&str] = &["nether_wastes", "soul_sand_valley", "crimson_forest", "warped_forest", "basalt_deltas"];
const END_ORDER: &[&str] = &["the_end", "end_highlands", "end_midlands", "small_end_islands", "end_barrens"];

pub struct Feats {
    /// Placed features per decoration step, in the game's global order (the index seeds them).
    pub order: Rc<Vec<Vec<String>>>,
    biome_has: HashMap<String, HashSet<String>>,
    runnable: HashMap<String, bool>,
    tag_ix: HashMap<String, usize>,
    tag_sets: Vec<HashSet<String>>,
    tag_memo: Vec<Vec<u8>>,
    flags: Vec<u16>,
    noises: HashMap<String, Rc<Stack>>,
    info: Simplex,
}

/// The game's FeatureSorter: a depth-first topological order of every biome's feature list.
fn sort_features(d: &Data, biomes: &[&str]) -> Vec<Vec<String>> {
    #[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
    struct Fd {
        step: usize,
        idx: usize,
    }
    let mut index: HashMap<String, usize> = HashMap::new();
    let mut names: Vec<String> = vec![];
    let mut edges: std::collections::BTreeMap<Fd, std::collections::BTreeSet<Fd>> = Default::default();
    let mut steps = 0;
    for b in biomes {
        let list = match d.biome_features.get(*b) { Some(l) => l, None => continue };
        steps = steps.max(list.len());
        let mut seq: Vec<Fd> = vec![];
        for (j, step) in list.iter().enumerate() {
            for f in step {
                let i = *index.entry(f.clone()).or_insert_with(|| {
                    names.push(f.clone());
                    names.len() - 1
                });
                seq.push(Fd { step: j, idx: i });
            }
        }
        for k in 0..seq.len() {
            let e = edges.entry(seq[k]).or_default();
            if k + 1 < seq.len() {
                e.insert(seq[k + 1]);
            }
        }
    }
    let mut visited = HashSet::new();
    let mut inprog = HashSet::new();
    let mut out = vec![];
    fn dfs(n: Fd, edges: &std::collections::BTreeMap<Fd, std::collections::BTreeSet<Fd>>, vis: &mut HashSet<Fd>, inp: &mut HashSet<Fd>, out: &mut Vec<Fd>) -> bool {
        if vis.contains(&n) {
            return false;
        }
        if inp.contains(&n) {
            return true;
        }
        inp.insert(n);
        if let Some(s) = edges.get(&n) {
            for t in s {
                if dfs(*t, edges, vis, inp, out) {
                    return true;
                }
            }
        }
        inp.remove(&n);
        vis.insert(n);
        out.push(n);
        false
    }
    let keys: Vec<Fd> = edges.keys().copied().collect();
    for k in keys {
        if !visited.contains(&k) && dfs(k, &edges, &mut visited, &mut inprog, &mut out) {
            break; // a cycle: the game refuses to start; keep what we have
        }
    }
    out.reverse();
    (0..steps).map(|s| out.iter().filter(|f| f.step == s).map(|f| names[f.idx].clone()).collect()).collect()
}

impl Feats {
    pub fn new(d: &Data, kind: crate::biome::Kind) -> Self {
        let biomes = match kind { crate::biome::Kind::Nether => NETHER_ORDER, crate::biome::Kind::End => END_ORDER, _ => OVERWORLD_ORDER };
        let order = sort_features(d, biomes);
        let biome_has = d.biome_features.iter().map(|(b, l)| (b.clone(), l.iter().flatten().cloned().collect())).collect();
        let info = Simplex::new(&mut Rand::Java(JavaRandom::new(2345)));
        Feats { order: Rc::new(order), biome_has, runnable: HashMap::new(), tag_ix: HashMap::new(), tag_sets: vec![], tag_memo: vec![], flags: vec![], noises: HashMap::new(), info }
    }
    fn tag_index(&mut self, d: &Data, tag: &str) -> usize {
        let key = crate::blocks::ns(tag.trim_start_matches('#'));
        if let Some(&i) = self.tag_ix.get(&key) {
            return i;
        }
        fn resolve(d: &Data, id: &str, out: &mut HashSet<String>, depth: u32) {
            if depth > 12 {
                return;
            }
            if let Some(j) = d.block_tags.get(id) {
                for v in j.get("values").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
                    let s = v.as_str().or_else(|| v.get("id").and_then(|x| x.as_str())).unwrap_or("");
                    if let Some(t) = s.strip_prefix('#') {
                        resolve(d, &crate::blocks::ns(t), out, depth + 1);
                    } else if !s.is_empty() {
                        out.insert(crate::blocks::ns(s));
                    }
                }
            }
        }
        let mut set = HashSet::new();
        resolve(d, &key, &mut set, 0);
        self.tag_sets.push(set);
        self.tag_memo.push(vec![]);
        let i = self.tag_sets.len() - 1;
        self.tag_ix.insert(key, i);
        i
    }
    /// A block tag's members in file order (for random picks).
    pub fn tag_list(&mut self, d: &Data, tag: &str) -> Vec<String> {
        fn walk(d: &Data, id: &str, out: &mut Vec<String>, depth: u32) {
            if depth > 12 {
                return;
            }
            for v in d.block_tags.get(id).and_then(|j| j.get("values")).and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
                let s = v.as_str().or_else(|| v.get("id").and_then(|x| x.as_str())).unwrap_or("");
                if let Some(t) = s.strip_prefix('#') {
                    walk(d, &crate::blocks::ns(t), out, depth + 1);
                } else if !s.is_empty() && !out.contains(&crate::blocks::ns(s)) {
                    out.push(crate::blocks::ns(s));
                }
            }
        }
        let mut out = vec![];
        walk(d, &crate::blocks::ns(tag.trim_start_matches('#')), &mut out, 0);
        out
    }
    pub fn has_tag(&mut self, d: &Data, reg: &Registry, id: u16, tag: &str) -> bool {
        let t = self.tag_index(d, tag);
        let m = &mut self.tag_memo[t];
        let i = id as usize;
        if m.len() <= i {
            m.resize(i + 1, 0);
        }
        if m[i] == 0 {
            m[i] = if self.tag_sets[t].contains(reg.name(id)) { 2 } else { 1 };
        }
        m[i] == 2
    }
    /// Cached block traits: 1 air, 2 water, 4 lava, 8 blocks motion, 16 blocks motion (no
    /// leaves), 32 leaves, 64 logs.
    pub fn flags(&mut self, d: &Data, reg: &Registry, id: u16) -> u16 {
        let i = id as usize;
        if i < self.flags.len() && self.flags[i] & 0x8000 != 0 {
            return self.flags[i];
        }
        let st = &reg.states[i];
        let n = st.short();
        let mut f = 0x8000u16;
        if n == "air" || n == "cave_air" || n == "void_air" {
            f |= 1;
        }
        let wl = st.prop("waterlogged") == Some("true");
        if n == "water" || n == "bubble_column" || n == "seagrass" || n == "tall_seagrass" || n == "kelp" || n == "kelp_plant" || wl {
            f |= 2;
        }
        if n == "lava" {
            f |= 4;
        }
        if self.has_tag(d, reg, id, "blocks_motion_in_heightmap") {
            f |= 8;
        }
        if self.has_tag(d, reg, id, "blocks_motion_in_heightmap_no_leaves") {
            f |= 16;
        }
        if self.has_tag(d, reg, id, "leaves") {
            f |= 32;
        }
        if self.has_tag(d, reg, id, "logs") {
            f |= 64;
        }
        if self.flags.len() <= i {
            self.flags.resize(i + 1, 0);
        }
        self.flags[i] = f;
        f
    }
    /// Features worth running for the 3D view: those placed on surfaces (heightmaps, or the
    /// Nether's every-layer placement) plus a few hand-picked ones.
    fn runnable(&mut self, d: &Data, id: &str) -> bool {
        if let Some(&r) = self.runnable.get(id) {
            return r;
        }
        let r = match d.placed.get(id) {
            Some(pf) if id != "minecraft:freeze_top_layer" => {
                let cf = match pf.get("feature") { Some(Value::String(s)) => d.features.get(&crate::blocks::ns(s)), other => other };
                let ore = cf.map(|c| matches!(typ(c), "ore" | "scattered_ore")).unwrap_or(false);
                id == "minecraft:vines" || ore
                    || pf.get("placement").and_then(|x| x.as_array()).map(|a| a.iter().any(|m| matches!(typ(m), "heightmap" | "count_on_every_layer"))).unwrap_or(false)
            }
            _ => false,
        };
        self.runnable.insert(id.to_string(), r);
        r
    }
    fn noise(&mut self, d: &Data, params: &Value, seed: i64) -> Rc<Stack> {
        let key = format!("{}|{}", seed, params);
        if let Some(n) = self.noises.get(&key) {
            return n.clone();
        }
        let p = match params {
            Value::String(s) => d.noises.get(&crate::blocks::ns(s)).cloned().unwrap_or_else(|| NoiseParams::from_json(&Value::Null)),
            v => NoiseParams::from_json(v),
        };
        let st = Rc::new(p.create(&mut Rand::Java(JavaRandom::new(seed))));
        self.noises.insert(key, st.clone());
        st
    }
}

pub fn typ(v: &Value) -> &str {
    v.get("type").and_then(|x| x.as_str()).map(|s| s.trim_start_matches("minecraft:")).unwrap_or("")
}
fn num(v: Option<&Value>, d: f64) -> f64 {
    v.and_then(|x| x.as_f64()).unwrap_or(d)
}
fn offset(v: &Value) -> P {
    match v.get("offset").and_then(|x| x.as_array()) {
        Some(a) if a.len() >= 3 => [0, 1, 2].map(|i| a[i].as_i64().unwrap_or(0) as i32),
        _ => [0, 0, 0],
    }
}
fn list_of(v: Option<&Value>) -> Vec<&Value> {
    match v {
        Some(Value::Array(a)) => a.iter().collect(),
        Some(x) => vec![x],
        None => vec![],
    }
}

// ---------------------------------------------------------------- the generation context

pub struct Gen<'a> {
    pub d: &'a Data,
    pub reg: &'a mut Registry,
    pub fx: &'a mut Feats,
    pub w: &'a mut World,
    pub cx: i32,
    pub cz: i32,
    pub writes: HashMap<P, u16>,
    log: Vec<P>,
    colmax: HashMap<(i32, i32), i32>,
    hcache: HashMap<(i32, i32), [i32; 4]>,
    last: Option<((i32, i32), Rc<Proto>)>,
    pub r: WgRand,
    pub top: Option<&'a str>,
    pub min_y: i32,
    pub max_y: i32,
    /// Inside an ore feature: its writes are marked (they're re-checked against the real chunk).
    pub ore: bool,
    ore_marks: HashSet<P>,
}

/// Heightmap kinds: 0 world surface, 1 ocean floor, 2 motion blocking, 3 motion blocking (no leaves).
pub fn heightmap_kind(s: &str) -> usize {
    match s {
        "OCEAN_FLOOR" | "OCEAN_FLOOR_WG" => 1,
        "MOTION_BLOCKING" => 2,
        "MOTION_BLOCKING_NO_LEAVES" => 3,
        _ => 0,
    }
}

impl<'a> Gen<'a> {
    // ---- blocks ----
    fn base(&mut self, p: P) -> u16 {
        if p[1] < self.min_y || p[1] >= self.max_y {
            return AIR;
        }
        let key = (p[0] >> 4, p[2] >> 4);
        let pr = match &self.last {
            Some((k, pr)) if *k == key => pr.clone(),
            _ => {
                let pr = proto(self.w, key.0, key.1);
                self.last = Some((key, pr.clone()));
                pr
            }
        };
        pr.get(p[0] & 15, p[1], p[2] & 15)
    }
    pub fn get(&mut self, p: P) -> u16 {
        if let Some(&b) = self.writes.get(&p) {
            return b;
        }
        self.base(p)
    }
    /// Write a block (only inside the 3x3 chunks around the one being decorated).
    pub fn set(&mut self, p: P, b: u16) -> bool {
        if p[1] < self.min_y || p[1] >= self.max_y || (p[0] >> 4) - self.cx > 1 || self.cx - (p[0] >> 4) > 1 || (p[2] >> 4) - self.cz > 1 || self.cz - (p[2] >> 4) > 1 {
            return false;
        }
        if self.writes.insert(p, b).is_none() {
            self.log.push(p);
        }
        if self.ore {
            self.ore_marks.insert(p);
        } else if !self.ore_marks.is_empty() {
            self.ore_marks.remove(&p);
        }
        let c = (p[0], p[2]);
        let m = self.colmax.entry(c).or_insert(i32::MIN);
        if p[1] > *m {
            *m = p[1];
        }
        self.hcache.remove(&c);
        true
    }
    pub fn name(&self, b: u16) -> &str {
        self.reg.states[b as usize].short()
    }
    pub fn name_at(&mut self, p: P) -> String {
        let b = self.get(p);
        self.name(b).to_string()
    }
    pub fn flags_of(&mut self, b: u16) -> u16 {
        self.fx.flags(self.d, self.reg, b)
    }
    pub fn flags_at(&mut self, p: P) -> u16 {
        let b = self.get(p);
        self.flags_of(b)
    }
    pub fn is_air(&mut self, p: P) -> bool {
        self.flags_at(p) & 1 != 0
    }
    pub fn tag(&mut self, b: u16, tag: &str) -> bool {
        self.fx.has_tag(self.d, self.reg, b, tag)
    }
    pub fn tag_at(&mut self, p: P, tag: &str) -> bool {
        let b = self.get(p);
        self.tag(b, tag)
    }
    /// Solid enough to stand on / attach to (the game's sturdy faces, approximated).
    pub fn sturdy(&mut self, p: P) -> bool {
        let b = self.get(p);
        let f = self.flags_of(b);
        if f & 8 == 0 {
            return false;
        }
        let n = self.name(b);
        !(n.ends_with("_slab") || n.ends_with("_stairs") || n.ends_with("fence") || n.ends_with("_wall") || n.contains("pane") || n == "bamboo" || n == "cactus" || n.ends_with("_door") || n.ends_with("trapdoor"))
    }
    /// The first free y above the column for a heightmap kind (decoration writes included).
    pub fn height(&mut self, kind: usize, x: i32, z: i32) -> i32 {
        if let Some(h) = self.hcache.get(&(x, z)) {
            if h[kind] != i32::MIN {
                return h[kind];
            }
        }
        let key = (x >> 4, z >> 4);
        let pr = proto(self.w, key.0, key.1);
        let mut y = (pr.hi - 1).max(*self.colmax.get(&(x, z)).unwrap_or(&i32::MIN)).min(self.max_y - 1);
        let mut res = self.min_y;
        while y >= self.min_y {
            let b = self.get([x, y, z]);
            let f = self.flags_of(b);
            let hit = match kind {
                0 => f & 1 == 0,
                1 => f & 8 != 0,
                2 => f & 8 != 0 || f & 6 != 0,
                _ => f & 16 != 0 || f & 6 != 0,
            };
            if hit {
                res = y + 1;
                break;
            }
            y -= 1;
        }
        let e = self.hcache.entry((x, z)).or_insert([i32::MIN; 4]);
        e[kind] = res;
        res
    }

    // ---- block states ----
    pub fn state(&mut self, v: &Value) -> u16 {
        let id = self.reg.from_json(v);
        self.defaults(id)
    }
    pub fn parse(&mut self, s: &str) -> u16 {
        let id = self.reg.parse(s);
        self.defaults(id)
    }
    /// Fill in default properties the models need (multipart blocks render nothing without).
    fn defaults(&mut self, id: u16) -> u16 {
        let st = &self.reg.states[id as usize];
        let n = st.short();
        let want: &[(&str, &str)] = match n {
            "wildflowers" | "pink_petals" => &[("facing", "north"), ("flower_amount", "1")],
            "leaf_litter" => &[("facing", "north"), ("segment_amount", "1")],
            "red_mushroom_block" | "brown_mushroom_block" | "mushroom_stem" => &[("north", "true"), ("south", "true"), ("east", "true"), ("west", "true"), ("up", "true"), ("down", "true")],
            "tall_grass" | "large_fern" | "sunflower" | "lilac" | "rose_bush" | "peony" | "pitcher_plant" | "tall_seagrass" | "small_dripleaf" => &[("half", "lower")],
            "vine" => &[("north", "false"), ("south", "false"), ("east", "false"), ("west", "false"), ("up", "false")],
            "bee_nest" | "beehive" => &[("facing", "south"), ("honey_level", "0")],
            "sea_pickle" => &[("pickles", "1"), ("waterlogged", "true")],
            "sweet_berry_bush" => &[("age", "0")],
            _ if n.ends_with("_log") || n.ends_with("_wood") || n.ends_with("_stem") && n != "mushroom_stem" => &[("axis", "y")],
            _ => &[],
        };
        let missing: Vec<(String, String)> = want.iter().filter(|(k, _)| st.prop(k).is_none()).map(|(k, v)| (k.to_string(), v.to_string())).collect();
        if missing.is_empty() {
            return id;
        }
        let name = st.name.clone();
        let mut props = st.props.clone();
        props.extend(missing);
        self.reg.get(&name, &props)
    }
    pub fn with(&mut self, id: u16, k: &str, v: &str) -> u16 {
        let st = &self.reg.states[id as usize];
        let name = st.name.clone();
        let mut props: Vec<(String, String)> = st.props.iter().filter(|(a, _)| a != k).cloned().collect();
        props.push((k.to_string(), v.to_string()));
        self.reg.get(&name, &props)
    }
    pub fn prop(&self, id: u16, k: &str) -> Option<&str> {
        self.reg.states[id as usize].prop(k)
    }

    // ---- value providers ----
    pub fn int(&mut self, v: &Value) -> i32 {
        match v {
            Value::Number(n) => n.as_i64().unwrap_or(0) as i32,
            Value::Object(_) => {
                let g = |k: &str| v.get(k).and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                match typ(v) {
                    "constant" => v.get("value").map(|x| self.int(x)).unwrap_or(0),
                    "uniform" => {
                        let (lo, hi) = (g("min_inclusive"), g("max_inclusive"));
                        self.r.between(lo, hi)
                    }
                    "biased_to_bottom" => {
                        let (lo, hi) = (g("min_inclusive"), g("max_inclusive"));
                        let k = self.r.int(hi - lo + 1) + 1;
                        lo + self.r.int(k)
                    }
                    "clamped" => {
                        let s = v.get("source").map(|x| self.int(x)).unwrap_or(0);
                        s.clamp(g("min_inclusive"), g("max_inclusive").max(g("min_inclusive")))
                    }
                    "clamped_normal" => {
                        let (mean, dev) = (num(v.get("mean"), 0.0), num(v.get("deviation"), 1.0));
                        let lo = v.get("min_inclusive").or(v.get("min")).and_then(|x| x.as_f64()).unwrap_or(f64::MIN);
                        let hi = v.get("max_inclusive").or(v.get("max")).and_then(|x| x.as_f64()).unwrap_or(f64::MAX);
                        let x = mean + self.r.gaussian() as f32 as f64 * dev;
                        x.clamp(lo, hi) as i32
                    }
                    "weighted_list" => match self.weighted(v.get("distribution")) {
                        Some(e) => e.get("data").map(|x| self.int(x)).unwrap_or(0),
                        None => 0,
                    },
                    "trapezoid" => {
                        let (lo, hi, pl) = (g("min"), g("max"), g("plateau"));
                        if lo > hi {
                            return lo;
                        }
                        let k = hi - lo;
                        if pl >= k {
                            return self.r.between(lo, hi);
                        }
                        let l = (k - pl) / 2;
                        let a = self.r.between(0, k - l);
                        let b = self.r.between(0, l);
                        lo + a + b
                    }
                    _ => g("value"),
                }
            }
            _ => 0,
        }
    }
    pub fn float(&mut self, v: &Value) -> f32 {
        match v {
            Value::Number(n) => n.as_f64().unwrap_or(0.0) as f32,
            Value::Object(_) => {
                let g = |k: &str| num(v.get(k), 0.0) as f32;
                match typ(v) {
                    "uniform" => {
                        let (lo, hi) = (g("min_inclusive"), g("max_exclusive"));
                        lo + self.r.float() * (hi - lo)
                    }
                    "clamped_normal" => {
                        let x = g("mean") + self.r.gaussian() as f32 * g("deviation");
                        x.clamp(g("min"), g("max"))
                    }
                    "trapezoid" => {
                        let (lo, hi, pl) = (g("min"), g("max"), g("plateau"));
                        let i = hi - lo;
                        let j = (i - pl) / 2.0;
                        let k = i - j;
                        lo + self.r.float() * k + self.r.float() * j
                    }
                    _ => g("value"),
                }
            }
            _ => 0.0,
        }
    }
    /// Pick from `[{weight, ...}]` the way SimpleWeightedRandomList does.
    pub fn weighted<'v>(&mut self, list: Option<&'v Value>) -> Option<&'v Value> {
        let a = list?.as_array()?;
        let total: i64 = a.iter().map(|e| e.get("weight").and_then(|x| x.as_i64()).unwrap_or(1)).sum();
        if total <= 0 {
            return None;
        }
        let mut i = self.r.int(total as i32) as i64;
        for e in a {
            i -= e.get("weight").and_then(|x| x.as_i64()).unwrap_or(1);
            if i < 0 {
                return Some(e);
            }
        }
        None
    }

    /// A block state provider (named, inline, or a plain state). None = leave the block.
    pub fn provide(&mut self, v: &'a Value, p: P) -> Option<u16> {
        match v {
            Value::String(s) => {
                let key = crate::blocks::ns(s);
                match self.d.providers.get(&key) {
                    Some(pv) => self.provide(pv, p),
                    None => Some(self.parse(s)),
                }
            }
            Value::Object(o) if !o.contains_key("type") => Some(self.state(v)),
            Value::Object(_) => match typ(v) {
                "simple_state_provider" => Some(self.state(v.get("state").unwrap_or(&Value::Null))),
                "weighted" => {
                    let e = self.weighted(v.get("entries"))?;
                    Some(self.state(e.get("data").unwrap_or(&Value::Null)))
                }
                "randomized_int" => {
                    let s = self.provide(v.get("source")?, p)?;
                    let k = v.get("property").and_then(|x| x.as_str()).unwrap_or("age");
                    let n = self.int(v.get("values").unwrap_or(&Value::Null));
                    Some(self.with(s, k, &n.to_string()))
                }
                "rotated" | "rotated_block_provider" => {
                    let s = self.provide(v.get("state")?, p)?;
                    match v.get("direction").and_then(|x| x.as_str()) {
                        Some(dn) => Some(self.with(s, "facing", dn.trim_start_matches("minecraft:"))),
                        None => {
                            let ax = ["x", "y", "z"][self.r.int(3) as usize];
                            Some(self.with(s, "axis", ax))
                        }
                    }
                }
                "random_block" => {
                    let names: Vec<String> = match v.get("blocks") {
                        Some(Value::String(t)) if t.starts_with('#') => self.fx.tag_list(self.d, t),
                        other => list_of(other).iter().filter_map(|x| x.as_str()).map(crate::blocks::ns).collect(),
                    };
                    if names.is_empty() {
                        return None;
                    }
                    let i = self.r.int(names.len() as i32) as usize;
                    Some(self.parse(&names[i]))
                }
                "rule_based" => {
                    for rule in v.get("rules").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
                        if self.pred(rule.get("if_true").unwrap_or(&Value::Null), p) {
                            return self.provide(rule.get("then")?, p);
                        }
                    }
                    match v.get("fallback") {
                        Some(f) => self.provide(f, p),
                        None => None,
                    }
                }
                "noise_threshold" | "noise" | "dual_noise" | "noise_provider" => self.noise_provider(v, p),
                _ => v.get("state").map(|s| self.state(s)),
            },
            _ => None,
        }
    }
    fn noise_provider(&mut self, v: &'a Value, p: P) -> Option<u16> {
        let seed = v.get("seed").and_then(|x| x.as_i64()).unwrap_or(0);
        let scale = num(v.get("scale"), 1.0);
        let n = self.fx.noise(self.d, v.get("noise").unwrap_or(&Value::Null), seed);
        let val = |n: &Stack, q: P, s: f64| n.get(q[0] as f64 * s, q[1] as f64 * s, q[2] as f64 * s);
        let pick = |states: &[&'a Value], x: f64| -> Option<&'a Value> {
            if states.is_empty() {
                return None;
            }
            let d = ((1.0 + x) / 2.0).clamp(0.0, 0.9999);
            Some(states[(d * states.len() as f64) as usize])
        };
        match typ(v) {
            "noise_threshold" => {
                let x = val(&n, p, scale);
                if x < num(v.get("threshold"), 0.0) {
                    let l = list_of(v.get("low_states"));
                    if l.is_empty() {
                        return None;
                    }
                    let i = self.r.int(l.len() as i32) as usize;
                    Some(self.state(l[i]))
                } else if self.r.float() < num(v.get("high_chance"), 0.0) as f32 {
                    let l = list_of(v.get("high_states"));
                    if l.is_empty() {
                        return None;
                    }
                    let i = self.r.int(l.len() as i32) as usize;
                    Some(self.state(l[i]))
                } else {
                    Some(self.state(v.get("default_state").unwrap_or(&Value::Null)))
                }
            }
            "dual_noise" => {
                let slow = self.fx.noise(self.d, v.get("slow_noise").unwrap_or(&Value::Null), seed);
                let ss = num(v.get("slow_scale"), 1.0);
                let states = list_of(v.get("states"));
                let var = v.get("variety").and_then(|x| x.as_array()).map(|a| (a[0].as_i64().unwrap_or(1) as f64, a.get(1).and_then(|x| x.as_i64()).unwrap_or(1) as f64)).unwrap_or((1.0, 1.0));
                let d = val(&slow, p, ss);
                // Mth.clampedMap(d, -1, 1, min, max + 1)
                let t = ((d + 1.0) / 2.0).clamp(0.0, 1.0);
                let count = (var.0 + t * (var.1 + 1.0 - var.0)) as i32;
                let mut sub = vec![];
                for j in 0..count {
                    let q = [p[0] + j * 54545, p[1], p[2] + j * 34234];
                    if let Some(s) = pick(&states, val(&slow, q, ss)) {
                        sub.push(s);
                    }
                }
                pick(&sub, val(&n, p, scale)).map(|s| self.state(s))
            }
            _ => {
                let states = list_of(v.get("states"));
                pick(&states, val(&n, p, scale)).map(|s| self.state(s))
            }
        }
    }

    // ---- block predicates ----
    pub fn pred(&mut self, v: &'a Value, p: P) -> bool {
        let q = add(p, offset(v));
        match typ(v) {
            "matching_blocks" => {
                let b = self.get(q);
                let name = self.reg.name(b).to_string();
                list_of(v.get("blocks")).iter().any(|x| match x.as_str() {
                    Some(s) if s.starts_with('#') => self.tag(b, s),
                    Some(s) => crate::blocks::ns(s) == name,
                    None => false,
                })
            }
            "matching_block_tag" => {
                let t = v.get("tag").and_then(|x| x.as_str()).unwrap_or("");
                self.tag_at(q, t)
            }
            "matching_fluids" => {
                let f = self.flags_at(q);
                let b = self.get(q);
                let lvl = self.prop(b, "level").map(|l| l != "0").unwrap_or(false);
                list_of(v.get("fluids")).iter().any(|x| match x.as_str().unwrap_or("").trim_start_matches("minecraft:") {
                    "water" => f & 2 != 0 && !lvl,
                    "flowing_water" => f & 2 != 0 && lvl,
                    "lava" => f & 4 != 0 && !lvl,
                    "flowing_lava" => f & 4 != 0 && lvl,
                    _ => false,
                })
            }
            "all_of" => v.get("predicates").and_then(|x| x.as_array()).map(|a| a.iter().all(|x| self.pred(x, p))).unwrap_or(true),
            "any_of" => v.get("predicates").and_then(|x| x.as_array()).map(|a| a.iter().any(|x| self.pred(x, p))).unwrap_or(false),
            "not" => !self.pred(v.get("predicate").unwrap_or(&Value::Null), p),
            "true" => true,
            "solid" => self.flags_at(q) & 8 != 0,
            "replaceable" => self.tag_at(q, "replaceable"),
            "would_survive" => {
                let s = self.state(v.get("state").unwrap_or(&Value::Null));
                self.survive(s, q)
            }
            "has_sturdy_face" => {
                // the face of the block at q pointing in `direction`
                self.sturdy(q)
            }
            "inside_world_bounds" => q[1] >= self.min_y && q[1] < self.max_y,
            "height_range" => {
                let lo = v.get("min_inclusive").map(|x| self.anchor(x)).unwrap_or(i32::MIN);
                let hi = v.get("max_inclusive").map(|x| self.anchor(x)).unwrap_or(i32::MAX);
                q[1] >= lo && q[1] <= hi
            }
            _ => true,
        }
    }
    fn anchor(&self, v: &Value) -> i32 {
        if let Some(n) = v.as_i64() {
            return n as i32;
        }
        if let Some(n) = v.get("absolute").and_then(|x| x.as_i64()) {
            return n as i32;
        }
        if let Some(n) = v.get("above_bottom").and_then(|x| x.as_i64()) {
            return self.min_y + n as i32;
        }
        if let Some(n) = v.get("below_top").and_then(|x| x.as_i64()) {
            return self.max_y - 1 - n as i32;
        }
        0
    }

    /// `BlockState.canSurvive`, for the plants features place.
    pub fn survive(&mut self, b: u16, p: P) -> bool {
        let n = self.name(b).to_string();
        let below = self.get(up(p, -1));
        let supports = |g: &mut Self, t: &str| g.tag(below, t);
        let support_tag = format!("supports_{}", n);
        match n.as_str() {
            "sugar_cane" => {
                if self.name(below) == "sugar_cane" {
                    return true;
                }
                if !supports(self, "supports_sugar_cane") {
                    return false;
                }
                let bp = up(p, -1);
                HORIZ.iter().any(|d| {
                    let q = add(bp, *d);
                    let f = self.flags_at(q);
                    f & 2 != 0 || self.tag_at(q, "supports_sugar_cane_adjacently")
                })
            }
            "cactus" => {
                if HORIZ.iter().any(|d| { let q = add(p, *d); self.flags_at(q) & 8 != 0 }) {
                    return false;
                }
                self.name(below) == "cactus" || supports(self, "supports_cactus")
            }
            "lily_pad" => {
                let f = self.flags_of(below);
                (f & 2 != 0 && self.name(below) == "water") || self.name(below) == "ice" || supports(self, "supports_lily_pad")
            }
            "brown_mushroom" | "red_mushroom" => supports(self, "overrides_mushroom_light_requirement") || self.sturdy(up(p, -1)),
            "seagrass" | "tall_seagrass" => self.sturdy(up(p, -1)) && !supports(self, "cannot_support_seagrass") && self.flags_at(p) & 2 != 0,
            "kelp" | "kelp_plant" => {
                let bn = self.name(below);
                bn == "kelp" || bn == "kelp_plant" || (self.sturdy(up(p, -1)) && !supports(self, "cannot_support_kelp"))
            }
            "snow" => !supports(self, "cannot_support_snow_layer") && (self.sturdy(up(p, -1)) || supports(self, "support_override_snow_layer") || self.flags_of(below) & 32 != 0),
            "leaf_litter" | "moss_carpet" | "pale_moss_carpet" | "sea_pickle" => self.sturdy(up(p, -1)),
            "dead_bush" | "short_dry_grass" | "tall_dry_grass" => supports(self, "supports_dry_vegetation"),
            "mangrove_propagule" => {
                if self.prop(b, "hanging") == Some("true") {
                    self.tag_at(up(p, 1), "supports_hanging_mangrove_propagule")
                } else {
                    supports(self, "supports_mangrove_propagule")
                }
            }
            _ => {
                if self.d.block_tags.contains_key(&format!("minecraft:{}", support_tag)) {
                    return supports(self, &support_tag);
                }
                let veg = self.tag(b, "saplings") || self.tag(b, "flowers") || self.tag(b, "small_flowers")
                    || matches!(n.as_str(), "short_grass" | "fern" | "tall_grass" | "large_fern" | "bush" | "firefly_bush" | "sweet_berry_bush" | "wildflowers" | "pink_petals" | "sunflower" | "lilac" | "rose_bush" | "peony" | "pitcher_plant");
                if veg {
                    supports(self, "supports_vegetation")
                } else {
                    true
                }
            }
        }
    }

    // ---- placement ----
    /// Place a placed feature (an id or an inline `{feature, placement}`) at `p`.
    pub fn place_placed(&mut self, v: &'a Value, p: P) -> bool {
        let pf = match v {
            Value::String(s) => match self.d.placed.get(&crate::blocks::ns(s)) { Some(x) => x, None => return false },
            x => x,
        };
        let feature = match pf.get("feature") { Some(f) => f, None => return false };
        let mods: &'a [Value] = pf.get("placement").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]);
        self.chain(mods, 0, p, feature)
    }
    /// The placement modifiers applied lazily, element by element, as the game's streams do.
    fn chain(&mut self, mods: &'a [Value], i: usize, p: P, feature: &'a Value) -> bool {
        if i == mods.len() {
            return self.place_cf(feature, p);
        }
        let m = &mods[i];
        let next = |g: &mut Self, q: P| g.chain(mods, i + 1, q, feature);
        match typ(m) {
            "count" => {
                let n = self.int(m.get("count").unwrap_or(&Value::Null));
                let mut any = false;
                for _ in 0..n.max(0) {
                    any |= next(self, p);
                }
                any
            }
            "in_square" => {
                let x = self.r.int(16) + p[0];
                let z = self.r.int(16) + p[2];
                next(self, [x, p[1], z])
            }
            "rarity_filter" => {
                let c = num(m.get("chance"), 1.0) as f32;
                if self.r.float() < 1.0 / c { next(self, p) } else { false }
            }
            "random_chance" => {
                let c = num(m.get("chance"), 1.0) as f32;
                if self.r.float() < c { next(self, p) } else { false }
            }
            "heightmap" => {
                let k = heightmap_kind(m.get("heightmap").and_then(|x| x.as_str()).unwrap_or(""));
                let y = self.height(k, p[0], p[2]);
                if y > self.min_y { next(self, [p[0], y, p[2]]) } else { false }
            }
            "biome" => {
                let top = match self.top { Some(t) => t, None => return next(self, p) };
                let b = self.w.block_biome(p[0], p[1], p[2]);
                let name = crate::biome::name_of(b);
                let ok = self.fx.biome_has.get(name).map(|s| s.contains(top)).unwrap_or(false);
                if ok { next(self, p) } else { false }
            }
            "surface_water_depth_filter" => {
                let floor = self.height(1, p[0], p[2]);
                let surf = self.height(0, p[0], p[2]);
                if surf - floor <= m.get("max_water_depth").and_then(|x| x.as_i64()).unwrap_or(0) as i32 { next(self, p) } else { false }
            }
            "surface_relative_threshold_filter" => {
                let k = heightmap_kind(m.get("heightmap").and_then(|x| x.as_str()).unwrap_or(""));
                let h = self.height(k, p[0], p[2]) as i64;
                let lo = h + m.get("min_inclusive").and_then(|x| x.as_i64()).unwrap_or(i32::MIN as i64);
                let hi = h + m.get("max_inclusive").and_then(|x| x.as_i64()).unwrap_or(i32::MAX as i64);
                if lo <= p[1] as i64 && p[1] as i64 <= hi { next(self, p) } else { false }
            }
            "block_predicate_filter" => {
                if self.pred(m.get("predicate").unwrap_or(&Value::Null), p) { next(self, p) } else { false }
            }
            "noise_threshold_count" => {
                let d = self.fx.info.get2d(p[0] as f64 / 200.0, p[2] as f64 / 200.0);
                let n = if d < num(m.get("noise_level"), 0.0) { m.get("below_noise") } else { m.get("above_noise") };
                let n = n.and_then(|x| x.as_i64()).unwrap_or(0);
                let mut any = false;
                for _ in 0..n {
                    any |= next(self, p);
                }
                any
            }
            "noise_based_count" => {
                let f = num(m.get("noise_factor"), 1.0);
                let d = self.fx.info.get2d(p[0] as f64 / f, p[2] as f64 / f);
                let n = ((d + num(m.get("noise_offset"), 0.0)) * num(m.get("noise_to_count_ratio"), 1.0)).ceil() as i32;
                let mut any = false;
                for _ in 0..n.max(0) {
                    any |= next(self, p);
                }
                any
            }
            "offset" | "random_offset" => {
                let (xv, yv, zv) = if typ(m) == "random_offset" {
                    (m.get("xz_spread"), m.get("y_spread"), m.get("xz_spread"))
                } else {
                    (m.get("x"), m.get("y"), m.get("z"))
                };
                let x = xv.map(|v| self.int(v)).unwrap_or(0);
                let y = yv.map(|v| self.int(v)).unwrap_or(0);
                let z = zv.map(|v| self.int(v)).unwrap_or(0);
                next(self, [p[0] + x, p[1] + y, p[2] + z])
            }
            "height_range" => {
                let h = m.get("height").unwrap_or(&Value::Null);
                let y = self.height_provider(h);
                next(self, [p[0], y, p[2]])
            }
            "environment_scan" => {
                let dir = dir_of(m.get("direction_of_search").and_then(|x| x.as_str()).unwrap_or("down"));
                let steps = m.get("max_steps").and_then(|x| x.as_i64()).unwrap_or(1);
                let target = m.get("target_condition").unwrap_or(&Value::Null);
                let allowed = m.get("allowed_search_condition");
                let mut q = p;
                if let Some(a) = allowed {
                    if !self.pred(a, q) {
                        return false;
                    }
                }
                for _ in 0..steps {
                    if self.pred(target, q) {
                        return next(self, q);
                    }
                    q = add(q, dir);
                    if q[1] < self.min_y || q[1] >= self.max_y {
                        return false;
                    }
                    if let Some(a) = allowed {
                        if !self.pred(a, q) {
                            break;
                        }
                    }
                }
                if self.pred(target, q) { next(self, q) } else { false }
            }
            "count_on_every_layer" => {
                let cv = m.get("count").unwrap_or(&Value::Null);
                let mut list = vec![];
                let mut layer = 0;
                loop {
                    let mut found = false;
                    let mut j = 0;
                    while j < self.int(cv) {
                        let x = self.r.int(16) + p[0];
                        let z = self.r.int(16) + p[2];
                        let h = self.height(2, x, z);
                        if let Some(y) = self.on_ground_y(x, h, z, layer) {
                            list.push([x, y, z]);
                            found = true;
                        }
                        j += 1;
                    }
                    layer += 1;
                    if !found || layer > 64 {
                        break;
                    }
                }
                let mut any = false;
                for q in list {
                    any |= next(self, q);
                }
                any
            }
            "fixed_placement" => {
                let mut any = false;
                for q in m.get("positions").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
                    if let Some(a) = q.as_array() {
                        let q = [0, 1, 2].map(|k| a.get(k).and_then(|x| x.as_i64()).unwrap_or(0) as i32);
                        if q[0] >> 4 == p[0] >> 4 && q[2] >> 4 == p[2] >> 4 {
                            any |= next(self, q);
                        }
                    }
                }
                any
            }
            "randomly_selected" => {
                let l = list_of(m.get("placements"));
                if l.is_empty() {
                    return next(self, p);
                }
                // pick one of the nested modifiers (approximation: the pick is consumed, then the chain goes on)
                let _ = self.r.int(l.len() as i32);
                next(self, p)
            }
            "cuboid" => {
                let xs = self.int(m.get("xz_size").unwrap_or(&Value::Null));
                let ys = self.int(m.get("y_size").unwrap_or(&Value::Null));
                let edges = m.get("include_edges").and_then(|x| x.as_bool()).unwrap_or(true);
                let interior = m.get("include_interior").and_then(|x| x.as_bool()).unwrap_or(true);
                let mut any = false;
                for dy in 0..ys.max(0) {
                    for dz in 0..xs.max(0) {
                        for dx in 0..xs.max(0) {
                            let e = (dx == 0 || dx == xs - 1) as i32 + (dz == 0 || dz == xs - 1) as i32 + (dy == 0 || dy == ys - 1) as i32;
                            let keep = if e == 0 { interior } else if e >= 2 { edges } else { true };
                            if keep {
                                any |= next(self, [p[0] + dx - xs / 2, p[1] + dy, p[2] + dz - xs / 2]);
                            }
                        }
                    }
                }
                any
            }
            _ => next(self, p),
        }
    }
    fn on_ground_y(&mut self, x: i32, y: i32, z: i32, count: i32) -> Option<i32> {
        let empty = |g: &mut Self, q: P| g.flags_at(q) & 7 != 0;
        let mut i = 0;
        let mut s_empty = empty(self, [x, y, z]);
        let mut j = y;
        while j >= self.min_y + 1 {
            let q = [x, j - 1, z];
            let e1 = empty(self, q);
            if !e1 && s_empty && self.name_at(q) != "bedrock" {
                if i == count {
                    return Some(j);
                }
                i += 1;
            }
            s_empty = e1;
            j -= 1;
        }
        None
    }
    fn height_provider(&mut self, h: &Value) -> i32 {
        match h {
            Value::Object(o) if !o.contains_key("type") => self.anchor(h),
            _ => {
                let lo = h.get("min_inclusive").map(|x| self.anchor(x)).unwrap_or(self.min_y);
                let hi = h.get("max_inclusive").map(|x| self.anchor(x)).unwrap_or(self.max_y - 1);
                match typ(h) {
                    "constant" => h.get("value").map(|x| self.anchor(x)).unwrap_or(0),
                    "trapezoid" => {
                        let pl = h.get("plateau").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                        if lo > hi {
                            return lo;
                        }
                        let k = hi - lo;
                        if pl >= k {
                            return self.r.between(lo, hi);
                        }
                        let l = (k - pl) / 2;
                        let a = self.r.between(0, k - l);
                        let b = self.r.between(0, l);
                        lo + a + b
                    }
                    _ => self.r.between(lo, hi),
                }
            }
        }
    }

    /// Place a configured feature (an id or inline `{type, ...}`) at `p`.
    pub fn place_cf(&mut self, v: &'a Value, p: P) -> bool {
        let cf = match v {
            Value::String(s) => match self.d.features.get(&crate::blocks::ns(s)) { Some(x) => x, None => return false },
            x => x,
        };
        match typ(cf) {
            "random_selector" => {
                for e in cf.get("features").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
                    if self.r.float() < num(e.get("chance"), 0.0) as f32 {
                        return self.place_placed(e.get("feature").unwrap_or(&Value::Null), p);
                    }
                }
                match cf.get("default") { Some(dv) => self.place_placed(dv, p), None => false }
            }
            "simple_random_selector" => {
                let l = list_of(cf.get("features"));
                if l.is_empty() {
                    return false;
                }
                let i = self.r.int(l.len() as i32) as usize;
                self.place_placed(l[i], p)
            }
            "weighted_random_selector" => match self.weighted(cf.get("features")) {
                Some(e) => self.place_placed(e.get("data").unwrap_or(&Value::Null), p),
                None => false,
            },
            "random_boolean_selector" => {
                let k = if self.r.boolean() { "feature_true" } else { "feature_false" };
                self.place_placed(cf.get(k).unwrap_or(&Value::Null), p)
            }
            "overlay" => {
                let mut any = false;
                for f in list_of(cf.get("features")) {
                    any |= self.place_placed(f, p);
                }
                any
            }
            "sequence" => {
                for f in list_of(cf.get("features")) {
                    if !self.place_placed(f, p) {
                        return false;
                    }
                }
                true
            }
            "ore" | "scattered_ore" => {
                let was = self.ore;
                self.ore = true;
                let r = misc::place(self, cf, p);
                self.ore = was;
                r
            }
            "tree" => trees::tree(self, cf, p),
            "fallen_tree" => trees::fallen_tree(self, cf, p),
            _ => misc::place(self, cf, p),
        }
    }
}

// ---------------------------------------------------------------- driver

/// `WorldgenRandom.setDecorationSeed`.
pub fn decoration_seed(r: &mut WgRand, seed: i64, x: i32, z: i32) -> i64 {
    r.set_seed(seed);
    let a = r.long() | 1;
    let b = r.long() | 1;
    let c = (x as i64).wrapping_mul(a).wrapping_add((z as i64).wrapping_mul(b)) ^ seed;
    r.set_seed(c);
    c
}

/// Decorate chunk (cx, cz): the blocks its features write (into the 3x3 chunks around it).
pub fn decorate(d: &Data, reg: &mut Registry, w: &mut World, cx: i32, cz: i32) -> Rc<Vec<(P, u16, bool)>> {
    if let Some(v) = w.deco.decor.get(&(cx, cz)) {
        return v.clone();
    }
    let mut fx = match w.deco.fx.take() { Some(f) => f, None => Box::new(Feats::new(d, w.kind)) };
    let (min_y, max_y) = (w.min_y, w.min_y + w.height);
    let order = fx.order.clone();
    let out = {
        let mut g = Gen {
            d, reg, fx: &mut fx, w, cx, cz, writes: HashMap::new(), log: vec![], colmax: HashMap::new(), hcache: HashMap::new(), last: None,
            r: WgRand::new(0), top: None, min_y, max_y, ore: false, ore_marks: HashSet::new(),
        };
        let seed = g.w.seed;
        let ds = decoration_seed(&mut g.r, seed, cx * 16, cz * 16);
        for (step, list) in order.iter().enumerate() {
            for (idx, id) in list.iter().enumerate() {
                if !g.fx.runnable(d, id) {
                    continue;
                }
                g.r.set_seed(ds.wrapping_add(idx as i64).wrapping_add(10000 * step as i64));
                g.top = Some(id.as_str());
                if let Some(pf) = d.placed.get(id) {
                    let before = g.log.len();
                    g.place_placed(pf, [cx * 16, min_y, cz * 16]);
                    #[cfg(not(target_arch = "wasm32"))]
                    if std::env::var("DECO_DEBUG").is_ok() {
                        eprintln!("  {id}: {}", g.log.len() - before);
                    }
                }
            }
        }
        let mut out: Vec<(P, u16, bool)> = Vec::with_capacity(g.log.len());
        for p in &g.log {
            out.push((*p, g.writes[p], g.ore_marks.contains(p)));
        }
        out
    };
    w.deco.fx = Some(fx);
    let out = Rc::new(out);
    if w.deco.dorder.len() >= DECOR_CAP {
        if let Some(k) = w.deco.dorder.pop_front() {
            w.deco.decor.remove(&k);
        }
    }
    w.deco.dorder.push_back((cx, cz));
    w.deco.decor.insert((cx, cz), out.clone());
    out
}

/// Apply the decorations of the 3x3 chunks around `ch` to it (its 18x18 window).
pub fn apply(d: &Data, reg: &mut Registry, w: &mut World, ch: &mut Chunk) {
    if d.placed.is_empty() {
        return;
    }
    let (x0, z0) = (ch.cx * 16, ch.cz * 16);
    for dz in -1..=1 {
        for dx in -1..=1 {
            let list = decorate(d, reg, w, ch.cx + dx, ch.cz + dz);
            for (p, b, ore) in list.iter() {
                let (lx, lz) = (p[0] - x0, p[2] - z0);
                if (-1..=16).contains(&lx) && (-1..=16).contains(&lz) {
                    let b = if *ore {
                        match ore_on(d, reg, w, ch.get(lx, p[1], lz), *b) {
                            Some(b) => b,
                            None => continue,
                        }
                    } else {
                        *b
                    };
                    ch.set(lx, p[1], lz, b);
                }
            }
        }
    }
}

/// Ores are placed against approximate deep terrain (below the band everything reads as stone):
/// fit them to the real block — nothing in caves or fluids, deepslate variants in deepslate.
fn ore_on(d: &Data, reg: &mut Registry, w: &mut World, actual: u16, ore: u16) -> Option<u16> {
    let fx = w.deco.fx.as_mut()?;
    let f = fx.flags(d, reg, actual);
    if f & 7 != 0 {
        return None;
    }
    let base = fx.has_tag(d, reg, actual, "base_stone_overworld") || fx.has_tag(d, reg, actual, "base_stone_nether");
    if !base {
        return None;
    }
    let an = reg.name(actual).to_string();
    let on = reg.name(ore).to_string();
    if an == "minecraft:deepslate" {
        if let Some(short) = on.strip_prefix("minecraft:") {
            if short.ends_with("_ore") && !short.starts_with("deepslate_") {
                if d.blockstates.contains_key(&format!("deepslate_{}", short)) {
                    return Some(reg.parse(&format!("minecraft:deepslate_{}", short)));
                }
                return None;
            }
        }
    }
    Some(ore)
}

/// X-ray class of a block: 0 shown, 1 natural ground (drawn as a faint outline), 2 hidden
/// (water, trees and plants; ores too when only structures are wanted).
pub fn xray_class(d: &Data, reg: &mut Registry, w: &mut World, id: u16, kind: u8, hide_ores: bool) -> u8 {
    if kind == 0 || kind == 3 {
        return 0;
    }
    if kind == 2 {
        return 2;
    }
    if w.deco.fx.is_none() {
        w.deco.fx = Some(Box::new(Feats::new(d, w.kind)));
    }
    let fx = w.deco.fx.as_mut().unwrap();
    let n = reg.states[id as usize].short().to_string();
    if hide_ores && (fx.has_tag(d, reg, id, "ores") || matches!(n.as_str(), "ancient_debris" | "raw_iron_block" | "raw_copper_block" | "nether_quartz_ore" | "nether_gold_ore" | "gilded_blackstone")) {
        return 2;
    }
    for t in ["leaves", "replaceable", "replaceable_by_trees", "flowers", "small_flowers", "saplings", "overworld_natural_logs", "crimson_stems", "warped_stems", "wart_blocks", "cave_vines"] {
        if fx.has_tag(d, reg, id, t) {
            return 2;
        }
    }
    if matches!(n.as_str(), "kelp" | "kelp_plant" | "sea_pickle" | "lily_pad" | "sugar_cane" | "moss_carpet" | "pale_moss_carpet" | "pale_hanging_moss" | "sweet_berry_bush" | "cocoa" | "brown_mushroom" | "red_mushroom" | "pink_petals" | "wildflowers"
        | "red_mushroom_block" | "brown_mushroom_block" | "mushroom_stem" | "bamboo" | "cactus" | "cactus_flower" | "chorus_plant" | "chorus_flower" | "shroomlight"
        | "bee_nest" | "mangrove_roots" | "muddy_mangrove_roots" | "creaking_heart" | "weeping_vines" | "weeping_vines_plant" | "twisting_vines" | "twisting_vines_plant"
        | "crimson_roots" | "warped_roots" | "nether_sprouts" | "crimson_fungus" | "warped_fungus" | "glow_lichen" | "hanging_roots" | "big_dripleaf" | "big_dripleaf_stem"
        | "small_dripleaf" | "spore_blossom" | "azalea" | "flowering_azalea" | "pumpkin" | "melon") {
        return 2;
    }
    for t in ["base_stone_overworld", "base_stone_nether", "dirt", "substrate_overworld", "sand", "terracotta", "badlands_terracotta", "ice", "snow"] {
        if fx.has_tag(d, reg, id, t) {
            return 1;
        }
    }
    if matches!(
        n.as_str(),
        "gravel" | "clay" | "sandstone" | "red_sandstone" | "calcite" | "dripstone_block" | "end_stone" | "soul_sand" | "soul_soil" | "bedrock" | "snow_block"
            | "powder_snow" | "packed_ice" | "blue_ice" | "mud" | "podzol" | "mycelium" | "grass_block" | "smooth_basalt" | "magma_block" | "crimson_nylium"
            | "warped_nylium" | "nether_wart_block" | "warped_wart_block" | "moss_block" | "pale_moss_block" | "rooted_dirt" | "coarse_dirt" | "suspicious_sand" | "suspicious_gravel"
    ) {
        return 1;
    }
    0
}
