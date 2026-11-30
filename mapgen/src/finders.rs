//! Structure placement, biome viability, strongholds and spawn
//! (port of the parts of cubiomes finders.c that Seedscape uses).
use crate::biomenoise::*;
use crate::biomes::*;
use crate::generator::Generator;
use crate::ids::*;
use crate::layers::*;
use crate::rng::*;
use std::f64::consts::PI;

pub const FEATURE: i32 = 0;
pub const DESERT_PYRAMID: i32 = 1;
pub const JUNGLE_PYRAMID: i32 = 2;
pub const SWAMP_HUT: i32 = 3;
pub const IGLOO: i32 = 4;
pub const VILLAGE: i32 = 5;
pub const OCEAN_RUIN: i32 = 6;
pub const SHIPWRECK: i32 = 7;
pub const MONUMENT: i32 = 8;
pub const MANSION: i32 = 9;
pub const OUTPOST: i32 = 10;
pub const RUINED_PORTAL: i32 = 11;
pub const RUINED_PORTAL_N: i32 = 12;
pub const ANCIENT_CITY: i32 = 13;
pub const TREASURE: i32 = 14;
pub const MINESHAFT: i32 = 15;
pub const DESERT_WELL: i32 = 16;
pub const GEODE: i32 = 17;
pub const FORTRESS: i32 = 18;
pub const BASTION: i32 = 19;
pub const END_CITY: i32 = 20;
pub const END_GATEWAY: i32 = 21;
pub const END_ISLAND: i32 = 22;
pub const TRAIL_RUINS: i32 = 23;
pub const TRIAL_CHAMBERS: i32 = 24;

#[derive(Clone, Copy, Default, Debug, PartialEq)]
pub struct Pos { pub x: i32, pub z: i32 }

#[derive(Clone, Copy, Default, Debug)]
pub struct StructureConfig { pub salt: i32, pub region_size: i32, pub chunk_range: i32, pub stype: i32, pub dim: i32, pub rarity: f32 }

const fn sc(salt: i32, region_size: i32, chunk_range: i32, stype: i32, dim: i32, rarity: f32) -> StructureConfig {
    StructureConfig { salt, region_size, chunk_range, stype, dim, rarity }
}

pub fn get_structure_config(st: i32, mc: i32) -> Option<StructureConfig> {
    let (c, ok) = match st {
        FEATURE => (sc(14357617, 32, 24, FEATURE, 0, 0.), mc <= MC_1_12),
        DESERT_PYRAMID => (sc(14357617, 32, 24, DESERT_PYRAMID, 0, 0.), mc >= MC_1_3),
        JUNGLE_PYRAMID => (sc(if mc <= MC_1_12 { 14357617 } else { 14357619 }, 32, 24, JUNGLE_PYRAMID, 0, 0.), mc >= MC_1_3),
        SWAMP_HUT => (sc(if mc <= MC_1_12 { 14357617 } else { 14357620 }, 32, 24, SWAMP_HUT, 0, 0.), mc >= MC_1_4),
        IGLOO => (sc(if mc <= MC_1_12 { 14357617 } else { 14357618 }, 32, 24, IGLOO, 0, 0.), mc >= MC_1_9),
        VILLAGE => (if mc <= MC_1_17 { sc(10387312, 32, 24, VILLAGE, 0, 0.) } else { sc(10387312, 34, 26, VILLAGE, 0, 0.) }, mc >= MC_B1_8),
        OCEAN_RUIN => (if mc <= MC_1_15 { sc(14357621, 16, 8, OCEAN_RUIN, 0, 0.) } else { sc(14357621, 20, 12, OCEAN_RUIN, 0, 0.) }, mc >= MC_1_13),
        SHIPWRECK => (if mc <= MC_1_15 { sc(165745295, 16, 8, SHIPWRECK, 0, 0.) } else { sc(165745295, 24, 20, SHIPWRECK, 0, 0.) }, mc >= MC_1_13),
        RUINED_PORTAL => (sc(34222645, 40, 25, RUINED_PORTAL, 0, 0.), mc >= MC_1_16_1),
        RUINED_PORTAL_N => (if mc <= MC_1_17 { sc(34222645, 25, 15, RUINED_PORTAL_N, DIM_NETHER, 0.) } else { sc(34222645, 40, 25, RUINED_PORTAL, DIM_NETHER, 0.) }, mc >= MC_1_16_1),
        MONUMENT => (sc(10387313, 32, 27, MONUMENT, 0, 0.), mc >= MC_1_8),
        END_CITY => (sc(10387313, 20, 9, END_CITY, DIM_END, 0.), mc >= MC_1_9),
        MANSION => (sc(10387319, 80, 60, MANSION, 0, 0.), mc >= MC_1_11),
        OUTPOST => (sc(165745296, 32, 24, OUTPOST, 0, 0.), mc >= MC_1_14),
        ANCIENT_CITY => (sc(20083232, 24, 16, ANCIENT_CITY, 0, 0.), mc >= MC_1_19_2),
        TREASURE => (sc(10387320, 1, 1, TREASURE, 0, 0.), mc >= MC_1_13),
        MINESHAFT => (sc(0, 1, 1, MINESHAFT, 0, 0.), mc >= MC_B1_8),
        FORTRESS => (if mc <= MC_1_15 { sc(0, 16, 8, FORTRESS, DIM_NETHER, 0.) } else { sc(30084232, 27, 23, FORTRESS, DIM_NETHER, 0.) }, mc >= MC_1_0),
        BASTION => (sc(30084232, 27, 23, BASTION, DIM_NETHER, 0.), mc >= MC_1_16_1),
        END_GATEWAY => (if mc <= MC_1_15 { sc(30000, 1, 1, END_GATEWAY, DIM_END, 700.) }
            else if mc <= MC_1_16 { sc(40013, 1, 1, END_GATEWAY, DIM_END, 700.) }
            else if mc <= MC_1_17 { sc(40013, 1, 1, END_GATEWAY, DIM_END, 1. / 700.) }
            else { sc(40000, 1, 1, END_GATEWAY, DIM_END, 1. / 700.) }, mc >= MC_1_13),
        END_ISLAND => (if mc <= MC_1_16 { sc(0, 1, 1, END_ISLAND, DIM_END, 14.) } else { sc(0, 1, 1, END_ISLAND, DIM_END, 1. / 14.) }, mc >= MC_1_13),
        DESERT_WELL => (if mc <= MC_1_15 { sc(30010, 1, 1, DESERT_WELL, 0, 1. / 1000.) }
            else if mc <= MC_1_17 { sc(40013, 1, 1, DESERT_WELL, 0, 1. / 1000.) }
            else { sc(40002, 1, 1, DESERT_WELL, 0, 1. / 1000.) }, mc >= MC_1_13),
        GEODE => (if mc <= MC_1_17 { sc(20000, 1, 1, GEODE, 0, 1. / 24.) } else { sc(20002, 1, 1, GEODE, 0, 1. / 24.) }, mc >= MC_1_17),
        TRAIL_RUINS => (sc(83469867, 34, 26, TRAIL_RUINS, 0, 0.), mc >= MC_1_20),
        TRIAL_CHAMBERS => (sc(94251327, 34, 22, TRIAL_CHAMBERS, 0, 0.), mc >= MC_1_21_1),
        _ => return None,
    };
    if ok { Some(c) } else { None }
}

const K: u64 = 0x5deece66d;
const M48: u64 = (1u64 << 48) - 1;

#[inline]
fn region_seed(seed: u64, rx: i32, rz: i32, salt: i32) -> u64 {
    seed.wrapping_add((rx as i64 as u64).wrapping_mul(341873128712))
        .wrapping_add((rz as i64 as u64).wrapping_mul(132897987541))
        .wrapping_add(salt as i64 as u64)
}

pub fn get_feature_chunk_in_region(c: &StructureConfig, seed: u64, rx: i32, rz: i32) -> Pos {
    let mut s = region_seed(seed, rx, rz, c.salt) ^ K;
    s = (s.wrapping_mul(K).wrapping_add(0xb)) & M48;
    let r = c.chunk_range as u64;
    let (x, z);
    if r & (r.wrapping_sub(1)) != 0 {
        x = (((s >> 17) as i32) as u64 % r) as i32;
        s = (s.wrapping_mul(K).wrapping_add(0xb)) & M48;
        z = (((s >> 17) as i32) as u64 % r) as i32;
    } else {
        x = (r.wrapping_mul(s >> 17) >> 31) as i32;
        s = (s.wrapping_mul(K).wrapping_add(0xb)) & M48;
        z = (r.wrapping_mul(s >> 17) >> 31) as i32;
    }
    Pos { x, z }
}
pub fn get_feature_pos(c: &StructureConfig, seed: u64, rx: i32, rz: i32) -> Pos {
    let p = get_feature_chunk_in_region(c, seed, rx, rz);
    Pos {
        x: ((rx as i64 as u64).wrapping_mul(c.region_size as u64).wrapping_add(p.x as i64 as u64) << 4) as i32,
        z: ((rz as i64 as u64).wrapping_mul(c.region_size as u64).wrapping_add(p.z as i64 as u64) << 4) as i32,
    }
}
pub fn get_large_structure_pos(c: &StructureConfig, seed: u64, rx: i32, rz: i32) -> Pos {
    let mut s = region_seed(seed, rx, rz, c.salt) ^ K;
    let r = c.chunk_range as i32;
    let mut step = || { s = (s.wrapping_mul(K).wrapping_add(0xb)) & M48; ((s >> 17) as i32) % r };
    let mut x = step();
    x += step();
    let mut z = step();
    z += step();
    x >>= 1;
    z >>= 1;
    Pos {
        x: ((rx as i64 as u64).wrapping_mul(c.region_size as u64).wrapping_add(x as i64 as u64) << 4) as i32,
        z: ((rz as i64 as u64).wrapping_mul(c.region_size as u64).wrapping_add(z as i64 as u64) << 4) as i32,
    }
}

pub fn set_attempt_seed(s: &mut u64, cx: i32, cz: i32) {
    *s ^= ((cx >> 4) as i64 as u64) ^ (((cz >> 4) as i64 as u64) << 4);
    let v = *s;
    set_seed(s, v);
    next(s, 31);
}

pub fn chunk_generate_rnd(world_seed: u64, cx: i32, cz: i32) -> u64 {
    let mut rnd = 0u64;
    set_seed(&mut rnd, world_seed);
    let a = next_long(&mut rnd).wrapping_mul(cx as i64 as u64);
    let b = next_long(&mut rnd).wrapping_mul(cz as i64 as u64);
    let v = a ^ b ^ world_seed;
    set_seed(&mut rnd, v);
    rnd
}

pub fn get_population_seed(mc: i32, ws: u64, x: i32, z: i32) -> u64 {
    let (mut a, mut b);
    if mc >= MC_1_18 {
        let mut xr = Xoroshiro::default();
        x_set_seed(&mut xr, ws);
        a = x_next_long_j(&mut xr);
        b = x_next_long_j(&mut xr);
    } else {
        let mut s = 0u64;
        set_seed(&mut s, ws);
        a = next_long(&mut s);
        b = next_long(&mut s);
    }
    if mc >= MC_1_13 {
        a |= 1;
        b |= 1;
    } else {
        a = ((a as i64) / 2).wrapping_mul(2).wrapping_add(1) as u64;
        b = ((b as i64) / 2).wrapping_mul(2).wrapping_add(1) as u64;
    }
    ((x as i64 as u64).wrapping_mul(a).wrapping_add((z as i64 as u64).wrapping_mul(b))) ^ ws
}

pub fn is_slime_chunk(seed: u64, cx: i32, cz: i32) -> bool {
    let mut rnd = seed;
    rnd = rnd.wrapping_add(cx.wrapping_mul(0x5ac0db) as i64 as u64);
    rnd = rnd.wrapping_add(cx.wrapping_mul(cx).wrapping_mul(0x4c1906) as i64 as u64);
    rnd = rnd.wrapping_add(cz.wrapping_mul(0x5f24f) as i64 as u64);
    rnd = rnd.wrapping_add((cz.wrapping_mul(cz) as i64 as u64).wrapping_mul(0x4307a7));
    rnd ^= 0x3ad8025f;
    let v = rnd;
    set_seed(&mut rnd, v);
    next_int(&mut rnd, 10) == 0
}

pub fn get_mineshafts(mc: i32, seed: u64, cx0: i32, cz0: i32, cx1: i32, cz1: i32, out: &mut Vec<Pos>, nout: usize) -> i32 {
    let mut s = 0u64;
    set_seed(&mut s, seed);
    let a = next_long(&mut s);
    let b = next_long(&mut s);
    let mut n = 0;
    for i in cx0..=cx1 {
        let aix = (i as i64 as u64).wrapping_mul(a) ^ seed;
        for j in cz0..=cz1 {
            set_seed(&mut s, aix ^ (j as i64 as u64).wrapping_mul(b));
            let hit = if mc >= MC_1_13 {
                next_double(&mut s) < 0.004
            } else {
                skip_next_n(&mut s, 1);
                if next_double(&mut s) < 0.004 {
                    let d = i.abs().max(j.abs());
                    d >= 80 || next_int(&mut s, 80) < d
                } else { false }
            };
            if hit {
                if out.len() < nout { out.push(Pos { x: i * 16, z: j * 16 }); }
                n += 1;
            }
        }
    }
    n
}

pub fn get_structure_pos(st: i32, mc: i32, seed: u64, rx: i32, rz: i32, pos: &mut Pos) -> bool {
    let c = match get_structure_config(st, mc) { Some(c) => c, None => return false };
    match st {
        FEATURE | DESERT_PYRAMID | JUNGLE_PYRAMID | SWAMP_HUT | IGLOO | VILLAGE | OCEAN_RUIN | SHIPWRECK |
        RUINED_PORTAL | RUINED_PORTAL_N | ANCIENT_CITY | TRAIL_RUINS | TRIAL_CHAMBERS => {
            *pos = get_feature_pos(&c, seed, rx, rz);
            true
        }
        MONUMENT | MANSION => { *pos = get_large_structure_pos(&c, seed, rx, rz); true }
        END_CITY => {
            *pos = get_large_structure_pos(&c, seed, rx, rz);
            (pos.x as i64 * pos.x as i64 + pos.z as i64 * pos.z as i64) >= 1008 * 1008
        }
        OUTPOST => {
            *pos = get_feature_pos(&c, seed, rx, rz);
            let mut s = seed;
            set_attempt_seed(&mut s, pos.x >> 4, pos.z >> 4);
            next_int(&mut s, 5) == 0
        }
        TREASURE => {
            pos.x = rx.wrapping_mul(16).wrapping_add(9);
            pos.z = rz.wrapping_mul(16).wrapping_add(9);
            let mut s = region_seed(seed, rx, rz, c.salt);
            let v = s;
            set_seed(&mut s, v);
            (next_float(&mut s) as f64) < 0.01
        }
        MINESHAFT => {
            let mut v = Vec::new();
            let n = get_mineshafts(mc, seed, rx, rz, rx, rz, &mut v, 1);
            if let Some(p) = v.first() { *pos = *p; }
            n != 0
        }
        FORTRESS => {
            if mc >= MC_1_18 {
                *pos = get_feature_pos(&c, seed, rx, rz);
                true
            } else if mc >= MC_1_16_1 {
                let mut s = seed;
                get_reg_pos(pos, &mut s, rx, rz, &c);
                next_int(&mut s, 5) < 2
            } else {
                let mut s = seed;
                set_attempt_seed(&mut s, rx.wrapping_mul(16), rz.wrapping_mul(16));
                let valid = next_int(&mut s, 3) == 0;
                pos.x = (rx.wrapping_mul(16) + next_int(&mut s, 8) + 4).wrapping_mul(16);
                pos.z = (rz.wrapping_mul(16) + next_int(&mut s, 8) + 4).wrapping_mul(16);
                valid
            }
        }
        BASTION => {
            if mc >= MC_1_18 {
                *pos = get_feature_pos(&c, seed, rx, rz);
                let mut s = chunk_generate_rnd(seed, pos.x >> 4, pos.z >> 4);
                next_int(&mut s, 5) >= 2
            } else {
                let mut s = seed;
                get_reg_pos(pos, &mut s, rx, rz, &c);
                next_int(&mut s, 5) >= 2
            }
        }
        END_GATEWAY | END_ISLAND | DESERT_WELL | GEODE => {
            pos.x = rx.wrapping_mul(16);
            pos.z = rz.wrapping_mul(16);
            let s0 = get_population_seed(mc, seed, pos.x, pos.z);
            if mc >= MC_1_18 {
                let mut xr = Xoroshiro::default();
                x_set_seed(&mut xr, s0.wrapping_add(c.salt as i64 as u64));
                if x_next_float(&mut xr) >= c.rarity { return false; }
                pos.x += x_next_int_j(&mut xr, 16);
                pos.z += x_next_int_j(&mut xr, 16);
            } else {
                let mut s = 0u64;
                set_seed(&mut s, s0.wrapping_add(c.salt as i64 as u64));
                if c.rarity < 1.0 {
                    if next_float(&mut s) >= c.rarity { return false; }
                } else if next_int(&mut s, c.rarity as i32) != 0 {
                    return false;
                }
                pos.x += next_int(&mut s, 16);
                pos.z += next_int(&mut s, 16);
            }
            true
        }
        _ => false,
    }
}

fn get_reg_pos(p: &mut Pos, s: &mut u64, rx: i32, rz: i32, c: &StructureConfig) {
    let v = region_seed(*s, rx, rz, c.salt);
    set_seed(s, v);
    p.x = ((rx as i64 as u64).wrapping_mul(c.region_size as u64).wrapping_add(next_int(s, c.chunk_range) as i64 as u64) << 4) as i32;
    p.z = ((rz as i64 as u64).wrapping_mul(c.region_size as u64).wrapping_add(next_int(s, c.chunk_range) as i64 as u64) << 4) as i32;
}

//==============================================================================
// Biome searches
//==============================================================================

#[inline]
fn id_matches(id: i32, b: u64, m: u64) -> bool {
    if id < 128 { b & 1u64.wrapping_shl(id as u32) != 0 } else { m & 1u64.wrapping_shl((id - 128) as u32) != 0 }
}

pub fn locate_biome(g: &Generator, mut x: i32, y: i32, mut z: i32, mut radius: i32, vb: u64, vm: u64, rng: &mut u64, passes: Option<&mut i32>) -> Pos {
    let mut out = Pos { x, z };
    let mut found: i32 = 0;
    if g.mc >= MC_1_18 {
        x >>= 2;
        z >>= 2;
        radius >>= 2;
        let mut dat = 0u64;
        for j in -radius..=radius {
            for i in -radius..=radius {
                let id = g.bn.sample(None, x + i, y, z + j, Some(&mut dat), 0);
                if !id_matches(id, vb, vm) { continue; }
                if found == 0 || next_int(rng, found + 1) == 0 {
                    out.x = (x + i) * 4;
                    out.z = (z + j) * 4;
                }
                found += 1;
            }
        }
    } else {
        let x1 = (x - radius) >> 2;
        let z1 = (z - radius) >> 2;
        let x2 = (x + radius) >> 2;
        let z2 = (z + radius) >> 2;
        let width = x2 - x1 + 1;
        let height = z2 - z1 + 1;
        let r = Range { scale: 4, x: x1, z: z1, sx: width, sz: height, y, sy: 1 };
        let mut ids = g.alloc_cache(r);
        g.gen_biomes(&mut ids, r);
        if g.mc >= MC_1_13 {
            let mut j = 2;
            for i in 0..width * height {
                if !id_matches(ids[i as usize], vb, vm) { continue; }
                if found == 0 || { let n = j; j += 1; next_int(rng, n) == 0 } {
                    out.x = (x1 + i % width) * 4;
                    out.z = (z1 + i / width) * 4;
                    found = 1;
                }
            }
            found = j - 2;
        } else {
            for i in 0..width * height {
                if !id_matches(ids[i as usize], vb, vm) { continue; }
                if found == 0 || next_int(rng, found + 1) == 0 {
                    out.x = (x1 + i % width) * 4;
                    out.z = (z1 + i / width) * 4;
                    found += 1;
                }
            }
        }
    }
    if let Some(p) = passes { *p = found; }
    out
}

pub fn are_biomes_viable(g: &Generator, x: i32, y: i32, z: i32, rad: i32, vb: u64, vm: u64, approx: i32) -> bool {
    let x1 = (x - rad) >> 2; let x2 = (x + rad) >> 2; let sx = x2 - x1 + 1;
    let z1 = (z - rad) >> 2; let z2 = (z + rad) >> 2; let sz = z2 - z1 + 1;
    let y = (y - rad) >> 2;
    let corners = [(x1, z1), (x2, z2), (x1, z2), (x2, z1)];
    let mut id = 0;
    for &(cx, cz) in &corners {
        id = g.biome_at(4, cx, y, cz);
        if id < 0 || !id_matches(id, vb, vm) { return false; }
    }
    if approx >= 1 { return true; }
    if g.mc >= MC_1_18 {
        for i in 0..sx {
            let mut dat = 0u64;
            for j in 0..sz {
                let id = g.bn.sample(None, x1 + i, y, z1 + j, Some(&mut dat), 0);
                if id < 0 || !id_matches(id, vb, vm) { return false; }
            }
        }
    } else {
        let r = Range { scale: 4, x: x1, z: z1, sx, sz, y, sy: 1 };
        let mut ids = g.alloc_cache(r);
        if g.gen_biomes(&mut ids, r) != 0 { return false; }
        for i in 0..(sx * sz) as usize {
            // note: tests the stale corner `id` for < 0, as cubiomes does
            if id < 0 || !id_matches(ids[i], vb, vm) { return false; }
        }
    }
    true
}

//==============================================================================
// Strongholds and spawn
//==============================================================================

pub fn is_stronghold_biome(mc: i32, id: i32) -> bool {
    if !is_overworld(mc, id) { return false; }
    if is_oceanic(id) { return false; }
    match id {
        plains | mushroom_fields | taiga_hills => mc >= MC_1_7,
        swamp => mc <= MC_1_6,
        river | frozen_river | beach | snowy_beach | swamp_hills => false,
        mushroom_field_shore => mc >= MC_1_13,
        stone_shore => mc <= MC_1_17,
        bamboo_jungle | bamboo_jungle_hills => mc <= MC_1_15 || mc >= MC_1_18,
        mangrove_swamp | deep_dark => false,
        _ => true,
    }
}

#[derive(Clone, Copy, Default, Debug)]
pub struct StrongholdIter {
    pub pos: Pos, pub nextapprox: Pos, pub index: i32, pub ringnum: i32, pub ringmax: i32, pub ringidx: i32,
    pub angle: f64, pub dist: f64, pub rnds: u64, pub mc: i32,
}

pub fn init_first_stronghold(sh: Option<&mut StrongholdIter>, mc: i32, s48: u64) -> Pos {
    let mut rnds = 0u64;
    set_seed(&mut rnds, s48);
    let angle = 2.0 * PI * next_double(&mut rnds);
    let dist = if mc >= MC_1_9 { (4.0 * 32.0) + (next_double(&mut rnds) - 0.5) * 32.0 * 2.5 } else { (1.25 + next_double(&mut rnds)) * 32.0 };
    let p = Pos {
        x: ((angle.cos() * dist).round() as i32).wrapping_mul(16).wrapping_add(8),
        z: ((angle.sin() * dist).round() as i32).wrapping_mul(16).wrapping_add(8),
    };
    if let Some(sh) = sh {
        *sh = StrongholdIter { pos: Pos::default(), nextapprox: p, index: 0, ringnum: 0, ringmax: 3, ringidx: 0, angle, dist, rnds, mc };
    }
    p
}

pub fn next_stronghold(sh: &mut StrongholdIter, g: Option<&Generator>) -> i32 {
    let (mut vb, mut vm) = (0u64, 0u64);
    for i in 0..64 {
        if is_stronghold_biome(sh.mc, i) { vb |= 1 << i; }
        if is_stronghold_biome(sh.mc, i + 128) { vm |= 1 << i; }
    }
    if sh.mc > MC_1_19_2 {
        if let Some(g) = g {
            let mut lbr = sh.rnds;
            let v = next_long(&mut sh.rnds);
            set_seed(&mut lbr, v);
            sh.pos = locate_biome(g, sh.nextapprox.x, 0, sh.nextapprox.z, 112, vb, vm, &mut lbr, None);
        } else {
            next_long(&mut sh.rnds);
            sh.pos = sh.nextapprox;
        }
    } else if sh.mc >= MC_B1_8 {
        let g = g.expect("generator required");
        let mut r = sh.rnds;
        sh.pos = locate_biome(g, sh.nextapprox.x, 0, sh.nextapprox.z, 112, vb, vm, &mut r, None);
        sh.rnds = r;
    } else {
        return 0;
    }
    sh.pos.x = (sh.pos.x & !15) + 4;
    sh.pos.z = (sh.pos.z & !15) + 4;
    sh.ringidx += 1;
    sh.angle += 2.0 * PI / sh.ringmax as f64;
    if sh.ringidx == sh.ringmax {
        sh.ringnum += 1;
        sh.ringidx = 0;
        sh.ringmax = sh.ringmax + 2 * sh.ringmax / (sh.ringnum + 1);
        if sh.ringmax > 128 - sh.index { sh.ringmax = 128 - sh.index; }
        sh.angle += next_double(&mut sh.rnds) * PI * 2.0;
    }
    if sh.mc >= MC_1_9 {
        sh.dist = (4.0 * 32.0) + (6.0 * sh.ringnum as f64 * 32.0) + (next_double(&mut sh.rnds) - 0.5) * 32.0 * 2.5;
    } else {
        sh.dist = (1.25 + next_double(&mut sh.rnds)) * 32.0;
    }
    sh.nextapprox.x = ((sh.angle.cos() * sh.dist).round() as i32).wrapping_mul(16).wrapping_add(8);
    sh.nextapprox.z = ((sh.angle.sin() * sh.dist).round() as i32).wrapping_mul(16).wrapping_add(8);
    sh.index += 1;
    (if sh.mc >= MC_1_9 { 128 } else { 3 }) - (sh.index - 1)
}

fn calc_fitness(g: &Generator, x: i32, z: i32) -> u64 {
    let mut np = [0i64; 6];
    g.bn.sample(Some(&mut np), x >> 2, 0, z >> 2, None, SAMPLE_NO_DEPTH | SAMPLE_NO_BIOME);
    const SPAWN_NP: [[i64; 2]; 7] = [
        [-10000, 10000], [-10000, 10000], [-1100, 10000], [-10000, 10000], [0, 0],
        [-10000, -1600], [1600, 10000],
    ];
    let qf = |v: i64, lo: i64, hi: i64| -> u64 {
        let a = (v as u64).wrapping_sub(hi as u64);
        let b = (v.wrapping_neg() as u64).wrapping_add(lo as u64);
        if (a as i64) > 0 { a } else if (b as i64) > 0 { b } else { 0 }
    };
    let mut ds = 0u64;
    for i in 0..5 {
        let q = qf(np[i], SPAWN_NP[i][0], SPAWN_NP[i][1]);
        ds = ds.wrapping_add(q.wrapping_mul(q));
    }
    let q = qf(np[5], SPAWN_NP[5][0], SPAWN_NP[5][1]);
    let ds1 = ds.wrapping_add(q.wrapping_mul(q));
    let q = qf(np[5], SPAWN_NP[6][0], SPAWN_NP[6][1]);
    let ds2 = ds.wrapping_add(q.wrapping_mul(q));
    ds = ds1.min(ds2);
    let a = (x as i64 * x as i64) as u64;
    let b = (z as i64 * z as i64) as u64;
    if g.mc <= MC_1_21_1 {
        let s = a.wrapping_add(b) as f64 / (2500.0 * 2500.0);
        ((s * s * 1e8) as u64).wrapping_add(ds)
    } else {
        ds.wrapping_mul(2048 * 2048).wrapping_add(a).wrapping_add(b)
    }
}

fn find_fittest(g: &Generator, pos: &mut Pos, fitness: &mut u64, maxrad: f64, step: f64) {
    let p = *pos;
    let mut rad = step;
    while rad <= maxrad {
        let mut ang = 0.0;
        while ang <= PI * 2.0 {
            let x = p.x + (ang.sin() * rad) as i32;
            let z = p.z + (ang.cos() * rad) as i32;
            let fit = calc_fitness(g, x, z);
            if fit < *fitness {
                pos.x = x;
                pos.z = z;
                *fitness = fit;
            }
            ang += step / rad;
        }
        rad += step;
    }
}

fn find_fittest_pos(g: &Generator) -> Pos {
    let mut spawn = Pos { x: 0, z: 0 };
    let mut fitness = calc_fitness(g, 0, 0);
    find_fittest(g, &mut spawn, &mut fitness, 2048.0, 512.0);
    find_fittest(g, &mut spawn, &mut fitness, 512.0, 32.0);
    spawn.x = (spawn.x & !15) + 8;
    spawn.z = (spawn.z & !15) + 8;
    spawn
}

pub fn estimate_spawn(g: &Generator, rng: Option<&mut u64>) -> Pos {
    let mut spawn = Pos { x: 0, z: 0 };
    if g.mc <= MC_B1_7 {
        return spawn;
    } else if g.mc <= MC_1_17 {
        let mut found = 0;
        let mut spawn_biomes: u64 = (1 << forest) | (1 << plains) | (1 << taiga) | (1 << taiga_hills) | (1 << wooded_hills) | (1 << jungle) | (1 << jungle_hills);
        if g.mc <= MC_1_0 { spawn_biomes = (1 << forest) | (1 << swamp) | (1 << taiga); }
        let mut s = 0u64;
        set_seed(&mut s, g.seed);
        spawn = locate_biome(g, 0, 63, 0, 256, spawn_biomes, 0, &mut s, Some(&mut found));
        if found == 0 { spawn.x = 8; spawn.z = 8; }
        if let Some(r) = rng { *r = s; }
    } else {
        spawn = find_fittest_pos(g);
    }
    spawn
}

fn grass_of(id: i32) -> i32 { get_biome_depth_and_scale(id).map(|t| t.2).unwrap_or(0) }

pub fn get_spawn(g: &Generator) -> Pos {
    let mut rng = 0u64;
    let mut spawn = estimate_spawn(g, Some(&mut rng));
    if g.mc <= MC_B1_7 { return spawn; }
    let sn = init_surface_noise(DIM_OVERWORLD, g.seed);
    if g.mc <= MC_1_12 {
        for _ in 0..1000 {
            let mut y = [0f32; 1];
            let mut id = [0i32; 1];
            g.map_approx_height(&mut y, Some(&mut id), &sn, spawn.x >> 2, spawn.z >> 2, 1, 1);
            let grass = grass_of(id[0]);
            if grass > 0 && y[0] >= grass as f32 { break; }
            spawn.x += next_int(&mut rng, 64) - next_int(&mut rng, 64);
            spawn.z += next_int(&mut rng, 64) - next_int(&mut rng, 64);
        }
    } else if g.mc <= MC_1_17 {
        let (mut j, mut k, mut u, mut v) = (0i32, 0i32, 0i32, -1i32);
        for _ in 0..1024 {
            if j > -16 && j <= 16 && k > -16 && k <= 16 {
                let mut y = [0f32; 16];
                let mut ids = [0i32; 16];
                let cx0 = (spawn.x & !15) + j * 16;
                let cz0 = (spawn.z & !15) + k * 16;
                g.map_approx_height(&mut y, Some(&mut ids), &sn, cx0 >> 2, cz0 >> 2, 4, 4);
                for ii in 0..4 {
                    for jj in 0..4 {
                        let grass = grass_of(ids[jj * 4 + ii]);
                        if grass <= 0 || y[jj * 4 + ii] < grass as f32 { continue; }
                        spawn.x = cx0 + ii as i32 * 4;
                        spawn.z = cz0 + jj as i32 * 4;
                        return spawn;
                    }
                }
            }
            if j == k || (j < 0 && j == -k) || (j > 0 && j == 1 - k) {
                let tmp = u;
                u = -v;
                v = tmp;
            }
            j += u;
            k += v;
        }
        spawn.x = (spawn.x & !15) + 8;
        spawn.z = (spawn.z & !15) + 8;
    } else {
        let (mut j, mut k, mut u, mut v) = (0i32, 0i32, 0i32, -1i32);
        for _ in 0..121 {
            if j >= -5 && j <= 5 && k >= -5 && k <= 5 {
                let cx0 = (spawn.x & !15) + j * 16;
                let cz0 = (spawn.z & !15) + k * 16;
                for ii in 0..4 {
                    for jj in 0..4 {
                        let mut y = [0f32; 1];
                        let mut id = [0i32; 1];
                        let x = cx0 + ii * 4;
                        let z = cz0 + jj * 4;
                        g.map_approx_height(&mut y, Some(&mut id), &sn, x >> 2, z >> 2, 1, 1);
                        if y[0] > 63.0 || id[0] == frozen_ocean || id[0] == deep_frozen_ocean || id[0] == frozen_river {
                            spawn.x = x;
                            spawn.z = z;
                            return spawn;
                        }
                    }
                }
            }
            if j == k || (j < 0 && j == -k) || (j > 0 && j == 1 - k) {
                let tmp = u;
                u = -v;
                v = tmp;
            }
            j += u;
            k += v;
        }
        spawn.x = (spawn.x & !15) + 8;
        spawn.z = (spawn.z & !15) + 8;
    }
    spawn
}

//==============================================================================
// Structure viability
//==============================================================================

pub fn is_viable_feature_biome(mc: i32, st: i32, b: i32) -> bool {
    match st {
        DESERT_PYRAMID => b == desert || b == desert_hills,
        JUNGLE_PYRAMID => b == jungle || b == jungle_hills || b == bamboo_jungle || b == bamboo_jungle_hills,
        SWAMP_HUT => b == swamp,
        IGLOO => mc > MC_1_8 && (b == snowy_tundra || b == snowy_taiga || b == snowy_slopes),
        OCEAN_RUIN => mc > MC_1_12 && is_oceanic(b),
        SHIPWRECK => mc > MC_1_12 && (is_oceanic(b) || b == beach || b == snowy_beach),
        RUINED_PORTAL | RUINED_PORTAL_N => mc >= MC_1_16_1,
        ANCIENT_CITY => mc > MC_1_18 && b == deep_dark,
        TRAIL_RUINS => mc > MC_1_19 && matches!(b, taiga | snowy_taiga | old_growth_pine_taiga | old_growth_spruce_taiga | old_growth_birch_forest | jungle),
        TRIAL_CHAMBERS => mc > MC_1_20 && b != deep_dark && is_overworld(mc, b),
        TREASURE => mc > MC_1_12 && (b == beach || b == snowy_beach),
        MINESHAFT => is_overworld(mc, b),
        DESERT_WELL => b == desert,
        MONUMENT => mc > MC_1_7 && is_deep_ocean(b),
        OUTPOST if mc <= MC_1_13 => false,
        OUTPOST if mc >= MC_1_18 => matches!(b, desert | plains | savanna | snowy_plains | taiga | meadow | frozen_peaks | jagged_peaks | stony_peaks | snowy_slopes | grove | cherry_grove),
        OUTPOST | VILLAGE => {
            if b == plains || b == desert || b == savanna { return true; }
            if mc >= MC_1_10 && b == taiga { return true; }
            if mc >= MC_1_14 && b == snowy_tundra { return true; }
            if mc >= MC_1_18 && b == meadow { return true; }
            false
        }
        MANSION => mc > MC_1_10 && (b == dark_forest || b == dark_forest_hills),
        FORTRESS => matches!(b, nether_wastes | soul_sand_valley | warped_forest | crimson_forest | basalt_deltas),
        BASTION => mc > MC_1_15 && matches!(b, nether_wastes | soul_sand_valley | warped_forest | crimson_forest),
        END_CITY => mc > MC_1_8 && (b == end_midlands || b == end_highlands),
        END_GATEWAY => mc > MC_1_12 && b == end_highlands,
        _ => false,
    }
}

/// Post-filter of the "viable biome" layer variant: 0 = keep going, 1 = abort (required biome absent).
pub fn viable_biome_check(st: i32, out: &[i32]) -> i32 {
    for &b in out {
        let hit = match st {
            DESERT_PYRAMID | DESERT_WELL => b == desert || is_mesa(b),
            JUNGLE_PYRAMID => b == jungle,
            SWAMP_HUT => b == swamp,
            IGLOO => b == snowy_tundra || b == snowy_taiga,
            TREASURE | OCEAN_RUIN | SHIPWRECK | MONUMENT => is_oceanic(b),
            MANSION => b == dark_forest,
            _ => true,
        };
        if hit { return 0; }
    }
    1
}
pub fn viable_shore_check(st: i32, mc: i32, out: &[i32]) -> i32 {
    for &b in out {
        let hit = match st {
            DESERT_PYRAMID | JUNGLE_PYRAMID | SWAMP_HUT | IGLOO | OCEAN_RUIN | SHIPWRECK | VILLAGE | MONUMENT |
            MANSION | TREASURE | DESERT_WELL => is_viable_feature_biome(mc, st, b),
            _ => true,
        };
        if hit { return 0; }
    }
    1
}

#[derive(Clone, Copy, Default, Debug)]
pub struct StructureVariant {
    pub abandoned: bool, pub start: i32, pub biome: i32, pub rotation: i32,
    pub x: i32, pub y: i32, pub z: i32, pub sx: i32, pub sy: i32, pub sz: i32,
}

pub fn get_variant(r: &mut StructureVariant, st: i32, mc: i32, seed: u64, x: i32, z: i32, biome_id: i32) -> bool {
    let mut rng = chunk_generate_rnd(seed, x >> 4, z >> 4);
    *r = StructureVariant { start: -1, biome: -1, y: 320, ..Default::default() };
    let (sx, sy, sz);
    match st {
        VILLAGE => {
            if mc <= MC_1_9 { return false; }
            if !is_viable_feature_biome(mc, VILLAGE, biome_id) { return false; }
            if mc <= MC_1_13 {
                skip_next_n(&mut rng, if mc == MC_1_13 { 10 } else { 11 });
                r.abandoned = next_int(&mut rng, 50) == 0;
                return true;
            }
            r.biome = biome_id;
            r.rotation = next_int(&mut rng, 4);
            // (threshold, start, sx, sy, sz, abandoned)
            let table: &[(i32, i32, i32, i32, i32, bool)] = match biome_id {
                meadow | plains => {
                    if biome_id == meadow { r.biome = plains; }
                    &[(50, 0, 9, 4, 9, false), (100, 1, 10, 7, 10, false), (150, 2, 8, 5, 15, false), (200, 3, 11, 9, 11, false),
                      (201, 0, 9, 4, 9, true), (202, 1, 10, 7, 10, true), (203, 2, 8, 5, 15, true), (204, 3, 11, 9, 11, true)]
                }
                desert => &[(98, 1, 17, 6, 9, false), (196, 2, 12, 6, 12, false), (245, 3, 15, 6, 15, false),
                            (247, 1, 17, 6, 9, true), (249, 2, 12, 6, 12, true), (250, 3, 15, 6, 15, true)],
                savanna => &[(100, 1, 14, 5, 12, false), (150, 2, 11, 6, 11, false), (300, 3, 9, 6, 11, false), (450, 4, 9, 6, 9, false),
                             (452, 1, 14, 5, 12, true), (453, 2, 11, 6, 11, true), (456, 3, 9, 6, 11, true), (459, 4, 9, 6, 9, true)],
                taiga => &[(49, 1, 22, 3, 18, false), (98, 2, 9, 7, 9, false), (99, 1, 22, 3, 18, true), (100, 2, 9, 7, 9, true)],
                snowy_tundra => &[(100, 1, 12, 8, 8, false), (150, 2, 11, 5, 9, false), (300, 3, 7, 7, 7, false),
                                  (302, 1, 12, 8, 8, true), (303, 2, 11, 5, 9, true), (306, 3, 7, 7, 7, true)],
                _ => return false,
            };
            let t = next_int(&mut rng, table[table.len() - 1].0);
            let e = table.iter().find(|e| t < e.0).copied().unwrap();
            r.start = e.1;
            sx = e.2; sy = e.3; sz = e.4;
            r.abandoned = e.5;
        }
        BASTION => {
            r.rotation = next_int(&mut rng, 4);
            r.start = next_int(&mut rng, 4);
            if mc == MC_1_16_1 { std::mem::swap(&mut r.start, &mut r.rotation); }
            let d = match r.start { 0 => (46, 24, 46), 1 => (30, 24, 48), 2 => (38, 48, 38), _ => (16, 32, 32) };
            sx = d.0; sy = d.1; sz = d.2;
        }
        ANCIENT_CITY => {
            r.rotation = next_int(&mut rng, 4);
            r.start = 1 + next_int(&mut rng, 3);
            let (sx, sy, sz) = (18, 31, 41);
            let (mut x, mut z) = (x, z);
            let (xg, xl, zg, zl) = ((x > 0) as i32, (x < 0) as i32, (z > 0) as i32, (z < 0) as i32);
            match r.rotation {
                0 => { x = -xg; z = -zg; r.sx = sx; r.sz = sz; }
                1 => { x = xl - sz; z = -zg; r.sx = sz; r.sz = sx; }
                2 => { x = xl - sx; z = zl - sz; r.sx = sx; r.sz = sz; }
                _ => { x = -xg; z = zl - sx; r.sx = sz; r.sz = sx; }
            }
            let (ax, az) = (13, 20);
            match r.rotation {
                0 => { r.x = x - ax; r.z = z - az; }
                1 => { r.x = x + az; r.z = z - ax; }
                2 => { r.x = x + ax; r.z = z + az; }
                _ => { r.x = x - az; r.z = z + ax; }
            }
            r.y = -27;
            r.sy = sy;
            return true;
        }
        MONUMENT => {
            r.x = -29; r.z = -29;
            r.sx = 58; r.sz = 58;
            return true;
        }
        TRIAL_CHAMBERS => {
            r.y = next_int(&mut rng, 1 + 20) - 40;
            r.rotation = next_int(&mut rng, 4);
            r.start = next_int(&mut rng, 2);
            r.sx = 19; r.sy = 20; r.sz = 19;
            match r.rotation {
                0 => {}
                1 => { r.x = 1 - r.sz; r.z = 0; }
                2 => { r.x = 1 - r.sx; r.z = 1 - r.sz; }
                _ => { r.x = 0; r.z = 1 - r.sx; }
            }
            return true;
        }
        _ => return false,
    }
    // village / bastion rotation
    r.sy = sy;
    if mc >= MC_1_18 {
        match r.rotation {
            0 => { r.x = 0; r.z = 0; r.sx = sx; r.sz = sz; }
            1 => { r.x = 1 - sz; r.z = 0; r.sx = sz; r.sz = sx; }
            2 => { r.x = 1 - sx; r.z = 1 - sz; r.sx = sx; r.sz = sz; }
            _ => { r.x = 0; r.z = 1 - sx; r.sx = sz; r.sz = sx; }
        }
    } else {
        let (xl, zl) = ((x < 0) as i32, (z < 0) as i32);
        match r.rotation {
            0 => { r.x = 0; r.z = 0; r.sx = sx; r.sz = sz; }
            1 => { r.x = xl - sz; r.z = 0; r.sx = sz; r.sz = sx; }
            2 => { r.x = xl - sx; r.z = zl - sz; r.sx = sx; r.sz = sz; }
            _ => { r.x = 0; r.z = zl - sx; r.sx = sz; r.sz = sx; }
        }
    }
    true
}

const MONUMENT_BIOMES2: u64 = (1 << deep_frozen_ocean) | (1 << deep_cold_ocean) | (1 << deep_ocean) | (1 << deep_lukewarm_ocean) | (1 << deep_warm_ocean);
const MONUMENT_BIOMES1: u64 = (1 << ocean) | (1 << deep_ocean) | (1 << river) | (1 << frozen_river) | (1 << frozen_ocean) | (1 << deep_frozen_ocean) |
    (1 << cold_ocean) | (1 << deep_cold_ocean) | (1 << lukewarm_ocean) | (1 << deep_lukewarm_ocean) | (1 << warm_ocean) | (1 << deep_warm_ocean);

#[inline]
fn jig_sample(chunk: i64, off: i32, size: i32) -> i32 {
    // (chunk*32 + 2*off + size-1) / 2 >> 2, with C's truncating division
    (((chunk * 32 + 2 * off as i64 + size as i64 - 1) / 2) >> 2) as i32
}

pub fn is_viable_structure_pos(st: i32, g: &mut Generator, x: i32, z: i32, flags: u32) -> i32 {
    let chunk_x = (x >> 4) as i64;
    let chunk_z = (z >> 4) as i64;

    if g.dim == DIM_NETHER {
        if st == FORTRESS && g.mc <= MC_1_17 { return 1; }
        if g.mc <= MC_1_15 { return 0; }
        if st == RUINED_PORTAL_N { return 1; }
        if st == FORTRESS {
            let c = match get_structure_config(FORTRESS, g.mc) { Some(c) => c, None => return 0 };
            let mut rp = Pos { x: floordiv(x, c.region_size << 4), z: floordiv(z, c.region_size << 4) };
            let (rx, rz) = (rp.x, rp.z);
            if !get_structure_pos(BASTION, g.mc, g.seed, rx, rz, &mut rp) { return 1; }
            return (is_viable_structure_pos(BASTION, g, x, z, flags) == 0) as i32;
        }
        let mut sample_y = 0;
        let (sample_x, sample_z);
        if g.mc >= MC_1_18 && st == BASTION {
            let mut sv = StructureVariant::default();
            get_variant(&mut sv, BASTION, g.mc, g.seed, x, z, -1);
            sample_x = jig_sample(chunk_x, sv.x, sv.sx);
            sample_z = jig_sample(chunk_z, sv.z, sv.sz);
            if g.mc >= MC_1_19_2 { sample_y = 33 >> 2; }
        } else {
            sample_x = (chunk_x * 4) as i32 + 2;
            sample_z = (chunk_z * 4) as i32 + 2;
        }
        let id = g.biome_at(4, sample_x, sample_y, sample_z);
        return is_viable_feature_biome(g.mc, st, id) as i32;
    } else if g.dim == DIM_END {
        match st {
            END_CITY => if g.mc <= MC_1_8 { return 0; },
            END_GATEWAY => if g.mc <= MC_1_12 { return 0; },
            _ => return 0,
        }
        let id = g.biome_at(16, chunk_x as i32, 0, chunk_z as i32);
        return if is_viable_feature_biome(g.mc, st, id) { id } else { 0 };
    }

    // Overworld
    if g.mc <= MC_B1_7 {
        // cubiomes reads the (absent) layer stack here; every beta check fails except mineshafts
        return (st == MINESHAFT) as i32;
    }
    let layered = g.mc <= MC_1_17;
    let mut saved = None;
    if layered {
        saved = Some((g.ls.layers[L_BIOME_256].clone(), g.ls.layers[L_SHORE_16].clone(), g.entry));
        let data = [st, g.mc];
        g.ls.layers[L_BIOME_256].data = data;
        g.ls.layers[L_BIOME_256].get_map = MapFn::ViableBiome;
        g.ls.layers[L_SHORE_16].data = data;
        g.ls.layers[L_SHORE_16].get_map = MapFn::ViableShore;
    }
    let viable = viable_overworld(st, g, x, z, flags, chunk_x, chunk_z);
    if let Some((lb, ls, e)) = saved {
        g.ls.layers[L_BIOME_256] = lb;
        g.ls.layers[L_SHORE_16] = ls;
        g.entry = e;
    }
    viable
}

fn viable_overworld(st: i32, g: &mut Generator, x: i32, z: i32, flags: u32, chunk_x: i64, chunk_z: i64) -> i32 {
    let mc = g.mc;
    let ok = |v: bool| -> i32 { v as i32 };
    let feature = |g: &mut Generator| -> i32 {
        let (sx, sz);
        if g.mc <= MC_1_15 {
            g.entry = Some(L_VORONOI_1);
            sx = (chunk_x * 16 + 9) as i32;
            sz = (chunk_z * 16 + 9) as i32;
        } else {
            if g.mc <= MC_1_17 { g.entry = Some(L_RIVER_MIX_4); }
            sx = (chunk_x * 4 + 2) as i32;
            sz = (chunk_z * 4 + 2) as i32;
        }
        let id = g.biome_at(0, sx, 319 >> 2, sz);
        ok(id >= 0 && is_viable_feature_biome(g.mc, st, id))
    };
    match st {
        TRAIL_RUINS => if mc <= MC_1_19 { 0 } else { feature(g) },
        OCEAN_RUIN | SHIPWRECK | TREASURE => if mc <= MC_1_12 { 0 } else { feature(g) },
        IGLOO => if mc <= MC_1_8 { 0 } else { feature(g) },
        DESERT_PYRAMID | JUNGLE_PYRAMID | SWAMP_HUT => feature(g),
        DESERT_WELL => {
            let (sx, sz);
            if mc <= MC_1_15 {
                g.entry = Some(L_VORONOI_1);
                sx = x; sz = z;
            } else {
                if mc <= MC_1_17 { g.entry = Some(L_RIVER_MIX_4); }
                sx = x >> 2; sz = z >> 2;
            }
            let id = g.biome_at(0, sx, 319 >> 2, sz);
            ok(id >= 0 && is_viable_feature_biome(mc, st, id))
        }
        VILLAGE => {
            if mc <= MC_1_17 {
                let (sx, sz);
                if mc == MC_1_15 {
                    g.entry = Some(L_VORONOI_1);
                    sx = (chunk_x * 16 + 9) as i32; sz = (chunk_z * 16 + 9) as i32;
                } else {
                    g.entry = Some(L_RIVER_MIX_4);
                    sx = (chunk_x * 4 + 2) as i32; sz = (chunk_z * 4 + 2) as i32;
                }
                let mut id = g.biome_at(0, sx, 0, sz);
                if id < 0 || !is_viable_feature_biome(mc, st, id) { return 0; }
                if flags != 0 && id as u32 != flags { return 0; }
                if mc <= MC_1_9 {
                    id = g.biome_at(1, (chunk_x * 16 + 2) as i32, 0, (chunk_z * 16 + 2) as i32);
                    if id < 0 || !is_viable_feature_biome(mc, st, id) { return 0; }
                }
                if id == 0 { 1 } else { id }
            } else {
                for &v in &[plains, desert, savanna, taiga, snowy_tundra] {
                    if flags != 0 && flags != v as u32 { continue; }
                    let mut sv = StructureVariant::default();
                    get_variant(&mut sv, VILLAGE, mc, g.seed, x, z, v);
                    let sx = jig_sample(chunk_x, sv.x, sv.sx);
                    let sz = jig_sample(chunk_z, sv.z, sv.sz);
                    let id = g.biome_at(0, sx, 319 >> 2, sz);
                    if id == v || (id == meadow && v == plains) {
                        return if v == 0 { 1 } else { v };
                    }
                }
                0
            }
        }
        OUTPOST => {
            if mc <= MC_1_13 { return 0; }
            let mut rng = g.seed;
            set_attempt_seed(&mut rng, chunk_x as i32, chunk_z as i32);
            if next_int(&mut rng, 5) != 0 { return 0; }
            let vc = match get_structure_config(VILLAGE, mc) { Some(c) => c, None => return 0 };
            let (cx0, cx1, cz0, cz1) = (chunk_x as i32 - 10, chunk_x as i32 + 10, chunk_z as i32 - 10, chunk_z as i32 + 10);
            let (rx0, rx1) = (floordiv(cx0, vc.region_size), floordiv(cx1, vc.region_size));
            let (rz0, rz1) = (floordiv(cz0, vc.region_size), floordiv(cz1, vc.region_size));
            for rz in rz0..=rz1 {
                for rx in rx0..=rx1 {
                    let p = get_feature_pos(&vc, g.seed, rx, rz);
                    let (cx, cz) = (p.x >> 4, p.z >> 4);
                    if cx >= cx0 && cx <= cx1 && cz >= cz0 && cz <= cz1 {
                        if mc >= MC_1_16_1 { return 0; }
                        if is_viable_structure_pos(VILLAGE, g, p.x, p.z, 0) != 0 { return 0; }
                    }
                }
            }
            let (sx, sz);
            if mc >= MC_1_18 {
                let mut rng = chunk_generate_rnd(g.seed, chunk_x as i32, chunk_z as i32);
                let (ox, oz) = match next_int(&mut rng, 4) { 0 => (15, 15), 1 => (-15, 15), 2 => (-15, -15), _ => (15, -15) };
                sx = (((chunk_x * 32 + ox) / 2) >> 2) as i32;
                sz = (((chunk_z * 32 + oz) / 2) >> 2) as i32;
            } else if mc >= MC_1_16_1 {
                g.entry = Some(L_RIVER_MIX_4);
                sx = (chunk_x * 4 + 2) as i32; sz = (chunk_z * 4 + 2) as i32;
            } else {
                g.entry = Some(L_VORONOI_1);
                sx = (chunk_x * 16 + 9) as i32; sz = (chunk_z * 16 + 9) as i32;
            }
            let id = g.biome_at(0, sx, 319 >> 2, sz);
            ok(id >= 0 && is_viable_feature_biome(mc, st, id))
        }
        MONUMENT => {
            if mc <= MC_1_7 { return 0; }
            if mc == MC_1_8 {
                let id = g.biome_at(1, (chunk_x * 16 + 8) as i32, 0, (chunk_z * 16 + 8) as i32);
                if id < 0 || !is_deep_ocean(id) { return 0; }
            } else if mc <= MC_1_17 {
                g.entry = Some(L_SHORE_16);
                let id = g.biome_at(0, chunk_x as i32, 0, chunk_z as i32);
                if id < 0 || !is_deep_ocean(id) { return 0; }
            }
            let sx = (chunk_x * 16 + 8) as i32;
            let sz = (chunk_z * 16 + 8) as i32;
            if mc >= MC_1_9 && mc <= MC_1_17 {
                if !are_biomes_viable(g, sx, 63, sz, 16, MONUMENT_BIOMES2, 0, 0) { return 0; }
            } else if mc >= MC_1_18 {
                let id = g.biome_at(4, sx >> 2, 36 >> 2, sz >> 2);
                if !is_deep_ocean(id) { return 0; }
            }
            ok(are_biomes_viable(g, sx, 63, sz, 29, MONUMENT_BIOMES1, 0, 0))
        }
        MANSION => {
            if mc <= MC_1_10 { return 0; }
            if mc <= MC_1_17 {
                let sx = (chunk_x * 16 + 8) as i32;
                let sz = (chunk_z * 16 + 8) as i32;
                let b = 1u64 << dark_forest;
                let m = 1u64 << (dark_forest_hills - 128);
                ok(are_biomes_viable(g, sx, 0, sz, 32, b, m, 0))
            } else {
                let sx = (chunk_x * 16 + 7) as i32;
                let sz = (chunk_z * 16 + 7) as i32;
                let id = g.biome_at(4, sx >> 2, 319 >> 2, sz >> 2);
                ok(id >= 0 && is_viable_feature_biome(mc, st, id))
            }
        }
        RUINED_PORTAL | RUINED_PORTAL_N => ok(mc > MC_1_15),
        GEODE => ok(mc > MC_1_16),
        ANCIENT_CITY | TRIAL_CHAMBERS => {
            if st == ANCIENT_CITY && mc <= MC_1_18 { return 0; }
            if st == TRIAL_CHAMBERS && mc <= MC_1_20 { return 0; }
            let mut sv = StructureVariant::default();
            get_variant(&mut sv, st, mc, g.seed, x, z, -1);
            let sx = jig_sample(chunk_x, sv.x, sv.sx);
            let sz = jig_sample(chunk_z, sv.z, sv.sz);
            let id = g.biome_at(4, sx, sv.y >> 2, sz);
            ok(id >= 0 && is_viable_feature_biome(mc, st, id))
        }
        MINESHAFT => 1,
        _ => 0,
    }
}

pub fn is_viable_structure_terrain(st: i32, g: &mut Generator, mut x: i32, mut z: i32) -> bool {
    if g.mc <= MC_1_17 { return true; }
    let (sx, sz);
    if st == DESERT_PYRAMID || st == JUNGLE_PYRAMID {
        sx = if st == DESERT_PYRAMID { 21 } else { 12 };
        sz = if st == DESERT_PYRAMID { 21 } else { 15 };
    } else if st == MANSION {
        let (cx, cz) = (x >> 4, z >> 4);
        let mut rng = chunk_generate_rnd(g.seed, cx, cz);
        let rot = next_int(&mut rng, 4);
        let (mut a, mut b) = (5, 5);
        if rot == 0 { a = -5; }
        if rot == 1 { a = -5; b = -5; }
        if rot == 2 { b = -5; }
        sx = a; sz = b;
        x = cx * 16 + 7;
        z = cz * 16 + 7;
    } else {
        return true;
    }
    let corners = [
        ((x + 0) as f64 / 4.0, (z + 0) as f64 / 4.0),
        ((x + sx) as f64 / 4.0, (z + sz) as f64 / 4.0),
        ((x + 0) as f64 / 4.0, (z + sz) as f64 / 4.0),
        ((x + sx) as f64 / 4.0, (z + 0) as f64 / 4.0),
    ];
    let nptype = g.bn.nptype;
    g.bn.nptype = NP_DEPTH;
    let mut ret = true;
    for &(cx, cz) in &corners {
        let depth = g.bn.sample_climate_para(None, cx, cz);
        if depth < 0.48 { ret = false; break; }
    }
    g.bn.nptype = nptype;
    ret
}

pub fn is_viable_end_city_terrain(g: &Generator, sn: &SurfaceNoise, block_x: i32, block_z: i32) -> i32 {
    let en = &g.en;
    let chunk_x = block_x >> 4;
    let chunk_z = block_z >> 4;
    let bx = chunk_x * 16 + 7;
    let bz = chunk_z * 16 + 7;
    let cellx = bx >> 3;
    let cellz = bz >> 3;
    const Y0: i32 = 15;
    const Y1: i32 = 18;
    const YN: usize = (Y1 - Y0 + 1) as usize;
    let mut ncol = [[[0f64; YN]; 3]; 3];
    let col = |c: &mut [f64; YN], x: i32, z: i32| sample_noise_column_end(c, sn, en, x, z, Y0, Y1);
    col(&mut ncol[0][0], cellx, cellz);
    col(&mut ncol[0][1], cellx, cellz + 1);
    col(&mut ncol[1][0], cellx + 1, cellz);
    col(&mut ncol[1][1], cellx + 1, cellz + 1);
    let hgt = |n: &[[[f64; YN]; 3]; 3], a: (usize, usize), b: (usize, usize), c: (usize, usize), d: (usize, usize), dx: i32, dz: i32| {
        get_surface_height(&n[a.0][a.1], &n[b.0][b.1], &n[c.0][c.1], &n[d.0][d.1], Y0, Y1, 4, (dx & 7) as f64 / 8.0, (dz & 7) as f64 / 8.0)
    };
    let mut h00 = hgt(&ncol, (0, 0), (0, 1), (1, 0), (1, 1), bx, bz);
    let mut cs = 0u64;
    if en.mc <= MC_1_18 {
        set_seed(&mut cs, (chunk_x as i64 as u64).wrapping_add((chunk_z as i64 as u64).wrapping_mul(10387313)));
    } else {
        cs = chunk_generate_rnd(g.seed, chunk_x, chunk_z);
    }
    let (h01, h10, h11);
    match next_int(&mut cs, 4) {
        0 => {
            col(&mut ncol[0][2], cellx, cellz + 2);
            col(&mut ncol[1][2], cellx + 1, cellz + 2);
            col(&mut ncol[2][0], cellx + 2, cellz);
            col(&mut ncol[2][1], cellx + 2, cellz + 1);
            col(&mut ncol[2][2], cellx + 2, cellz + 2);
            h01 = hgt(&ncol, (0, 1), (0, 2), (1, 1), (1, 2), bx, bz + 5);
            h10 = hgt(&ncol, (1, 0), (1, 1), (2, 0), (2, 1), bx + 5, bz);
            h11 = hgt(&ncol, (1, 1), (1, 2), (2, 1), (2, 2), bx + 5, bz + 5);
        }
        1 => {
            col(&mut ncol[0][2], cellx, cellz + 2);
            col(&mut ncol[1][2], cellx + 1, cellz + 2);
            h01 = hgt(&ncol, (0, 1), (0, 2), (1, 1), (1, 2), bx, bz + 5);
            h10 = hgt(&ncol, (0, 0), (0, 1), (1, 0), (1, 1), bx - 5, bz);
            h11 = hgt(&ncol, (0, 1), (0, 2), (1, 1), (1, 2), bx - 5, bz + 5);
        }
        2 => {
            h01 = hgt(&ncol, (0, 0), (0, 1), (1, 0), (1, 1), bx, bz - 5);
            h10 = hgt(&ncol, (0, 0), (0, 1), (1, 0), (1, 1), bx - 5, bz);
            h11 = hgt(&ncol, (0, 0), (0, 1), (1, 0), (1, 1), bx - 5, bz - 5);
        }
        3 => {
            col(&mut ncol[2][0], cellx + 2, cellz);
            col(&mut ncol[2][1], cellx + 2, cellz + 1);
            h01 = hgt(&ncol, (0, 0), (0, 1), (1, 0), (1, 1), bx, bz - 5);
            h10 = hgt(&ncol, (1, 0), (1, 1), (2, 0), (2, 1), bx + 5, bz);
            h11 = hgt(&ncol, (1, 0), (1, 1), (2, 0), (2, 1), bx + 5, bz - 5);
        }
        _ => return 0,
    }
    if h01 < h00 { h00 = h01; }
    if h10 < h00 { h00 = h10; }
    if h11 < h00 { h00 = h11; }
    if h00 >= 60 { h00 } else { 0 }
}

pub fn get_fixed_end_gateways(seed: u64) -> [Pos; 20] {
    const FIXED: [(i32, i32); 20] = [
        (96, 0), (91, 29), (77, 56), (56, 77), (29, 91), (-1, 96), (-30, 91), (-57, 77), (-78, 56), (-92, 29),
        (-96, -1), (-92, -30), (-78, -57), (-57, -78), (-30, -92), (0, -96), (29, -92), (56, -78), (77, -57), (91, -30),
    ];
    let mut order: [u8; 20] = [19, 18, 17, 16, 15, 14, 13, 12, 11, 10, 9, 8, 7, 6, 5, 4, 3, 2, 1, 0];
    let mut rng = 0u64;
    set_seed(&mut rng, seed);
    for i in 0..20 {
        let j = (19 - next_int(&mut rng, 20 - i as i32)) as u8 as usize;
        order.swap(i, j);
    }
    let mut out = [Pos::default(); 20];
    for i in 0..20 { let f = FIXED[order[i] as usize]; out[i] = Pos { x: f.0, z: f.1 }; }
    out
}
