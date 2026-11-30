//! Aquifers: local water/lava levels underground (port of the game's NoiseBasedAquifer).
use crate::blocks::{AIR, LAVA};
use crate::density::{Graph, State};
use crate::rng::Positional;
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct Fluid {
    pub level: i32,
    pub block: u16,
}
impl Fluid {
    #[inline]
    pub fn at(&self, y: i32) -> u16 {
        if y < self.level { self.block } else { AIR }
    }
}

pub struct AquiferDfs {
    pub barrier: usize,
    pub floodedness: usize,
    pub spread: usize,
    pub lava: usize,
    pub exclusion: usize,
    pub surface: usize,
}

pub struct Global {
    pub sea: Fluid,
    pub lava: Fluid,
    pub lava_below: i32,
}
impl Global {
    #[inline]
    pub fn at(&self, _x: i32, y: i32, _z: i32) -> Fluid {
        if y < self.lava_below { self.lava } else { self.sea }
    }
}

const WAY_BELOW: i32 = -32512;
const OFFSETS: [(i32, i32); 13] = [(-2, -1), (-1, -1), (0, -1), (1, -1), (-3, 0), (-2, 0), (-1, 0), (0, 0), (1, 0), (-2, 1), (-1, 1), (0, 1), (1, 1)];

pub struct Aquifer {
    pub enabled: bool,
    rand: Positional,
    loc: HashMap<(i32, i32, i32), (i32, i32, i32)>,
    status: HashMap<(i32, i32, i32), Fluid>,
    surf: HashMap<(i32, i32), i32>,
    skip_above: i32,
}

impl Aquifer {
    pub fn new(enabled: bool, rand: Positional) -> Self {
        Aquifer { enabled, rand, loc: HashMap::new(), status: HashMap::new(), surf: HashMap::new(), skip_above: i32::MAX }
    }
    /// Start a region (chunk): resets caches and computes the level above which nothing is sampled.
    pub fn begin(&mut self, g: &Graph, st: &mut State, dfs: &AquiferDfs, x0: i32, z0: i32, x1: i32, z1: i32) {
        if self.loc.len() > 4096 {
            self.loc.clear();
            self.status.clear();
        }
        if self.surf.len() > 8192 {
            self.surf.clear();
        }
        if !self.enabled {
            return;
        }
        let gx0 = (x0 - 5).div_euclid(16) * 16;
        let gz0 = (z0 - 5).div_euclid(16) * 16;
        let gx1 = ((x1 - 5).div_euclid(16) + 1) * 16 + 9;
        let gz1 = ((z1 - 5).div_euclid(16) + 1) * 16 + 9;
        let mut mx = i32::MIN;
        let mut qx = gx0 >> 2;
        while qx <= gx1 >> 2 {
            let mut qz = gz0 >> 2;
            while qz <= gz1 >> 2 {
                mx = mx.max(self.surface_level(g, st, dfs, qx << 2, qz << 2));
                qz += 1;
            }
            qx += 1;
        }
        let adj = mx + 8;
        self.skip_above = ((adj + 12).div_euclid(12) + 1) * 12 + 11;
    }
    fn surface_level(&mut self, g: &Graph, st: &mut State, dfs: &AquiferDfs, x: i32, z: i32) -> i32 {
        let (qx, qz) = ((x >> 2) << 2, (z >> 2) << 2);
        if let Some(&v) = self.surf.get(&(qx, qz)) {
            return v;
        }
        let v = g.eval(st, dfs.surface, qx, 0, qz).floor() as i32;
        self.surf.insert((qx, qz), v);
        v
    }

    /// Fluid or air for a non-solid position (density <= 0); `None` means solid.
    pub fn substance(&mut self, g: &Graph, st: &mut State, dfs: &AquiferDfs, glob: &Global, x: i32, y: i32, z: i32, density: f64) -> Option<u16> {
        if density > 0.0 {
            return None;
        }
        let gf = glob.at(x, y, z);
        if !self.enabled {
            return Some(gf.at(y));
        }
        if y > self.skip_above {
            return Some(gf.at(y));
        }
        if gf.at(y) == LAVA {
            return Some(LAVA);
        }
        let (ax, ay, az) = ((x - 5).div_euclid(16), (y + 1).div_euclid(12), (z - 5).div_euclid(16));
        let (mut d1, mut d2, mut d3) = (i32::MAX, i32::MAX, i32::MAX);
        let (mut c1, mut c2, mut c3) = ((0, 0, 0), (0, 0, 0), (0, 0, 0));
        for ox in 0..=1 {
            for oy in -1..=1 {
                for oz in 0..=1 {
                    let key = (ax + ox, ay + oy, az + oz);
                    let p = match self.loc.get(&key) {
                        Some(&p) => p,
                        None => {
                            let mut r = self.rand.at(key.0, key.1, key.2);
                            let p = (key.0 * 16 + r.next_int_bound(10), key.1 * 12 + r.next_int_bound(9), key.2 * 16 + r.next_int_bound(10));
                            self.loc.insert(key, p);
                            p
                        }
                    };
                    let (dx, dy, dz) = (p.0 - x, p.1 - y, p.2 - z);
                    let d = dx * dx + dy * dy + dz * dz;
                    if d1 >= d {
                        c3 = c2; c2 = c1; c1 = key; d3 = d2; d2 = d1; d1 = d;
                    } else if d2 >= d {
                        c3 = c2; c2 = key; d3 = d2; d2 = d;
                    } else if d3 >= d {
                        c3 = key; d3 = d;
                    }
                }
            }
        }
        let s1 = self.status(g, st, dfs, glob, c1);
        let sim12 = similarity(d1, d2);
        let fluid = s1.at(y);
        if sim12 <= 0.0 {
            return Some(fluid);
        }
        if fluid != AIR && fluid != LAVA && glob.at(x, y - 1, z).at(y - 1) == LAVA {
            return Some(fluid);
        }
        let mut barrier = f64::NAN;
        let s2 = self.status(g, st, dfs, glob, c2);
        let b12 = sim12 * pressure(g, st, dfs, x, y, z, &mut barrier, s1, s2);
        if density + b12 > 0.0 {
            return None;
        }
        let s3 = self.status(g, st, dfs, glob, c3);
        let sim13 = similarity(d1, d3);
        if sim13 > 0.0 {
            let b = sim12 * sim13 * pressure(g, st, dfs, x, y, z, &mut barrier, s1, s3);
            if density + b > 0.0 {
                return None;
            }
        }
        let sim23 = similarity(d2, d3);
        if sim23 > 0.0 {
            let b = sim12 * sim23 * pressure(g, st, dfs, x, y, z, &mut barrier, s2, s3);
            if density + b > 0.0 {
                return None;
            }
        }
        Some(fluid)
    }

    fn status(&mut self, g: &Graph, st: &mut State, dfs: &AquiferDfs, glob: &Global, key: (i32, i32, i32)) -> Fluid {
        if let Some(&f) = self.status.get(&key) {
            return f;
        }
        let p = self.loc[&key];
        let f = self.compute_fluid(g, st, dfs, glob, p.0, p.1, p.2);
        self.status.insert(key, f);
        f
    }

    fn compute_fluid(&mut self, g: &Graph, st: &mut State, dfs: &AquiferDfs, glob: &Global, x: i32, y: i32, z: i32) -> Fluid {
        let gf = glob.at(x, y, z);
        let mut lowest = i32::MAX;
        let (j, k) = (y + 12, y - 12);
        let mut center_under = false;
        for &(ox, oz) in OFFSETS.iter() {
            let (sx, sz) = (x + (ox << 4), z + (oz << 4));
            let n = self.surface_level(g, st, dfs, sx, sz);
            let o = n + 8;
            let center = ox == 0 && oz == 0;
            if center && k > o {
                return gf;
            }
            let above = j > o;
            if above || center {
                let f2 = glob.at(sx, o, sz);
                if f2.at(o) != AIR {
                    if center {
                        center_under = true;
                    }
                    if above {
                        return f2;
                    }
                }
            }
            lowest = lowest.min(n);
        }
        let level = self.surface(g, st, dfs, x, y, z, gf, lowest, center_under);
        let mut block = gf.block;
        if level <= -10 && level != WAY_BELOW && gf.block != LAVA {
            let v = g.eval(st, dfs.lava, x.div_euclid(64), y.div_euclid(40), z.div_euclid(64));
            if v.abs() > 0.3 {
                block = LAVA;
            }
        }
        Fluid { level, block }
    }

    fn surface(&mut self, g: &Graph, st: &mut State, dfs: &AquiferDfs, x: i32, y: i32, z: i32, gf: Fluid, lowest: i32, center_under: bool) -> i32 {
        let (part, full);
        if g.eval(st, dfs.exclusion, x, y, z) > 0.0 {
            part = -1.0;
            full = -1.0;
        } else {
            let i = lowest + 8 - y;
            let f = if center_under { clamped_map(i as f64, 0.0, 64.0, 1.0, 0.0) } else { 0.0 };
            let gv = g.eval(st, dfs.floodedness, x, y, z).clamp(-1.0, 1.0);
            let h = map(f, 1.0, 0.0, -0.3, 0.8);
            let jj = map(f, 1.0, 0.0, -0.8, 0.4);
            part = gv - jj;
            full = gv - h;
        }
        if full > 0.0 {
            gf.level
        } else if part > 0.0 {
            let (i, j, k) = (x.div_euclid(16), y.div_euclid(40), z.div_euclid(16));
            let mid = j * 40 + 20;
            let d = g.eval(st, dfs.spread, i, j, k) * 10.0;
            let q = (d / 3.0).floor() as i32 * 3;
            lowest.min(mid + q)
        } else {
            WAY_BELOW
        }
    }
}

#[inline]
fn similarity(a: i32, b: i32) -> f64 {
    1.0 - (b - a).abs() as f64 / 25.0
}
fn map(v: f64, a: f64, b: f64, c: f64, d: f64) -> f64 {
    c + (v - a) / (b - a) * (d - c)
}
fn clamped_map(v: f64, a: f64, b: f64, c: f64, d: f64) -> f64 {
    let t = (v - a) / (b - a);
    if t < 0.0 { c } else if t > 1.0 { d } else { c + t * (d - c) }
}
fn pressure(g: &Graph, st: &mut State, dfs: &AquiferDfs, x: i32, y: i32, z: i32, barrier: &mut f64, a: Fluid, b: Fluid) -> f64 {
    let (s1, s2) = (a.at(y), b.at(y));
    let water = |s: u16| s != AIR && s != LAVA;
    if (s1 == LAVA && water(s2)) || (water(s1) && s2 == LAVA) {
        return 2.0;
    }
    let jd = (a.level - b.level).abs();
    if jd == 0 {
        return 0.0;
    }
    let d = 0.5 * (a.level + b.level) as f64;
    let e = y as f64 + 0.5 - d;
    let f = jd as f64 / 2.0;
    let o = f - e.abs();
    let q = if e > 0.0 {
        let p = o;
        if p > 0.0 { p / 1.5 } else { p / 2.5 }
    } else {
        let p = 3.0 + o;
        if p > 0.0 { p / 3.0 } else { p / 10.0 }
    };
    let r = if q < -2.0 || q > 2.0 {
        0.0
    } else {
        if barrier.is_nan() {
            *barrier = g.eval(st, dfs.barrier, x, y, z);
        }
        *barrier
    };
    2.0 * (r + q)
}
