//! Seedscape map generator: a Rust port of cubiomes (biomes, structures, strongholds,
//! spawn) plus Seedscape's own Bedrock structure placement. Exposes the same `ss_*`
//! C ABI as the old wasm/seedmap.c so the site's worker can load it unchanged.
#![allow(non_upper_case_globals, clippy::too_many_arguments, clippy::needless_range_loop)]

pub mod beta_table;
pub mod biomenoise;
pub mod biomes;
pub mod btrees;
pub mod finders;
pub mod generator;
pub mod ids;
pub mod layers;
pub mod noise;
pub mod rng;
pub mod util;

use biomenoise::*;
use biomes::*;
use finders::*;
use generator::*;
use ids::*;

//==============================================================================
// Bedrock Edition structure placement (own implementation).
//  region seed = (uint32)(rx*341873128712 + rz*132897987541 + seed + salt)
//  RNG = MT19937; uniform spread: x=next%range, z=next%range;
//  triangular spread: x=(n0%r+n1%r)/2, z=(n2%r+n3%r)/2; block = (reg*spacing+off)*16+8
//==============================================================================

/// First n (<= 8) tempered MT19937 outputs for a seed.
pub fn mt_first(seed: u32, n: usize) -> [u32; 8] {
    let mut a = [0u32; 8 + 397 + 1];
    let k = n + 397;
    a[0] = seed;
    for i in 1..=k {
        a[i] = 1812433253u32.wrapping_mul(a[i - 1] ^ (a[i - 1] >> 30)).wrapping_add(i as u32);
    }
    let mut out = [0u32; 8];
    for i in 0..n {
        let y = (a[i] & 0x8000_0000) | (a[i + 1] & 0x7fff_ffff);
        let mut v = a[i + 397] ^ (y >> 1) ^ if y & 1 != 0 { 0x9908_b0df } else { 0 };
        v ^= v >> 11;
        v ^= (v << 7) & 0x9d2c_5680;
        v ^= (v << 15) & 0xefc6_0000;
        v ^= v >> 18;
        out[i] = v;
    }
    out
}

#[derive(Clone, Copy, PartialEq)]
enum Spread { Uniform, Triangular, Java }

#[derive(Clone, Copy)]
struct BConf { salt: i32, spacing: i32, range: i32, spread: Spread, dim: i32 }

fn bedrock_conf(st: i32, mc: i32) -> Option<BConf> {
    use Spread::*;
    let m18 = mc >= MC_1_18;
    let c = |salt, spacing, range, spread, dim| BConf { salt, spacing, range, spread, dim };
    let (conf, ok) = match st {
        VILLAGE => (if m18 { c(10387312, 34, 26, Triangular, 0) } else { c(10387312, 27, 17, Triangular, 0) }, true),
        SHIPWRECK => (if m18 { c(165745295, 24, 20, Uniform, 0) } else { c(165745295, 10, 5, Triangular, 0) }, true),
        OCEAN_RUIN => (if m18 { c(14357621, 20, 12, Uniform, 0) } else { c(14357621, 12, 5, Triangular, 0) }, true),
        DESERT_PYRAMID | JUNGLE_PYRAMID | SWAMP_HUT | IGLOO => (c(14357617, 32, 24, Uniform, 0), true),
        RUINED_PORTAL => (c(40552231, 40, 25, Uniform, 0), true),
        OUTPOST => (c(165745296, 80, 56, Triangular, 0), true),
        MANSION => (c(10387319, 80, 60, Triangular, 0), true),
        MONUMENT => (c(10387313, 32, 27, Triangular, 0), true),
        TREASURE => (c(16842397, 4, 2, Triangular, 0), true),
        ANCIENT_CITY => (c(20083232, 24, 16, Triangular, 0), mc >= MC_1_19_2),
        FORTRESS | BASTION => (c(30084232, 30, 26, Uniform, DIM_NETHER), mc >= MC_1_16_1),
        RUINED_PORTAL_N => (c(40552231, 25, 15, Uniform, DIM_NETHER), true),
        END_CITY => (c(10387313, 20, 9, Triangular, DIM_END), true),
        TRAIL_RUINS => (c(83469867, 34, 26, Java, 0), mc >= MC_1_20),
        TRIAL_CHAMBERS => (c(94251327, 34, 22, Java, 0), mc >= MC_1_21_1),
        _ => return None,
    };
    if ok { Some(conf) } else { None }
}

fn bedrock_pos(st: i32, mc: i32, seed: u64, rx: i32, rz: i32, p: &mut Pos) -> bool {
    let c = match bedrock_conf(st, mc) { Some(c) => c, None => return false };
    if c.spread == Spread::Java { return get_structure_pos(st, mc, seed, rx, rz, p); }
    let rs = (rx as i64 as u64).wrapping_mul(341873128712)
        .wrapping_add((rz as i64 as u64).wrapping_mul(132897987541))
        .wrapping_add(seed)
        .wrapping_add(c.salt as i64 as u64);
    let nether_complex = st == FORTRESS || st == BASTION;
    let (ox, oz);
    if c.spread == Spread::Uniform {
        let m = mt_first(rs as u32, if nether_complex { 3 } else { 2 });
        ox = (m[0] % c.range as u32) as i32;
        oz = (m[1] % c.range as u32) as i32;
        // Fortress vs bastion: third roll, 0-1 fortress, 2-5 bastion (inferred, not verified in-game)
        if nether_complex && ((m[2] % 6) >= 2) != (st == BASTION) { return false; }
    } else {
        let m = mt_first(rs as u32, 4);
        let r = c.range as u32;
        ox = ((m[0] % r) as i32 + (m[1] % r) as i32) / 2;
        oz = ((m[2] % r) as i32 + (m[3] % r) as i32) / 2;
    }
    p.x = ((rx as i64 * c.spacing as i64 + ox as i64) * 16 + 8) as i32;
    p.z = ((rz as i64 * c.spacing as i64 + oz as i64) * 16 + 8) as i32;
    if st == END_CITY && (p.x as i64 * p.x as i64 + p.z as i64 * p.z as i64) < 1008 * 1008 { return false; }
    true
}

//==============================================================================
// Global state (one instance per Web Worker)
//==============================================================================

pub const OUT_CAP: usize = 1 << 22;
static mut OUT_BUF: [i32; OUT_CAP] = [0; OUT_CAP];
static mut OUT_F: [f32; OUT_CAP] = [0.0; OUT_CAP];
static mut NAME_BUF: [u8; 128] = [0; 128];
static mut MC_BUF: [u8; 64] = [0; 64];

pub struct State {
    pub g: Generator,
    pub sn: SurfaceNoise,
    pub mc: i32,
    pub dim: i32,
    pub ready: bool,
    pub large: bool,
    pub seed: u64,
    pub bedrock: bool,
    colors: Option<[[u8; 3]; 256]>,
}

static mut STATE: Option<State> = None;

#[allow(static_mut_refs)]
fn st() -> &'static mut State {
    unsafe {
        STATE.get_or_insert_with(|| State {
            g: Generator::new(MC_NEWEST, 0),
            sn: SurfaceNoise::default(),
            mc: MC_NEWEST, dim: 0, ready: false, large: false, seed: 0, bedrock: false, colors: None,
        })
    }
}
#[allow(static_mut_refs)]
pub fn out_buf() -> &'static mut [i32] { unsafe { &mut OUT_BUF[..] } }
#[allow(static_mut_refs)]
pub fn out_f() -> &'static mut [f32] { unsafe { &mut OUT_F[..] } }

fn struct_cfg(s: &State, stype: i32) -> Option<(i32, i32)> {
    if s.bedrock {
        bedrock_conf(stype, s.mc).map(|c| (c.spacing, c.dim))
    } else {
        get_structure_config(stype, s.mc).map(|c| (c.region_size, c.dim))
    }
}
fn struct_pos(s: &State, stype: i32, seed: u64, rx: i32, rz: i32, p: &mut Pos) -> bool {
    if s.bedrock { bedrock_pos(stype, s.mc, seed, rx, rz, p) } else { get_structure_pos(stype, s.mc, seed, rx, rz, p) }
}

/// Bedrock checks the biome in the structure's own cell.
fn bedrock_own_biome_ok(s: &State, stype: i32, bx: i32, bz: i32) -> bool {
    let yq = if s.dim == DIM_OVERWORLD && s.mc >= MC_1_18 { 320 >> 2 } else { 63 >> 2 };
    let bio = s.g.biome_at(4, bx >> 2, yq, bz >> 2);
    if bio < 0 { return false; }
    match stype {
        VILLAGE => matches!(bio, plains | sunflower_plains | desert | savanna | taiga | snowy_tundra | snowy_taiga | meadow),
        SHIPWRECK => bio == beach || bio == snowy_beach || is_oceanic(bio),
        OCEAN_RUIN => is_oceanic(bio),
        MONUMENT => is_deep_ocean(bio),
        BASTION => bio != basalt_deltas,
        _ => true,
    }
}

/// Viability as cubiomes reports it: 0 = not viable, otherwise non-zero
/// (End cities return their terrain height, villages their biome).
fn viable(s: &mut State, stype: i32, bx: i32, bz: i32) -> i32 {
    if s.bedrock {
        if stype == FORTRESS || stype == RUINED_PORTAL_N { return 1; }
        // Bastion and Village: the Bedrock own-cell biome list decides alone
        if stype == BASTION || stype == VILLAGE { return bedrock_own_biome_ok(s, stype, bx, bz) as i32; }
        if is_viable_structure_pos(stype, &mut s.g, bx, bz, 0) == 0 { return 0; }
        if s.dim != DIM_OVERWORLD || stype == TRAIL_RUINS || stype == TRIAL_CHAMBERS { return 1; }
        return bedrock_own_biome_ok(s, stype, bx, bz) as i32;
    }
    if stype == END_CITY {
        if is_viable_structure_pos(stype, &mut s.g, bx, bz, 0) == 0 { return 0; }
        return is_viable_end_city_terrain(&s.g, &s.sn, bx, bz);
    }
    if is_viable_structure_pos(stype, &mut s.g, bx, bz, 0) == 0 { return 0; }
    if s.mc >= MC_1_18 && s.dim == DIM_OVERWORLD && !is_viable_structure_terrain(stype, &mut s.g, bx, bz) {
        return 0;
    }
    1
}

fn overworld_gen(s: &State) -> std::borrow::Cow<'_, Generator> {
    if s.dim == DIM_OVERWORLD { return std::borrow::Cow::Borrowed(&s.g); }
    let mut og = Generator::new(s.mc, if s.large { LARGE_BIOMES } else { 0 });
    og.apply_seed(DIM_OVERWORLD, s.seed);
    std::borrow::Cow::Owned(og)
}

fn seed_of(lo: u32, hi: u32) -> u64 { ((hi as u64) << 32) | lo as u64 }

//==============================================================================
// Exported API
//==============================================================================

#[no_mangle] pub extern "C" fn ss_out_ptr() -> *mut i32 { out_buf().as_mut_ptr() }
#[no_mangle] pub extern "C" fn ss_outf_ptr() -> *mut f32 { out_f().as_mut_ptr() }
#[no_mangle] pub extern "C" fn ss_out_cap() -> i32 { OUT_CAP as i32 }
#[no_mangle] pub extern "C" fn ss_newest() -> i32 { MC_NEWEST }

#[no_mangle]
pub extern "C" fn ss_init(mc: i32, seed_lo: u32, seed_hi: u32, dim: i32, large_biomes: i32, bedrock: i32) -> i32 {
    let s = st();
    s.mc = mc;
    s.dim = dim;
    s.large = large_biomes != 0;
    s.bedrock = bedrock != 0;
    s.seed = seed_of(seed_lo, seed_hi);
    // Bedrock Nether/End generators use only the low 32 bits, sign-extended (unverified)
    let gen_seed = if s.bedrock && dim != DIM_OVERWORLD { seed_lo as i32 as i64 as u64 } else { s.seed };
    s.g = Generator::new(mc, if s.large { LARGE_BIOMES } else { 0 });
    s.g.apply_seed(dim, gen_seed);
    s.sn = init_surface_noise(dim, gen_seed);
    s.ready = true;
    0
}

#[no_mangle]
pub extern "C" fn ss_biomes(x: i32, z: i32, w: i32, h: i32, scale: i32, y: i32) -> i32 {
    let s = st();
    if !s.ready { return -1; }
    let r = Range { scale, x, z, sx: w, sz: h, y, sy: 1 };
    let need = s.g.min_cache_size(scale, w, 1, h);
    if need > OUT_CAP { return -2; }
    s.g.gen_biomes(out_buf(), r)
}

#[no_mangle]
pub extern "C" fn ss_heights(x: i32, z: i32, w: i32, h: i32) -> i32 {
    let s = st();
    if !s.ready { return -1; }
    if w as usize * h as usize > OUT_CAP { return -2; }
    s.g.map_approx_height(out_f(), Some(out_buf()), &s.sn, x, z, w, h)
}

#[no_mangle]
pub extern "C" fn ss_struct_info(stype: i32) -> i32 {
    let s = st();
    match struct_cfg(s, stype) {
        Some((rs, dim)) => { out_buf()[0] = dim; rs }
        None => 0,
    }
}

#[no_mangle]
pub extern "C" fn ss_structs(stype: i32, rx0: i32, rz0: i32, rx1: i32, rz1: i32, check: i32) -> i32 {
    let s = st();
    if !s.ready { return -1; }
    let (_, sdim) = match struct_cfg(s, stype) { Some(c) => c, None => return 0 };
    if sdim != s.dim { return 0; }
    let out = out_buf();
    let mut n = 0usize;
    for rz in rz0..=rz1 {
        for rx in rx0..=rx1 {
            let mut p = Pos::default();
            if !struct_pos(s, stype, s.seed, rx, rz, &mut p) { continue; }
            if check != 0 && viable(s, stype, p.x, p.z) == 0 { continue; }
            let mut extra = 0;
            if stype == VILLAGE && !s.bedrock {
                let mut sv = StructureVariant::default();
                let bid = s.g.biome_at(4, (p.x >> 2) + 2, 16, (p.z >> 2) + 2);
                if get_variant(&mut sv, stype, s.mc, s.seed, p.x, p.z, bid) {
                    extra = sv.abandoned as i32;
                }
            }
            if n * 3 + 3 > OUT_CAP { return n as i32; }
            out[n * 3] = p.x;
            out[n * 3 + 1] = p.z;
            out[n * 3 + 2] = extra;
            n += 1;
        }
    }
    n as i32
}

#[no_mangle]
pub extern "C" fn ss_strongholds(maxn: i32) -> i32 {
    let s = st();
    if !s.ready { return -1; }
    let og = overworld_gen(s);
    let mut sh = StrongholdIter::default();
    init_first_stronghold(Some(&mut sh), s.mc, s.seed);
    let out = out_buf();
    let mut n = 0;
    while n < maxn {
        let more = next_stronghold(&mut sh, Some(&og));
        out[(n * 2) as usize] = sh.pos.x;
        out[(n * 2 + 1) as usize] = sh.pos.z;
        n += 1;
        if more <= 0 { break; }
    }
    n
}

#[no_mangle]
pub extern "C" fn ss_spawn(accurate: i32) -> i32 {
    let s = st();
    if !s.ready { return -1; }
    let og = overworld_gen(s);
    let p = if accurate != 0 { get_spawn(&og) } else { estimate_spawn(&og, None) };
    let out = out_buf();
    out[0] = p.x;
    out[1] = p.z;
    0
}

#[no_mangle]
pub extern "C" fn ss_slime(cx: i32, cz: i32, w: i32, h: i32) -> i32 {
    if w as usize * h as usize > OUT_CAP { return -2; }
    let seed = st().seed;
    let out = out_buf();
    for j in 0..h {
        for i in 0..w {
            out[(j * w + i) as usize] = is_slime_chunk(seed, cx + i, cz + j) as i32;
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn ss_end_gateways() -> i32 {
    let s = st();
    if s.mc < MC_1_9 { return 0; }
    let src = get_fixed_end_gateways(s.seed);
    let out = out_buf();
    for (i, p) in src.iter().enumerate() {
        out[i * 2] = p.x;
        out[i * 2 + 1] = p.z;
    }
    20
}

#[allow(static_mut_refs)]
#[no_mangle]
pub extern "C" fn ss_biome_name(mc: i32, id: i32) -> *const u8 {
    match util::biome2str(mc, id) {
        Some(name) => unsafe {
            let b = name.as_bytes();
            let n = b.len().min(NAME_BUF.len() - 1);
            NAME_BUF[..n].copy_from_slice(&b[..n]);
            NAME_BUF[n] = 0;
            NAME_BUF.as_ptr()
        },
        None => std::ptr::null(),
    }
}

#[no_mangle]
pub extern "C" fn ss_biome_color(id: i32) -> i32 {
    let s = st();
    let colors = s.colors.get_or_insert_with(util::biome_colors);
    if !(0..=255).contains(&id) { return 0; }
    let c = colors[id as usize];
    ((c[0] as i32) << 16) | ((c[1] as i32) << 8) | c[2] as i32
}

#[allow(static_mut_refs)]
#[no_mangle]
pub extern "C" fn ss_mc_name(mc: i32) -> *const u8 {
    let name = util::mc2str(mc);
    unsafe {
        let b = name.as_bytes();
        let n = b.len().min(MC_BUF.len() - 1);
        MC_BUF[..n].copy_from_slice(&b[..n]);
        MC_BUF[n] = 0;
        MC_BUF.as_ptr()
    }
}

#[no_mangle]
pub extern "C" fn ss_set_edition(bedrock: i32) -> i32 { st().bedrock = bedrock != 0; 0 }

#[no_mangle]
pub extern "C" fn ss_reseed(seed_lo: u32, seed_hi: u32, with_surface: i32) -> i32 {
    let s = st();
    s.seed = seed_of(seed_lo, seed_hi);
    s.g.apply_seed(s.dim, s.seed);
    if with_surface != 0 { s.sn = init_surface_noise(s.dim, s.seed); }
    0
}

#[no_mangle]
pub extern "C" fn ss_biome_at(scale: i32, x: i32, y: i32, z: i32) -> i32 { st().g.biome_at(scale, x, y, z) }

#[no_mangle]
pub extern "C" fn ss_heights_sparse(x: i32, z: i32, step: i32, w: i32, h: i32) -> i32 {
    let s = st();
    if !s.ready { return -1; }
    if w as usize * h as usize > OUT_CAP { return -2; }
    if step <= 1 { return ss_heights(x, z, w, h); }
    let (of, ob) = (out_f(), out_buf());
    for j in 0..h {
        for i in 0..w {
            let mut y = [0f32; 1];
            let mut id = [0i32; 1];
            if s.g.map_approx_height(&mut y, Some(&mut id), &s.sn, x + i * step, z + j * step, 1, 1) != 0 {
                y[0] = 0.0;
                id[0] = -1;
            }
            of[(j * w + i) as usize] = y[0];
            ob[(j * w + i) as usize] = id[0];
        }
    }
    0
}

#[no_mangle]
pub extern "C" fn ss_biome_dim(mc: i32, id: i32) -> i32 {
    if !biome_exists(mc, id) { return 1000; }
    let d = get_dimension(id);
    if d == DIM_OVERWORLD && !is_overworld(mc, id) { return 1000; }
    d
}

#[no_mangle]
pub extern "C" fn ss_struct_pos(stype: i32, seed_lo: u32, seed_hi: u32, rx: i32, rz: i32) -> i32 {
    let s = st();
    let mut p = Pos::default();
    if !struct_pos(s, stype, seed_of(seed_lo, seed_hi), rx, rz, &mut p) { return 0; }
    let out = out_buf();
    out[0] = p.x;
    out[1] = p.z;
    1
}

#[no_mangle]
pub extern "C" fn ss_viable(stype: i32, bx: i32, bz: i32) -> i32 { viable(st(), stype, bx, bz) }

#[no_mangle]
pub extern "C" fn ss_stronghold_approx(seed_lo: u32, seed_hi: u32) -> i32 {
    let p = init_first_stronghold(None, st().mc, seed_of(seed_lo, seed_hi));
    let out = out_buf();
    out[0] = p.x;
    out[1] = p.z;
    0
}

#[no_mangle]
pub extern "C" fn ss_struct_avail(stype: i32, mc: i32, bedrock: i32) -> i32 {
    let s = st();
    let (save_mc, save_b) = (s.mc, s.bedrock);
    s.mc = mc;
    s.bedrock = bedrock != 0;
    let rs = match struct_cfg(s, stype) {
        Some((rs, dim)) => { out_buf()[0] = dim; rs }
        None => 0,
    };
    s.mc = save_mc;
    s.bedrock = save_b;
    rs
}
