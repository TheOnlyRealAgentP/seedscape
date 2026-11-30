//! Biome source: climate parameters from the noise router → biome (overworld tree from cubiomes,
//! Nether point list, End islands rule), plus the game's fuzzy per-block biome zoom.
use crate::biome_tables as T;
use crate::density::{Graph, State};
use sha2::{Digest, Sha256};

#[derive(Clone, Copy)]
pub struct Climate {
    pub temperature: usize,
    pub vegetation: usize,
    pub continents: usize,
    pub erosion: usize,
    pub depth: usize,
    pub ridges: usize,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Overworld,
    Nether,
    End,
}

pub fn name_of(id: i32) -> &'static str {
    T::NAMES.iter().find(|(i, _)| *i == id).map(|(_, n)| *n).unwrap_or("plains")
}
pub fn id_of(name: &str) -> i32 {
    let n = name.trim_start_matches("minecraft:");
    T::NAMES.iter().find(|(_, s)| *s == n).map(|(i, _)| *i).unwrap_or(-1)
}

fn np_dist(np: &[i64; 6], idx: usize) -> u64 {
    let node = T::NODES[idx];
    let mut ds: u64 = 0;
    for i in 0..6 {
        let p = ((node >> (8 * i)) & 0xFF) as usize;
        let a = np[i] - T::PARAM[p][1];
        let b = T::PARAM[p][0] - np[i];
        let d = if a > 0 { a } else if b > 0 { b } else { 0 } as u64;
        ds = ds.wrapping_add(d.wrapping_mul(d));
    }
    ds
}
fn resulting_node(np: &[i64; 6], idx: usize, alt: usize, mut ds: u64, mut depth: usize) -> usize {
    if T::STEPS[depth] == 0 {
        return idx;
    }
    let len = T::NODES.len();
    let mut step;
    loop {
        step = T::STEPS[depth] as usize;
        depth += 1;
        if idx + step < len {
            break;
        }
    }
    let node = T::NODES[idx];
    let mut inner = (node >> 48) as usize;
    let mut leaf = alt;
    for _ in 0..T::ORDER {
        let ds_inner = np_dist(np, inner);
        if ds_inner < ds {
            let leaf2 = resulting_node(np, inner, leaf, ds, depth);
            let ds_leaf2 = if inner == leaf2 { ds_inner } else { np_dist(np, leaf2) };
            if ds_leaf2 < ds {
                ds = ds_leaf2;
                leaf = leaf2;
            }
        }
        inner += step;
        if inner >= len {
            break;
        }
    }
    leaf
}
/// cubiomes `climateToBiome` for 1.21 (winter drop and later).
pub fn climate_to_biome(np: &[i64; 6]) -> i32 {
    let idx = resulting_node(np, 0, 0, u64::MAX, 0);
    ((T::NODES[idx] >> 48) & 0xFF) as i32
}

const NETHER: [(f32, f32, f32, i32); 5] = [
    (0.0, 0.0, 0.0, 8),      // nether_wastes
    (0.0, -0.5, 0.0, 170),   // soul_sand_valley
    (0.4, 0.0, 0.0, 171),    // crimson_forest
    (0.0, 0.5, 0.375, 172),  // warped_forest
    (-0.5, 0.0, 0.175, 173), // basalt_deltas
];

pub struct BiomeSource {
    pub kind: Kind,
    pub climate: Climate,
    pub zoom_seed: i64,
}
impl BiomeSource {
    pub fn new(kind: Kind, climate: Climate, seed: i64) -> Self {
        let h = Sha256::digest(seed.to_le_bytes());
        let zoom_seed = i64::from_le_bytes(h[0..8].try_into().unwrap());
        BiomeSource { kind, climate, zoom_seed }
    }
    /// Biome at quart coordinates (what structures and the 2D map use).
    pub fn noise_biome(&self, g: &Graph, st: &mut State, qx: i32, qy: i32, qz: i32) -> i32 {
        let (x, y, z) = (qx << 2, qy << 2, qz << 2);
        match self.kind {
            Kind::End => {
                let (sx, sz) = (x >> 4, z >> 4);
                if (sx as i64) * (sx as i64) + (sz as i64) * (sz as i64) <= 4096 {
                    return 9; // the_end
                }
                let d = g.eval(st, self.climate.erosion, (sx * 2 + 1) * 8, y, (sz * 2 + 1) * 8);
                if d > 0.25 { 42 } else if d >= -0.0625 { 41 } else if d < -0.21875 { 40 } else { 43 }
            }
            Kind::Nether => {
                let t = (g.eval(st, self.climate.temperature, x, y, z) as f32 * 10000.0) as i64;
                let h = (g.eval(st, self.climate.vegetation, x, y, z) as f32 * 10000.0) as i64;
                let mut best = (u64::MAX, 8);
                for &(pt, ph, off, id) in NETHER.iter() {
                    let dt = t - (pt * 10000.0) as i64;
                    let dh = h - (ph * 10000.0) as i64;
                    let o = (off * 10000.0) as i64;
                    let d = (dt * dt + dh * dh + o * o) as u64;
                    if d < best.0 {
                        best = (d, id);
                    }
                }
                best.1
            }
            Kind::Overworld => {
                let c = &self.climate;
                let q = |v: f64| (v as f32 * 10000.0) as i64;
                let np = [
                    q(g.eval(st, c.temperature, x, y, z)),
                    q(g.eval(st, c.vegetation, x, y, z)),
                    q(g.eval(st, c.continents, x, y, z)),
                    q(g.eval(st, c.erosion, x, y, z)),
                    q(g.eval(st, c.depth, x, y, z)),
                    q(g.eval(st, c.ridges, x, y, z)),
                ];
                climate_to_biome(&np)
            }
        }
    }
    /// Block-level biome with the game's fuzzy zoom (`BiomeManager.getBiome`).
    pub fn block_biome<F: FnMut(i32, i32, i32) -> i32>(&self, x: i32, y: i32, z: i32, mut quart: F) -> i32 {
        let (i, j, k) = (x - 2, y - 2, z - 2);
        let (l, m, n) = (i >> 2, j >> 2, k >> 2);
        let (d, e, f) = ((i & 3) as f64 / 4.0, (j & 3) as f64 / 4.0, (k & 3) as f64 / 4.0);
        let mut best = 0;
        let mut g = f64::INFINITY;
        for p in 0..8 {
            let (bx, by, bz) = (p & 4 == 0, p & 2 == 0, p & 1 == 0);
            let q = if bx { l } else { l + 1 };
            let r = if by { m } else { m + 1 };
            let s = if bz { n } else { n + 1 };
            let h = if bx { d } else { d - 1.0 };
            let t = if by { e } else { e - 1.0 };
            let u = if bz { f } else { f - 1.0 };
            let v = fiddled(self.zoom_seed, q, r, s, h, t, u);
            if g > v {
                best = p;
                g = v;
            }
        }
        quart(if best & 4 == 0 { l } else { l + 1 }, if best & 2 == 0 { m } else { m + 1 }, if best & 1 == 0 { n } else { n + 1 })
    }
}
#[inline]
fn lcg(l: i64, m: i64) -> i64 {
    l.wrapping_mul(l.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)).wrapping_add(m)
}
fn fiddle(s: i64) -> f64 {
    let d = (s >> 24).rem_euclid(1024) as f64 / 1024.0;
    (d - 0.5) * 0.9
}
fn fiddled(seed: i64, x: i32, y: i32, z: i32, xf: f64, yf: f64, zf: f64) -> f64 {
    let mut l = lcg(seed, x as i64);
    l = lcg(l, y as i64);
    l = lcg(l, z as i64);
    l = lcg(l, x as i64);
    l = lcg(l, y as i64);
    l = lcg(l, z as i64);
    let d = fiddle(l);
    l = lcg(l, seed);
    let e = fiddle(l);
    l = lcg(l, seed);
    let f = fiddle(l);
    (zf + f) * (zf + f) + (yf + e) * (yf + e) + (xf + d) * (xf + d)
}

/// Block biome via the fuzzy zoom, with a shared quart cache.
pub fn zoomed(bs: &BiomeSource, g: &Graph, st: &mut State, qc: &mut std::collections::HashMap<(i32, i32, i32), i32>, x: i32, y: i32, z: i32) -> i32 {
    bs.block_biome(x, y, z, |a, b, c| {
        if let Some(&v) = qc.get(&(a, b, c)) {
            return v;
        }
        let v = bs.noise_biome(g, st, a, b, c);
        qc.insert((a, b, c), v);
        v
    })
}
