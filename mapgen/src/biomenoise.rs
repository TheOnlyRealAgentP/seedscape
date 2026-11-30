//! Noise-based biome generation: 1.18+ climate, Nether, End, Beta 1.7, surface noise
//! (port of cubiomes biomenoise.c). Float/double mixing follows the C code exactly.
#![allow(clippy::too_many_arguments)]
use crate::btrees::*;
use crate::ids::*;
use crate::layers::{map_voronoi_plane, voronoi114, voronoi_access_3d};
use crate::noise::*;
use crate::rng::*;

#[derive(Clone, Copy, Default, Debug)]
pub struct Range { pub scale: i32, pub x: i32, pub z: i32, pub sx: i32, pub sz: i32, pub y: i32, pub sy: i32 }

#[derive(Clone, Default)]
pub struct NetherNoise { pub temperature: DoublePerlinNoise, pub humidity: DoublePerlinNoise }
#[derive(Clone, Default)]
pub struct EndNoise { pub perlin: PerlinNoise, pub mc: i32 }
#[derive(Clone, Default)]
pub struct SurfaceNoise {
    pub xz_scale: f64, pub y_scale: f64, pub xz_factor: f64, pub y_factor: f64,
    pub octmin: OctaveNoise, pub octmax: OctaveNoise, pub octmain: OctaveNoise, pub octsurf: OctaveNoise, pub octdepth: OctaveNoise,
}
#[derive(Clone, Default)]
pub struct SurfaceNoiseBeta { pub octmin: OctaveNoise, pub octmax: OctaveNoise, pub octmain: OctaveNoise, pub octcont_a: OctaveNoise, pub octcont_b: OctaveNoise }
#[derive(Clone, Copy, Default)]
struct SeaCol { cont_a: f64, cont_b: f64, min: [f64; 2], max: [f64; 2], main: [f64; 2] }

pub const NP_TEMPERATURE: i32 = 0;
pub const NP_HUMIDITY: i32 = 1;
pub const NP_CONTINENTALNESS: i32 = 2;
pub const NP_EROSION: i32 = 3;
pub const NP_SHIFT: i32 = 4;
pub const NP_DEPTH: i32 = 4;
pub const NP_WEIRDNESS: i32 = 5;
pub const NP_MAX: usize = 6;
pub const SAMPLE_NO_SHIFT: u32 = 1;
pub const SAMPLE_NO_DEPTH: u32 = 2;
pub const SAMPLE_NO_BIOME: u32 = 4;

#[derive(Clone)]
enum Spline { Fix(f32), Multi { typ: usize, loc: Vec<f32>, der: Vec<f32>, val: Vec<usize> } }

#[derive(Clone)]
pub struct BiomeNoise { pub climate: Vec<DoublePerlinNoise>, splines: Vec<Spline>, sp: usize, pub nptype: i32, pub mc: i32 }
#[derive(Clone, Default)]
pub struct BiomeNoiseBeta { pub climate: Vec<OctaveNoise>, pub nptype: i32, pub mc: i32 }

// ---------------- surface noise ----------------
pub fn init_surface_noise(dim: i32, seed: u64) -> SurfaceNoise {
    let mut s = 0u64;
    set_seed(&mut s, seed);
    let mut sn = SurfaceNoise::default();
    sn.octmin = octave_init(&mut s, -15, 16);
    sn.octmax = octave_init(&mut s, -15, 16);
    sn.octmain = octave_init(&mut s, -7, 8);
    if dim == DIM_END {
        sn.xz_scale = 2.0; sn.y_scale = 1.0; sn.xz_factor = 80.0; sn.y_factor = 160.0;
    } else {
        sn.octsurf = octave_init(&mut s, -3, 4);
        skip_next_n(&mut s, 262 * 10);
        sn.octdepth = octave_init(&mut s, -15, 16);
        sn.xz_scale = 0.9999999814507745; sn.y_scale = 0.9999999814507745; sn.xz_factor = 80.0; sn.y_factor = 160.0;
    }
    sn
}
pub fn init_surface_noise_beta(seed: u64) -> SurfaceNoiseBeta {
    let mut s = 0u64;
    set_seed(&mut s, seed);
    let octmin = octave_init_beta(&mut s, 16, 684.412, 0.5, 1.0, 2.0);
    let octmax = octave_init_beta(&mut s, 16, 684.412, 0.5, 1.0, 2.0);
    let octmain = octave_init_beta(&mut s, 8, 684.412 / 80.0, 0.5, 1.0, 2.0);
    skip_next_n(&mut s, 262 * 8);
    let octcont_a = octave_init_beta(&mut s, 10, 1.121, 0.5, 1.0, 2.0);
    let octcont_b = octave_init_beta(&mut s, 16, 200.0, 0.5, 1.0, 2.0);
    SurfaceNoiseBeta { octmin, octmax, octmain, octcont_a, octcont_b }
}
pub fn sample_surface_noise_between(sn: &SurfaceNoise, x: i32, y: i32, z: i32, nmin: f64, nmax: f64) -> f64 {
    let xz = 684.412 * sn.xz_scale;
    let ys = 684.412 * sn.y_scale;
    let (mut vmin, mut vmax) = (0.0, 0.0);
    let mut persist = 1.0 / 32768.0;
    let mut amp = 64.0;
    let mut i = 15i32;
    while i >= 0 {
        let dx = x as f64 * xz * persist;
        let dz = z as f64 * xz * persist;
        let sy = ys * persist;
        let dy = y as f64 * sy;
        vmin += sample_perlin(&sn.octmin.octaves[i as usize], dx, dy, dz, sy, dy) * amp;
        vmax += sample_perlin(&sn.octmax.octaves[i as usize], dx, dy, dz, sy, dy) * amp;
        if vmin - amp > nmax && vmax - amp > nmax { return nmax; }
        if vmin + amp < nmin && vmax + amp < nmin { return nmin; }
        amp *= 0.5;
        persist *= 2.0;
        i -= 1;
    }
    let xz_step = xz / sn.xz_factor;
    let y_step = ys / sn.y_factor;
    let mut vmain = 0.5;
    persist = 1.0 / 128.0;
    amp = 0.05 * 128.0;
    let mut i = 7i32;
    while i >= 0 {
        let dx = x as f64 * xz_step * persist;
        let dz = z as f64 * xz_step * persist;
        let sy = y_step * persist;
        let dy = y as f64 * sy;
        vmain += sample_perlin(&sn.octmain.octaves[i as usize], dx, dy, dz, sy, dy) * amp;
        if vmain - amp > 1.0 { return vmax; }
        if vmain + amp < 0.0 { return vmin; }
        amp *= 0.5;
        persist *= 2.0;
        i -= 1;
    }
    clamped_lerp(vmain, vmin, vmax)
}
pub fn sample_surface_noise(sn: &SurfaceNoise, x: i32, y: i32, z: i32) -> f64 {
    let xz = 684.412 * sn.xz_scale;
    let ys = 684.412 * sn.y_scale;
    let xz_step = xz / sn.xz_factor;
    let y_step = ys / sn.y_factor;
    let (mut mn, mut mx, mut mm) = (0.0, 0.0, 0.0);
    let mut persist = 1.0;
    let mut contrib = 1.0;
    for i in 0..16 {
        let dx = x as f64 * xz * persist;
        let dy = y as f64 * ys * persist;
        let dz = z as f64 * xz * persist;
        let sy = ys * persist;
        let ty = y as f64 * sy;
        mn += sample_perlin(&sn.octmin.octaves[i], dx, dy, dz, sy, ty) * contrib;
        mx += sample_perlin(&sn.octmax.octaves[i], dx, dy, dz, sy, ty) * contrib;
        if i < 8 {
            let dx = x as f64 * xz_step * persist;
            let dy = y as f64 * y_step * persist;
            let dz = z as f64 * xz_step * persist;
            let sy = y_step * persist;
            let ty = y as f64 * sy;
            mm += sample_perlin(&sn.octmain.octaves[i], dx, dy, dz, sy, ty) * contrib;
        }
        persist *= 0.5;
        contrib *= 2.0;
    }
    clamped_lerp(0.5 + 0.05 * mm, mn / 512.0, mx / 512.0)
}

// ---------------- Nether ----------------
pub fn set_nether_seed(seed: u64) -> NetherNoise {
    let mut s = 0u64;
    set_seed(&mut s, seed);
    let temperature = double_perlin_init(&mut s, -7, 2);
    set_seed(&mut s, seed.wrapping_add(1));
    let humidity = double_perlin_init(&mut s, -7, 2);
    NetherNoise { temperature, humidity }
}
pub fn get_nether_biome(nn: &NetherNoise, x: i32, _y: i32, z: i32, ndel: Option<&mut f32>) -> i32 {
    const NP: [[f32; 4]; 5] = [
        [0.0, 0.0, 0.0, nether_wastes as f32], [0.0, -0.5, 0.0, soul_sand_valley as f32], [0.4, 0.0, 0.0, crimson_forest as f32],
        [0.0, 0.5, 0.375 * 0.375, warped_forest as f32], [-0.5, 0.0, 0.175 * 0.175, basalt_deltas as f32],
    ];
    let temp = sample_double_perlin(&nn.temperature, x as f64, 0.0, z as f64) as f32;
    let hum = sample_double_perlin(&nn.humidity, x as f64, 0.0, z as f64) as f32;
    let (mut id, mut dmin, mut dmin2) = (0usize, f32::MAX, f32::MAX);
    for (i, p) in NP.iter().enumerate() {
        let dx = p[0] - temp;
        let dy = p[1] - hum;
        let dsq = dx * dx + dy * dy + p[2];
        if dsq < dmin { dmin2 = dmin; dmin = dsq; id = i; } else if dsq < dmin2 { dmin2 = dsq; }
    }
    if let Some(d) = ndel { *d = dmin2.sqrt() - dmin.sqrt(); }
    NP[id][3] as i32
}
fn fill_rad_3d(out: &mut [i32], x: i32, y: i32, z: i32, sx: i32, sy: i32, sz: i32, id: i32, rad: f32) {
    let r = rad as i32;
    if r <= 0 { return; }
    let rsq = (rad * rad).floor() as i32;
    for k in -r..=r {
        let ak = y + k;
        if ak < 0 || ak >= sy { continue; }
        let ksq = k * k;
        let yo = ak as i64 * sx as i64 * sz as i64;
        for j in -r..=r {
            let aj = z + j;
            if aj < 0 || aj >= sz { continue; }
            let jksq = j * j + ksq;
            for i in -r..=r {
                let ai = x + i;
                if ai < 0 || ai >= sx { continue; }
                if i * i + jksq > rsq { continue; }
                out[(yo + aj as i64 * sx as i64 + ai as i64) as usize] = id;
            }
        }
    }
}
pub fn map_nether_3d(nn: &NetherNoise, out: &mut [i32], mut r: Range, confidence: f32) -> i32 {
    if r.sy <= 0 { r.sy = 1; }
    if r.scale <= 3 { return 1; }
    let scale = r.scale / 4;
    let n = (r.sx as i64 * r.sy as i64 * r.sz as i64) as usize;
    for v in &mut out[..n] { *v = 0; }
    let invgrad = (1.0 / (confidence as f64 * 0.05 * 2.0)) as f32 / scale as f32;
    for k in 0..r.sy {
        let yo = (k as i64 * r.sx as i64 * r.sz as i64) as usize;
        for j in 0..r.sz {
            for i in 0..r.sx {
                if out[yo + (j * r.sx + i) as usize] != 0 { continue; }
                let mut nd = 0f32;
                let xi = (r.x + i) * scale;
                let yk = r.y + k;
                let zj = (r.z + j) * scale;
                let v = get_nether_biome(nn, xi, yk, zj, Some(&mut nd));
                out[yo + (j * r.sx + i) as usize] = v;
                fill_rad_3d(out, i, j, k, r.sx, r.sy, r.sz, v, nd * invgrad);
            }
        }
    }
    0
}
pub fn get_voronoi_src_range(r: Range) -> Range {
    let x = r.x - 2;
    let z = r.z - 2;
    let mut s = Range { scale: 4, x: x >> 2, z: z >> 2, ..Default::default() };
    s.sx = ((x + r.sx) >> 2) - s.x + 2;
    s.sz = ((z + r.sz) >> 2) - s.z + 2;
    if r.sy < 1 { s.y = 0; s.sy = 0; } else {
        let ty = r.y - 2;
        s.y = ty >> 2;
        s.sy = ((ty + r.sy) >> 2) - s.y + 2;
    }
    s
}
pub fn gen_nether_scaled(nn: &NetherNoise, out: &mut [i32], mut r: Range, mc: i32, sha: u64) -> i32 {
    if r.scale <= 0 { r.scale = 4; }
    if r.sy == 0 { r.sy = 1; }
    let siz = r.sx as u64 * r.sy as u64 * r.sz as u64;
    if mc <= MC_1_15 {
        for v in &mut out[..siz as usize] { *v = nether_wastes; }
        return 0;
    }
    if r.scale == 1 {
        let s = get_voronoi_src_range(r);
        let (o, src) = out.split_at_mut(siz as usize);
        let use_src = siz > 1;
        if use_src {
            let err = map_nether_3d(nn, src, s, 1.0);
            if err != 0 { return err; }
        }
        let mut p = 0usize;
        for k in 0..r.sy {
            for j in 0..r.sz {
                for i in 0..r.sx {
                    let (mut x4, mut y4, mut z4) = voronoi_access_3d(sha, r.x + i, r.y + k, r.z + j);
                    if use_src {
                        x4 -= s.x; y4 -= s.y; z4 -= s.z;
                        o[p] = src[(y4 as i64 * s.sx as i64 * s.sz as i64 + z4 as i64 * s.sx as i64 + x4 as i64) as usize];
                    } else {
                        o[p] = get_nether_biome(nn, x4, y4, z4, None);
                    }
                    p += 1;
                }
            }
        }
        0
    } else {
        map_nether_3d(nn, out, r, 1.0)
    }
}

// ---------------- End ----------------
pub fn set_end_seed(mc: i32, seed: u64) -> EndNoise {
    let mut s = 0u64;
    set_seed(&mut s, seed);
    skip_next_n(&mut s, 17292);
    EndNoise { perlin: perlin_init(&mut s), mc }
}
const DS: [u16; 26] = [625, 529, 441, 361, 289, 225, 169, 121, 81, 49, 25, 9, 1, 1, 9, 25, 49, 81, 121, 169, 225, 289, 361, 441, 529, 625];
fn get_end_biome(hx: i32, hz: i32, hmap: &[u16], base: usize, hw: usize) -> i32 {
    let dsi = (hx < 0) as usize;
    let dsj = (hz < 0) as usize;
    let mut h: u32 = if hx.abs() <= 15 && hz.abs() <= 15 { (64 * (hx * hx + hz * hz)) as u32 } else { 14401 };
    let mut pe = base;
    for j in 0..25 {
        let dj = DS[dsj + j] as u32;
        for i in 0..25 {
            let e = hmap[pe + i];
            if e != 0 {
                let u = (DS[dsi + i] as u32 + dj).wrapping_mul(e as u32);
                if u < h { h = u; }
            }
        }
        pe += hw;
    }
    if h < 3600 { end_highlands } else if h <= 10000 { end_midlands } else if h <= 14400 { end_barrens } else { small_end_islands }
}
fn end_island_v(en: &EndNoise, rx: i64, rz: i64) -> u16 {
    let rsq = (rx.wrapping_mul(rx) as u64).wrapping_add(rz.wrapping_mul(rz) as u64);
    if rsq > 4096 && sample_simplex_2d(&en.perlin, rx as f64, rz as f64) < -0.9f32 as f64 {
        let v = (((rx as f32).abs() * 3439.0f32 + (rz as f32).abs() * 147.0f32) as u32 % 13 + 9) as u16;
        return v;
    }
    0
}
pub fn map_end_biome(en: &EndNoise, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
    let hw = (w + 26) as i64;
    let hh = (h + 26) as i64;
    let mut hmap = vec![0u16; (hw * hh) as usize];
    for j in 0..hh {
        for i in 0..hw {
            let rx = x as i64 + i - 12;
            let rz = z as i64 + j - 12;
            let mut v = end_island_v(en, rx, rz);
            v = v.wrapping_mul(v);
            hmap[(j * hw + i) as usize] = v;
        }
    }
    for j in 0..h as i64 {
        for i in 0..w as i64 {
            let mut hx = i + x as i64;
            let mut hz = j + z as i64;
            let mut rsq = (hx * hx + hz * hz) as u64;
            let k = (j * w as i64 + i) as usize;
            if rsq <= 4096 { out[k] = the_end; continue; }
            hx = 2 * hx + 1;
            hz = 2 * hz + 1;
            if en.mc > MC_1_13 {
                rsq = (hx.wrapping_mul(hx) as u64).wrapping_add(hz.wrapping_mul(hz) as u64);
                if (rsq as u32 as i32) < 0 { out[k] = end_barrens; continue; }
            }
            let base = ((hz / 2 - z as i64) * hw + (hx / 2 - x as i64)) as usize;
            out[k] = get_end_biome(hx as i32, hz as i32, &hmap, base, hw as usize);
        }
    }
    0
}
pub fn map_end(en: &EndNoise, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
    let cx = x >> 2;
    let cz = z >> 2;
    let cw = (((x + w) >> 2) + 1 - cx) as i64;
    let ch = (((z + h) >> 2) + 1 - cz) as i64;
    let mut buf = vec![0i32; (cw * ch) as usize];
    map_end_biome(en, &mut buf, cx, cz, cw as i32, ch as i32);
    for j in 0..h {
        let cj = ((z + j) >> 2) - cz;
        for i in 0..w {
            let ci = ((x + i) >> 2) - cx;
            out[(j * w + i) as usize] = buf[(cj as i64 * cw + ci as i64) as usize];
        }
    }
    0
}
pub fn get_end_height_noise(en: &EndNoise, x: i32, z: i32, range: i32) -> f32 {
    let hx = x / 2;
    let hz = z / 2;
    let oddx = x % 2;
    let oddz = z % 2;
    let mut h: i64 = 64 * (x as i64 * x as i64 + z as i64 * z as i64);
    let range = if range == 0 { 12 } else { range };
    for j in -range..=range {
        for i in -range..=range {
            let rx = (hx + i) as i64;
            let rz = (hz + j) as i64;
            let v = end_island_v(en, rx, rz);
            if v != 0 {
                let rx = (oddx - i * 2) as i64;
                let rz = (oddz - j * 2) as i64;
                let rsq = (rx * rx + rz * rz) as u64;
                let noise = rsq.wrapping_mul(v as u64 * v as u64) as i64;
                if noise < h { h = noise; }
            }
        }
    }
    let ret = 100.0f32 - (h as f32).sqrt();
    ret.clamp(-100.0, 80.0)
}
const UPPER_DROP: [f64; 33] = [1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 63. / 64.,
    62. / 64., 61. / 64., 60. / 64., 59. / 64., 58. / 64., 57. / 64., 56. / 64., 55. / 64., 54. / 64., 53. / 64., 52. / 64., 51. / 64., 50. / 64., 49. / 64., 48. / 64., 47. / 64., 46. / 64.];
const LOWER_DROP: [f64; 33] = [0.0, 0.0, 1. / 7., 2. / 7., 3. / 7., 4. / 7., 5. / 7., 6. / 7., 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0,
    1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0, 1.0];
pub fn sample_noise_column_end(col: &mut [f64], sn: &SurfaceNoise, en: &EndNoise, x: i32, z: i32, ymin: i32, ymax: i32) {
    if en.mc > MC_1_13 {
        let rsq = (x as i64 as u64).wrapping_mul(x as i64 as u64).wrapping_add((z as i64 as u64).wrapping_mul(z as i64 as u64));
        if (rsq as u32 as i32) < 0 {
            for y in ymin..=ymax { col[(y - ymin) as usize] = f64::NAN; }
            return;
        }
    }
    let depth = (get_end_height_noise(en, x, z, 0) - 8.0f32) as f64;
    for y in ymin..=ymax {
        if LOWER_DROP[y as usize] == 0.0 { col[(y - ymin) as usize] = -30.0; continue; }
        let noise = sample_surface_noise_between(sn, x, y, z, -128.0, 128.0);
        let mut c = noise + depth;
        c = lerp(UPPER_DROP[y as usize], -3000.0, c);
        c = lerp(LOWER_DROP[y as usize], -30.0, c);
        col[(y - ymin) as usize] = c;
    }
}
pub fn get_surface_height(c00: &[f64], c01: &[f64], c10: &[f64], c11: &[f64], ymin: i32, ymax: i32, bpc: i32, dx: f64, dz: f64) -> i32 {
    let mut cy = ymax - 1;
    while cy >= ymin {
        let idx = (cy - ymin) as usize;
        let (v000, v001, v100, v101) = (c00[idx], c01[idx], c10[idx], c11[idx]);
        let (v010, v011, v110, v111) = (c00[idx + 1], c01[idx + 1], c10[idx + 1], c11[idx + 1]);
        let mut y = bpc - 1;
        while y >= 0 {
            let dy = y as f64 / bpc as f64;
            let noise = lerp3(dy, dx, dz, v000, v010, v100, v110, v001, v011, v101, v111);
            if noise > 0.0 { return cy * bpc + y; }
            y -= 1;
        }
        cy -= 1;
    }
    0
}
pub fn map_end_surface_height(y: &mut [f32], en: &EndNoise, sn: &SurfaceNoise, x: i32, z: i32, w: i32, h: i32, scale: i32, ymin: i32) -> i32 {
    if scale != 1 && scale != 2 && scale != 4 && scale != 8 { return 1; }
    let y0 = (ymin >> 2).clamp(2, 17);
    let y1 = 18;
    let yn = (y1 - y0 + 1) as usize;
    let cellmid = if scale > 1 { scale as f64 / 16.0 } else { 0.0 };
    let cellsiz = 8 / scale;
    let cx = floordiv(x, cellsiz);
    let cz = floordiv(z, cellsiz);
    let cw = (floordiv(x + w - 1, cellsiz) - cx + 2) as usize;
    let mut bufs = [vec![0f64; yn * cw], vec![0f64; yn * cw]];
    let (mut a, mut b) = (0usize, 1usize);
    for i in 0..cw { sample_noise_column_end(&mut bufs[b][i * yn..(i + 1) * yn], sn, en, cx + i as i32, cz, y0, y1); }
    for j in 0..h {
        let cj = floordiv(z + j, cellsiz);
        let dj = z + j - cj * cellsiz;
        if j == 0 || dj == 0 {
            std::mem::swap(&mut a, &mut b);
            for i in 0..cw { sample_noise_column_end(&mut bufs[b][i * yn..(i + 1) * yn], sn, en, cx + i as i32, cj + 1, y0, y1); }
        }
        for i in 0..w {
            let ci = floordiv(x + i, cellsiz);
            let di = x + i - ci * cellsiz;
            let dx = di as f64 / cellsiz as f64 + cellmid;
            let dz = dj as f64 / cellsiz as f64 + cellmid;
            let o0 = (ci - cx) as usize * yn;
            let n0 = &bufs[a][o0..];
            let n1 = &bufs[b][o0..];
            y[(j * w + i) as usize] = get_surface_height(n0, n1, &n0[yn..], &n1[yn..], y0, y1, 4, dx, dz) as f32;
        }
    }
    0
}
pub fn gen_end_scaled(en: &EndNoise, out: &mut [i32], mut r: Range, mc: i32, sha: u64) -> i32 {
    if mc < MC_1_0 { return 1; }
    if r.sy == 0 { r.sy = 1; }
    if mc <= MC_1_8 {
        let siz = (r.sx as u64 * r.sy as u64 * r.sz as u64) as usize;
        for v in &mut out[..siz] { *v = the_end; }
        return 0;
    }
    if r.scale == 1 {
        let s = get_voronoi_src_range(r);
        let err = map_end(en, out, s.x, s.z, s.sx, s.sz);
        if err != 0 { return err; }
        if mc <= MC_1_14 {
            voronoi114(get_layer_salt(10), 0, out, r.x, r.z, r.sx, r.sz);
        } else {
            let so = (r.sx as i64 * r.sy as i64 * r.sz as i64) as usize;
            let n = (s.sx * s.sz) as usize;
            out.copy_within(0..n, so);
            let (o, src) = out.split_at_mut(so);
            for iy in 0..r.sy {
                let off = (r.sx * r.sz * iy) as usize;
                map_voronoi_plane(sha, &mut o[off..], src, r.x, r.z, r.sx, r.sz, r.y + iy, s.x, s.z, s.sx, s.sz);
            }
            return 0;
        }
    } else if r.scale == 4 {
        let err = map_end(en, out, r.x, r.z, r.sx, r.sz);
        if err != 0 { return err; }
    } else if r.scale == 16 {
        let err = map_end_biome(en, out, r.x, r.z, r.sx, r.sz);
        if err != 0 { return err; }
    } else {
        let d = r.scale as f32 / 8.0;
        for j in 0..r.sz {
            for i in 0..r.sx {
                let hx = ((i + r.x) as f32 * d) as i64;
                let hz = ((j + r.z) as f32 * d) as i64;
                let rsq = (hx * hx + hz * hz) as u64;
                let k = (j * r.sx + i) as usize;
                if rsq <= 16384 { out[k] = the_end; continue; }
                if mc > MC_1_13 && (rsq as u32 as i32) < 0 { out[k] = end_barrens; continue; }
                let h = get_end_height_noise(en, hx as i32, hz as i32, 4);
                out[k] = if h > 40.0 { end_highlands } else if h >= 0.0 { end_midlands } else if h >= -20.0 { end_barrens } else { small_end_islands };
            }
        }
    }
    let siz = (r.sx as i64 * r.sz as i64) as usize;
    for iy in 1..r.sy as usize {
        out.copy_within(0..siz, iy * siz);
    }
    0
}

// ---------------- 1.18+ climate ----------------
fn init_climate_seed(xlo: u64, xhi: u64, large: bool, nptype: i32, nmax: i32) -> DoublePerlinNoise {
    let (lo, hi, amp, omin, len): (u64, u64, &[f64], i32, i32) = match nptype {
        NP_SHIFT => (0x080518cf6af25384, 0x3f3dfb40a54febd5, &[1.0, 1.0, 1.0, 0.0], -3, 4),
        NP_TEMPERATURE => (if large { 0x944b0073edf549db } else { 0x5c7e6b29735f0d7f }, if large { 0x4ff44347e9d22b96 } else { 0xf7d86f1bbc734988 }, &[1.5, 0.0, 1.0, 0.0, 0.0, 0.0], if large { -12 } else { -10 }, 6),
        NP_HUMIDITY => (if large { 0x71b8ab943dbd5301 } else { 0x81bb4d22e8dc168e }, if large { 0xbb63ddcf39ff7a2b } else { 0xf1c8b4bea16303cd }, &[1.0, 1.0, 0.0, 0.0, 0.0, 0.0], if large { -10 } else { -8 }, 6),
        NP_CONTINENTALNESS => (if large { 0x9a3f51a113fce8dc } else { 0x83886c9d0ae3a662 }, if large { 0xee2dbd157e5dcdad } else { 0xafa638a61b42e8ad }, &[1.0, 1.0, 2.0, 2.0, 2.0, 1.0, 1.0, 1.0, 1.0], if large { -11 } else { -9 }, 9),
        NP_EROSION => (if large { 0x8c984b1f8702a951 } else { 0xd02491e6058f6fd8 }, if large { 0xead7b1f92bae535f } else { 0x4792512c94c17a80 }, &[1.0, 1.0, 0.0, 1.0, 1.0], if large { -11 } else { -9 }, 5),
        _ => (0xefc8ef4d36102b34, 0x1beeeb324a0f24ea, &[1.0, 2.0, 1.0, 0.0, 0.0, 0.0], -7, 6),
    };
    let mut pxr = Xoroshiro { lo: xlo ^ lo, hi: xhi ^ hi };
    x_double_perlin_init(&mut pxr, amp, omin, len, nmax)
}

const SP_CONTINENTALNESS: usize = 0;
const SP_EROSION: usize = 1;
const SP_RIDGES: usize = 2;

struct SplineBuilder { s: Vec<Spline> }
impl SplineBuilder {
    fn fix(&mut self, v: f32) -> usize { self.s.push(Spline::Fix(v)); self.s.len() - 1 }
    fn new_multi(&mut self, typ: usize) -> usize { self.s.push(Spline::Multi { typ, loc: vec![], der: vec![], val: vec![] }); self.s.len() - 1 }
    fn add(&mut self, sp: usize, loc: f32, val: usize, der: f32) {
        if let Spline::Multi { loc: l, der: d, val: v, .. } = &mut self.s[sp] { l.push(loc); v.push(val); d.push(der); }
    }
}
fn get_offset_value(weird: f32, cont: f32) -> f32 {
    let f0 = 1.0f32 - (1.0f32 - cont) * 0.5f32;
    let f1 = 0.5f32 * (1.0f32 - cont);
    let f2 = (weird + 1.17f32) * 0.46082947f32;
    let off = f2 * f0 - f1;
    if weird < -0.7f32 { if off > -0.2222f32 { off } else { -0.2222f32 } } else if off > 0.0 { off } else { 0.0 }
}
fn create_spline_38219(b: &mut SplineBuilder, f: f32, bl: bool) -> usize {
    let sp = b.new_multi(SP_RIDGES);
    let i = get_offset_value(-1.0, f);
    let k = get_offset_value(1.0, f);
    let mut l = 1.0f32 - (1.0f32 - f) * 0.5f32;
    let mut u = 0.5f32 * (1.0f32 - f);
    l = u / (0.46082947f32 * l) - 1.17f32;
    if -0.65f32 < l && l < 1.0f32 {
        u = get_offset_value(-0.65, f);
        let p = get_offset_value(-0.75, f);
        let q = (p - i) * 4.0f32;
        let r = get_offset_value(l, f);
        let s = (k - r) / (1.0f32 - l);
        let a = b.fix(i); b.add(sp, -1.0, a, q);
        let a = b.fix(p); b.add(sp, -0.75, a, 0.0);
        let a = b.fix(u); b.add(sp, -0.65, a, 0.0);
        let a = b.fix(r); b.add(sp, l - 0.01f32, a, 0.0);
        let a = b.fix(r); b.add(sp, l, a, s);
        let a = b.fix(k); b.add(sp, 1.0, a, s);
    } else {
        u = (k - i) * 0.5f32;
        if bl {
            let a = b.fix(if i as f64 > 0.2 { i } else { 0.2f64 as f32 }); b.add(sp, -1.0, a, 0.0);
            let a = b.fix(lerp(0.5f32 as f64, i as f64, k as f64) as f32); b.add(sp, 0.0, a, u);
        } else {
            let a = b.fix(i); b.add(sp, -1.0, a, u);
        }
        let a = b.fix(k); b.add(sp, 1.0, a, u);
    }
    sp
}
fn create_flat_offset_spline(b: &mut SplineBuilder, f: f32, g: f32, h: f32, i: f32, j: f32, k: f32) -> usize {
    let sp = b.new_multi(SP_RIDGES);
    let mut l = 0.5f32 * (g - f);
    if l < k { l = k; }
    let m = 5.0f32 * (h - g);
    let a = b.fix(f); b.add(sp, -1.0, a, l);
    let a = b.fix(g); b.add(sp, -0.4, a, if l < m { l } else { m });
    let a = b.fix(h); b.add(sp, 0.0, a, m);
    let a = b.fix(i); b.add(sp, 0.4, a, 2.0f32 * (i - h));
    let a = b.fix(j); b.add(sp, 1.0, a, 0.7f32 * (j - i));
    sp
}
fn create_land_spline(b: &mut SplineBuilder, f: f32, g: f32, h: f32, i: f32, j: f32, k: f32, bl: bool) -> usize {
    let sp1 = create_spline_38219(b, lerp(i as f64, 0.6f32 as f64, 1.5f32 as f64) as f32, bl);
    let sp2 = create_spline_38219(b, lerp(i as f64, 0.6f32 as f64, 1.0f32 as f64) as f32, bl);
    let sp3 = create_spline_38219(b, i, bl);
    let ih = 0.5f32 * i;
    let sp4 = create_flat_offset_spline(b, f - 0.15f32, ih, ih, ih, i * 0.6f32, 0.5);
    let sp5 = create_flat_offset_spline(b, f, j * i, g * i, ih, i * 0.6f32, 0.5);
    let sp6 = create_flat_offset_spline(b, f, j, j, g, h, 0.5);
    let sp7 = create_flat_offset_spline(b, f, j, j, g, h, 0.5);
    let sp8 = b.new_multi(SP_RIDGES);
    let a = b.fix(f); b.add(sp8, -1.0, a, 0.0);
    b.add(sp8, -0.4, sp6, 0.0);
    let a = b.fix(h + 0.07f32); b.add(sp8, 0.0, a, 0.0);
    let sp9 = create_flat_offset_spline(b, -0.02, k, k, g, h, 0.0);
    let sp = b.new_multi(SP_EROSION);
    b.add(sp, -0.85, sp1, 0.0);
    b.add(sp, -0.7, sp2, 0.0);
    b.add(sp, -0.4, sp3, 0.0);
    b.add(sp, -0.35, sp4, 0.0);
    b.add(sp, -0.1, sp5, 0.0);
    b.add(sp, 0.2, sp6, 0.0);
    if bl {
        b.add(sp, 0.4, sp7, 0.0);
        b.add(sp, 0.45, sp8, 0.0);
        b.add(sp, 0.55, sp8, 0.0);
        b.add(sp, 0.58, sp7, 0.0);
    }
    b.add(sp, 0.7, sp9, 0.0);
    sp
}
fn get_spline(s: &[Spline], sp: usize, vals: &[f32; 4]) -> f32 {
    match &s[sp] {
        Spline::Fix(v) => *v,
        Spline::Multi { typ, loc, der, val } => {
            let f = vals[*typ];
            let len = loc.len();
            let mut i = 0;
            while i < len { if loc[i] >= f { break; } i += 1; }
            if i == 0 || i == len {
                if i != 0 { i -= 1; }
                let v = get_spline(s, val[i], vals);
                return v + der[i] * (f - loc[i]);
            }
            let g = loc[i - 1];
            let h = loc[i];
            let k = (f - g) / (h - g);
            let l = der[i - 1];
            let m = der[i];
            let n = get_spline(s, val[i - 1], vals);
            let o = get_spline(s, val[i], vals);
            let p = l * (h - g) - (o - n);
            let q = -m * (h - g) + (o - n);
            (lerp(k as f64, n as f64, o as f64) + (k * (1.0f32 - k)) as f64 * lerp(k as f64, p as f64, q as f64)) as f32
        }
    }
}

impl BiomeNoise {
    pub fn new(mc: i32) -> BiomeNoise {
        let mut b = SplineBuilder { s: vec![] };
        let sp = b.new_multi(SP_CONTINENTALNESS);
        let sp1 = create_land_spline(&mut b, -0.15, 0.00, 0.0, 0.1, 0.00, -0.03, false);
        let sp2 = create_land_spline(&mut b, -0.10, 0.03, 0.1, 0.1, 0.01, -0.03, false);
        let sp3 = create_land_spline(&mut b, -0.10, 0.03, 0.1, 0.7, 0.01, -0.03, true);
        let sp4 = create_land_spline(&mut b, -0.05, 0.03, 0.1, 1.0, 0.01, 0.01, true);
        let a = b.fix(0.044); b.add(sp, -1.10, a, 0.0);
        let a = b.fix(-0.2222); b.add(sp, -1.02, a, 0.0);
        let a = b.fix(-0.2222); b.add(sp, -0.51, a, 0.0);
        let a = b.fix(-0.12); b.add(sp, -0.44, a, 0.0);
        let a = b.fix(-0.12); b.add(sp, -0.18, a, 0.0);
        b.add(sp, -0.16, sp1, 0.0);
        b.add(sp, -0.15, sp1, 0.0);
        b.add(sp, -0.10, sp2, 0.0);
        b.add(sp, 0.25, sp3, 0.0);
        b.add(sp, 1.00, sp4, 0.0);
        BiomeNoise { climate: vec![DoublePerlinNoise::default(); NP_MAX], splines: b.s, sp, nptype: -1, mc }
    }
    pub fn set_seed(&mut self, seed: u64, large: bool) {
        let mut pxr = Xoroshiro::default();
        x_set_seed(&mut pxr, seed);
        let xlo = x_next_long(&mut pxr);
        let xhi = x_next_long(&mut pxr);
        for i in 0..NP_MAX {
            self.climate[i] = init_climate_seed(xlo, xhi, large, i as i32, -1);
        }
        self.nptype = -1;
    }
    pub fn set_climate_para_seed(&mut self, seed: u64, large: bool, nptype: i32, nmax: i32) {
        let mut pxr = Xoroshiro::default();
        x_set_seed(&mut pxr, seed);
        let xlo = x_next_long(&mut pxr);
        let xhi = x_next_long(&mut pxr);
        if nptype == NP_DEPTH {
            for t in [NP_CONTINENTALNESS, NP_EROSION, NP_WEIRDNESS] {
                self.climate[t as usize] = init_climate_seed(xlo, xhi, large, t, nmax);
            }
        } else {
            self.climate[nptype as usize] = init_climate_seed(xlo, xhi, large, nptype, nmax);
        }
        self.nptype = nptype;
    }
    fn depth_offset(&self, c: f32, e: f32, w: f32) -> f64 {
        let np = [c, e, -3.0f32 * (((w.abs()) - 0.6666667f32).abs() - 0.33333334f32), w];
        (get_spline(&self.splines, self.sp, &np) + 0.015f32) as f64
    }
    pub fn sample_climate_para(&self, np: Option<&mut [i64; 6]>, x: f64, z: f64) -> f64 {
        if self.nptype == NP_DEPTH {
            let c = sample_double_perlin(&self.climate[NP_CONTINENTALNESS as usize], x, 0.0, z) as f32;
            let e = sample_double_perlin(&self.climate[NP_EROSION as usize], x, 0.0, z) as f32;
            let w = sample_double_perlin(&self.climate[NP_WEIRDNESS as usize], x, 0.0, z) as f32;
            let off = self.depth_offset(c, e, w);
            let y = 0;
            let d = (1.0 - (y * 4) as f64 / 128.0 - 83.0 / 160.0 + off) as f32;
            if let Some(np) = np {
                np[2] = (10000.0f32 * c) as i64;
                np[3] = (10000.0f32 * e) as i64;
                np[4] = (10000.0f32 * d) as i64;
                np[5] = (10000.0f32 * w) as i64;
            }
            return d as f64;
        }
        let p = sample_double_perlin(&self.climate[self.nptype as usize], x, 0.0, z);
        if let Some(np) = np { np[self.nptype as usize] = (10000.0f32 * p as f32) as i64; }
        p
    }
    pub fn sample(&self, np: Option<&mut [i64; 6]>, x: i32, y: i32, z: i32, dat: Option<&mut u64>, flags: u32) -> i32 {
        if self.nptype >= 0 {
            let mut local = [0i64; 6];
            let npr = match np { Some(n) => { *n = [0; 6]; n } None => &mut local };
            return (10000.0 * self.sample_climate_para(Some(npr), x as f64, z as f64)) as i64 as i32;
        }
        let (mut px, mut pz) = (x as f64, z as f64);
        if flags & SAMPLE_NO_SHIFT == 0 {
            px += sample_double_perlin(&self.climate[NP_SHIFT as usize], x as f64, 0.0, z as f64) * 4.0;
            pz += sample_double_perlin(&self.climate[NP_SHIFT as usize], z as f64, x as f64, 0.0) * 4.0;
        }
        let c = sample_double_perlin(&self.climate[NP_CONTINENTALNESS as usize], px, 0.0, pz) as f32;
        let e = sample_double_perlin(&self.climate[NP_EROSION as usize], px, 0.0, pz) as f32;
        let w = sample_double_perlin(&self.climate[NP_WEIRDNESS as usize], px, 0.0, pz) as f32;
        let mut d = 0f32;
        if flags & SAMPLE_NO_DEPTH == 0 {
            let off = self.depth_offset(c, e, w);
            d = (1.0 - (y * 4) as f64 / 128.0 - 83.0 / 160.0 + off) as f32;
        }
        let t = sample_double_perlin(&self.climate[NP_TEMPERATURE as usize], px, 0.0, pz) as f32;
        let h = sample_double_perlin(&self.climate[NP_HUMIDITY as usize], px, 0.0, pz) as f32;
        let p = [(10000.0f32 * t) as i64, (10000.0f32 * h) as i64, (10000.0f32 * c) as i64, (10000.0f32 * e) as i64, (10000.0f32 * d) as i64, (10000.0f32 * w) as i64];
        if let Some(n) = np { *n = p; }
        if flags & SAMPLE_NO_BIOME != 0 { return none; }
        climate_to_biome(self.mc, &p, dat)
    }
    fn gen_3d(&self, out: &mut [i32], r: Range, opt: bool) {
        let mut dat = 0u64;
        let flags = if opt { SAMPLE_NO_SHIFT } else { 0 };
        let scale = if r.scale > 4 { r.scale / 4 } else { 1 };
        let mid = scale / 2;
        let mut p = 0usize;
        for k in 0..r.sy {
            let yk = r.y + k;
            for j in 0..r.sz {
                let zj = (r.z + j) * scale + mid;
                for i in 0..r.sx {
                    let xi = (r.x + i) * scale + mid;
                    out[p] = self.sample(None, xi, yk, zj, if opt { Some(&mut dat) } else { None }, flags);
                    p += 1;
                }
            }
        }
    }
    pub fn gen_scaled(&self, out: &mut [i32], mut r: Range, sha: u64) -> i32 {
        if r.sy == 0 { r.sy = 1; }
        let siz = r.sx as u64 * r.sy as u64 * r.sz as u64;
        if r.scale == 1 {
            let s = get_voronoi_src_range(r);
            let (o, src) = out.split_at_mut(siz as usize);
            let use_src = siz > 1;
            if use_src { self.gen_3d(src, s, false); }
            let mut p = 0usize;
            for k in 0..r.sy {
                for j in 0..r.sz {
                    for i in 0..r.sx {
                        let (mut x4, mut y4, mut z4) = voronoi_access_3d(sha, r.x + i, r.y + k, r.z + j);
                        if use_src {
                            x4 -= s.x; y4 -= s.y; z4 -= s.z;
                            o[p] = src[(y4 as i64 * s.sx as i64 * s.sz as i64 + z4 as i64 * s.sx as i64 + x4 as i64) as usize];
                        } else {
                            o[p] = self.sample(None, x4, y4, z4, None, 0);
                        }
                        p += 1;
                    }
                }
            }
        } else {
            self.gen_3d(out, r, r.scale > 4);
        }
        0
    }
}

struct Tree { steps: &'static [u32], param: &'static [[i32; 2]], nodes: &'static [u64], order: u32 }
fn np_dist(np: &[i64; 6], t: &Tree, idx: usize) -> u64 {
    let node = t.nodes[idx];
    let mut ds = 0u64;
    for i in 0..6 {
        let p = ((node >> (8 * i)) & 0xFF) as usize;
        let pr = &t.param[p];
        let a = np[i].wrapping_sub(pr[1] as i64);
        let b = (pr[0] as i64).wrapping_sub(np[i]);
        let d = if a > 0 { a as u64 } else if b > 0 { b as u64 } else { 0 };
        ds = ds.wrapping_add(d.wrapping_mul(d));
    }
    ds
}
fn resulting_node(np: &[i64; 6], t: &Tree, idx: usize, alt: usize, mut ds: u64, mut depth: usize) -> usize {
    if t.steps[depth] == 0 { return idx; }
    let len = t.nodes.len();
    let mut step;
    loop {
        step = t.steps[depth] as usize;
        depth += 1;
        if idx + step < len { break; }
    }
    let mut inner = ((t.nodes[idx] >> 48) & 0xFFFF) as usize;
    let mut leaf = alt;
    for _ in 0..t.order {
        let ds_inner = np_dist(np, t, inner);
        if ds_inner < ds {
            let leaf2 = resulting_node(np, t, inner, leaf, ds, depth);
            let ds_leaf2 = if inner == leaf2 { ds_inner } else { np_dist(np, t, leaf2) };
            if ds_leaf2 < ds { ds = ds_leaf2; leaf = leaf2; }
        }
        inner = (inner + step) & 0xFFFF;
        if inner >= len { break; }
    }
    leaf
}
pub fn climate_to_biome(mc: i32, np: &[i64; 6], dat: Option<&mut u64>) -> i32 {
    let t = if mc >= MC_1_21_WD { Tree { steps: BTREE21WD_STEPS, param: BTREE21WD_PARAM, nodes: BTREE21WD_NODES, order: BTREE21WD_ORDER } }
        else if mc >= MC_1_20_6 { Tree { steps: BTREE20_STEPS, param: BTREE20_PARAM, nodes: BTREE20_NODES, order: BTREE20_ORDER } }
        else if mc >= MC_1_19_4 { Tree { steps: BTREE19_STEPS, param: BTREE19_PARAM, nodes: BTREE19_NODES, order: BTREE19_ORDER } }
        else if mc >= MC_1_19_2 { Tree { steps: BTREE192_STEPS, param: BTREE192_PARAM, nodes: BTREE192_NODES, order: BTREE192_ORDER } }
        else { Tree { steps: BTREE18_STEPS, param: BTREE18_PARAM, nodes: BTREE18_NODES, order: BTREE18_ORDER } };
    let idx = match dat {
        Some(d) => {
            let alt = *d as i32 as usize;
            let ds = np_dist(np, &t, alt);
            let idx = resulting_node(np, &t, 0, alt, ds, 0);
            *d = idx as u64;
            idx
        }
        None => resulting_node(np, &t, 0, 0, u64::MAX, 0),
    };
    ((t.nodes[idx] >> 48) & 0xFF) as i32
}

// ---------------- Beta 1.7 ----------------
impl BiomeNoiseBeta {
    pub fn new(mc: i32) -> Self { BiomeNoiseBeta { climate: vec![], nptype: -1, mc } }
    pub fn set_seed(&mut self, seed: u64) {
        let mut s = 0u64;
        set_seed(&mut s, seed.wrapping_mul(9871));
        let a = octave_init_beta(&mut s, 4, 0.025 / 1.5, 0.25, 0.55, 2.0);
        set_seed(&mut s, seed.wrapping_mul(39811));
        let b = octave_init_beta(&mut s, 4, 0.05 / 1.5, 1. / 3., 0.55, 2.0);
        set_seed(&mut s, seed.wrapping_mul(0x84a59));
        let c = octave_init_beta(&mut s, 2, 0.25 / 1.5, 10. / 17., 0.55, 2.0);
        self.climate = vec![a, b, c];
        self.nptype = -1;
    }
    pub fn sample(&self, nv: Option<&mut [f64; 2]>, x: i32, z: i32) -> i32 {
        let f = sample_octave_beta17_biome(&self.climate[2], x as f64, z as f64) * 1.1 + 0.5;
        let mut t = (sample_octave_beta17_biome(&self.climate[0], x as f64, z as f64) * 0.15 + 0.7) * 0.99 + f * 0.01;
        t = 1.0 - (1.0 - t) * (1.0 - t);
        t = t.clamp(0.0, 1.0);
        if self.nptype == NP_TEMPERATURE { return (10000.0f32 * t as f32) as i64 as i32; }
        let mut h = (sample_octave_beta17_biome(&self.climate[1], x as f64, z as f64) * 0.15 + 0.5) * 0.998 + f * 0.002;
        h = h.clamp(0.0, 1.0);
        if self.nptype == NP_HUMIDITY { return (10000.0f32 * h as f32 * t as f32) as i64 as i32; }
        if let Some(nv) = nv { nv[0] = t; nv[1] = h; }
        get_old_beta_biome(t as f32, h as f32)
    }
}
pub fn get_old_beta_biome(t: f32, h: f32) -> i32 {
    const BMAP: [i32; 10] = [plains, desert, forest, taiga, swamp, snowy_tundra, savanna, seasonal_forest, rainforest, shrubland];
    let idx = (t * 63.0) as i32 + (h * 63.0) as i32 * 64;
    BMAP[crate::beta_table::BETA_TABLE[idx as usize] as usize]
}
fn gen_column_noise(snb: &SurfaceNoiseBeta, cx: f64, cz: f64, lacmin: f64) -> SeaCol {
    let mut d = SeaCol::default();
    d.cont_a = sample_octave_amp(&snb.octcont_a, cx, 0.0, cz, 0.0, 0.0, true);
    d.cont_b = sample_octave_amp(&snb.octcont_b, cx, 0.0, cz, 0.0, 0.0, true);
    sample_octave_beta17_terrain(&snb.octmin, &mut d.min, cx, cz, false, lacmin);
    sample_octave_beta17_terrain(&snb.octmax, &mut d.max, cx, cz, false, lacmin);
    sample_octave_beta17_terrain(&snb.octmain, &mut d.main, cx, cz, true, lacmin);
    d
}
fn process_column_noise(out: &mut [f64], src: &SeaCol, climate: &[f64; 2]) {
    let mut humi = 1.0 - climate[0] * climate[1];
    humi *= humi;
    humi *= humi;
    humi = 1.0 - humi;
    let mut cont_a = (src.cont_a + 256.0) / 512.0 * humi;
    if cont_a > 1.0 { cont_a = 1.0; }
    let mut cont_b = src.cont_b / 8000.0;
    if cont_b < 0.0 { cont_b = -cont_b * 0.3; }
    cont_b = cont_b * 3.0 - 2.0;
    if cont_b < 0.0 {
        cont_b /= 2.0;
        cont_b = if cont_b < -1.0 { -1.0 / 1.4 / 2.0 } else { cont_b / 1.4 / 2.0 };
        cont_a = 0.0;
    } else {
        cont_b = if cont_b > 1.0 { 1.0 / 8.0 } else { cont_b / 8.0 };
    }
    cont_a = if cont_a < 0.0 { 0.5 } else { cont_a + 0.5 };
    cont_b = (cont_b * 17.0) / 16.0;
    cont_b = 17.0 / 2.0 + cont_b * 4.0;
    for i in 0..2 {
        let mut proc = ((i as f64 + 7.0 - cont_b) * 12.0) / cont_a;
        if proc < 0.0 { proc *= 4.0; }
        let l = src.min[i] / 512.0;
        let h = src.max[i] / 512.0;
        let s = (src.main[i] / 10.0 + 1.0) / 2.0;
        let mut c = if s < 0.0 { l } else if s > 1.0 { h } else { l + (h - l) * s };
        c -= proc;
        out[i] = c;
    }
}
fn lerp4(a: &[f64], b: &[f64], c: &[f64], d: &[f64], dy: f64, dx: f64, dz: f64) -> f64 {
    let b00 = a[0] + (a[1] - a[0]) * dy;
    let b01 = b[0] + (b[1] - b[0]) * dy;
    let b10 = c[0] + (c[1] - c[0]) * dy;
    let b11 = d[0] + (d[1] - d[0]) * dy;
    let b0 = b00 + (b10 - b00) * dz;
    let b1 = b01 + (b11 - b01) * dz;
    b0 + (b1 - b0) * dx
}
pub fn approx_surface_beta(bnb: &BiomeNoiseBeta, snb: &SurfaceNoiseBeta, x: i32, z: i32) -> f64 {
    let mut climate = [0.0; 2];
    bnb.sample(Some(&mut climate), x, z);
    let mut cols = [0.0; 2];
    let cn = gen_column_noise(snb, x as f64 * 0.25, z as f64 * 0.25, 0.0);
    process_column_noise(&mut cols, &cn, &climate);
    63.0 + (cols[0] * 0.125 + cols[1] * 0.875) * 0.5
}
pub fn gen_biome_noise_beta_scaled(bnb: &BiomeNoiseBeta, snb: Option<&SurfaceNoiseBeta>, out: &mut [i32], r: Range) -> i32 {
    if snb.is_none() || r.scale >= 4 {
        let mid = r.scale >> 1;
        for j in 0..r.sz {
            let z = (r.z + j) * r.scale + mid;
            for i in 0..r.sx {
                let mut climate = [0.0; 2];
                let x = (r.x + i) * r.scale + mid;
                let mut id = bnb.sample(Some(&mut climate), x, z);
                if let Some(snb) = snb {
                    let mut cols = [0.0; 2];
                    let cn = gen_column_noise(snb, x as f64 * 0.25, z as f64 * 0.25, 4.0 / r.scale as f64);
                    process_column_noise(&mut cols, &cn, &climate);
                    if cols[0] * 0.125 + cols[1] * 0.875 <= 0.0 { id = if climate[0] < 0.5 { frozen_ocean } else { ocean }; }
                }
                out[(j as i64 * r.sx as i64 + i as i64) as usize] = id;
            }
        }
        return 0;
    }
    let snb = snb.unwrap();
    let cellwidth = r.scale >> 1;
    let cx1 = r.x >> (2 >> cellwidth);
    let cz1 = r.z >> (2 >> cellwidth);
    let cx2 = cx1 + (r.sx >> (2 >> cellwidth)) + 1;
    let cz2 = cz1 + (r.sz >> (2 >> cellwidth)) + 1;
    let steps = 4 >> cellwidth;
    let (max_dim, min_dim) = if cx2 - cx1 > cz2 - cz1 { (cx2 - cx1, cz2 - cz1) } else { (cz2 - cz1, cx2 - cx1) };
    let buf_len = (min_dim * 2 + 1) as usize;
    let mut buf = vec![SeaCol::default(); buf_len];
    let (mut x_start, mut z_start) = (cx1, cz1);
    let mut idx = 0usize;
    let mut cols = [0f64; 8];
    let mut climate = [0f64; 2];
    const OFF: [i32; 5] = [1, 4, 7, 10, 13];
    for stripe in 0..(max_dim + min_dim - 1) {
        let mut cx = x_start;
        let mut cz = z_start;
        while cx < cx2 && cz >= cz1 {
            let csx = (cx * 4) & !15;
            let csz = (cz * 4) & !15;
            let ci = (cx & 3) as usize;
            let cj = (cz & 3) as usize;
            if stripe == 0 { buf[idx] = gen_column_noise(snb, cx as f64, cz as f64, 0.0); }
            bnb.sample(Some(&mut climate), csx + OFF[ci], csz + OFF[cj]);
            process_column_noise(&mut cols[0..2], &buf[idx], &climate);
            let k1 = (idx + min_dim as usize + 1) % buf_len;
            if cz == cz1 { buf[k1] = gen_column_noise(snb, (cx + 1) as f64, cz as f64, 0.0); }
            bnb.sample(Some(&mut climate), csx + OFF[ci + 1], csz + OFF[cj]);
            process_column_noise(&mut cols[2..4], &buf[k1], &climate);
            let k2 = (idx + min_dim as usize) % buf_len;
            if cx == cx1 { buf[k2] = gen_column_noise(snb, cx as f64, (cz + 1) as f64, 0.0); }
            bnb.sample(Some(&mut climate), csx + OFF[ci], csz + OFF[cj + 1]);
            process_column_noise(&mut cols[4..6], &buf[k2], &climate);
            buf[idx] = gen_column_noise(snb, (cx + 1) as f64, (cz + 1) as f64, 0.0);
            bnb.sample(Some(&mut climate), csx + OFF[ci + 1], csz + OFF[cj + 1]);
            process_column_noise(&mut cols[6..8], &buf[idx], &climate);
            for j in 0..steps {
                let z = cz * steps + j;
                if z < r.z || z >= r.z + r.sz { continue; }
                for i in 0..steps {
                    let x = cx * steps + i;
                    if x < r.x || x >= r.x + r.sx { continue; }
                    let mid = r.scale >> 1;
                    let bx = x * r.scale + mid;
                    let bz = z * r.scale + mid;
                    let mut id = bnb.sample(Some(&mut climate), bx, bz);
                    let dx = (bx & 3) as f64 * 0.25;
                    let dz = (bz & 3) as f64 * 0.25;
                    if lerp4(&cols[0..2], &cols[2..4], &cols[4..6], &cols[6..8], 7. / 8., dx, dz) <= 0.0 {
                        id = if climate[0] < 0.5 { frozen_ocean } else { ocean };
                    }
                    out[((z - r.z) as i64 * r.sx as i64 + (x - r.x) as i64) as usize] = id;
                }
            }
            cx += 1;
            cz -= 1;
            idx = (idx + 1) % buf_len;
        }
        if z_start < cz2 - 1 { z_start += 1; } else { x_start += 1; }
        if stripe + 1 < min_dim { idx = (idx + (min_dim - stripe - 1) as usize) % buf_len; }
        else if stripe + 1 > max_dim { idx = (idx + (stripe - max_dim + 2) as usize) % buf_len; }
        else if x_start > cx1 { idx = (idx + 1) % buf_len; }
    }
    0
}

pub fn get_biome_depth_and_scale(id: i32) -> Option<(f64, f64, i32)> {
    let dh = 62;
    let (s, d, g) = match id {
        ocean => (0.100, -1.000, dh), plains => (0.050, 0.125, dh), desert => (0.050, 0.125, 0), mountains => (0.500, 1.000, dh),
        forest => (0.200, 0.100, dh), taiga => (0.200, 0.200, dh), swamp => (0.100, -0.200, dh), river => (0.000, -0.500, 60),
        frozen_ocean => (0.100, -1.000, dh), frozen_river => (0.000, -0.500, 60), snowy_tundra => (0.050, 0.125, dh),
        snowy_mountains => (0.300, 0.450, dh), mushroom_fields => (0.300, 0.200, 0), mushroom_field_shore => (0.025, 0.000, 0),
        beach => (0.025, 0.000, 64), desert_hills => (0.300, 0.450, 0), wooded_hills => (0.300, 0.450, dh), taiga_hills => (0.300, 0.450, dh),
        mountain_edge => (0.300, 0.800, dh), jungle => (0.200, 0.100, dh), jungle_hills => (0.300, 0.450, dh), jungle_edge => (0.200, 0.100, dh),
        deep_ocean => (0.100, -1.800, dh), stone_shore => (0.800, 0.100, 64), snowy_beach => (0.025, 0.000, 64), birch_forest => (0.200, 0.100, dh),
        birch_forest_hills => (0.300, 0.450, dh), dark_forest => (0.200, 0.100, dh), snowy_taiga => (0.200, 0.200, dh),
        snowy_taiga_hills => (0.300, 0.450, dh), giant_tree_taiga => (0.200, 0.200, dh), giant_tree_taiga_hills => (0.300, 0.450, dh),
        wooded_mountains => (0.500, 1.000, dh), savanna => (0.050, 0.125, dh), savanna_plateau => (0.025, 1.500, dh), badlands => (0.200, 0.100, 0),
        wooded_badlands_plateau => (0.025, 1.500, 0), badlands_plateau => (0.025, 1.500, 0), warm_ocean => (0.100, -1.000, 0),
        lukewarm_ocean => (0.100, -1.000, dh), cold_ocean => (0.100, -1.000, dh), deep_warm_ocean => (0.100, -1.800, 0),
        deep_lukewarm_ocean => (0.100, -1.800, dh), deep_cold_ocean => (0.100, -1.800, dh), deep_frozen_ocean => (0.100, -1.800, dh),
        sunflower_plains => (0.050, 0.125, dh), desert_lakes => (0.250, 0.225, 0), gravelly_mountains => (0.500, 1.000, dh),
        flower_forest => (0.400, 0.100, dh), taiga_mountains => (0.400, 0.300, dh), swamp_hills => (0.300, -0.100, dh), ice_spikes => (0.450, 0.425, 0),
        modified_jungle => (0.400, 0.200, dh), modified_jungle_edge => (0.400, 0.200, dh), tall_birch_forest => (0.400, 0.200, dh),
        tall_birch_hills => (0.500, 0.550, dh), dark_forest_hills => (0.400, 0.200, dh), snowy_taiga_mountains => (0.400, 0.300, dh),
        giant_spruce_taiga => (0.200, 0.200, dh), giant_spruce_taiga_hills => (0.200, 0.200, dh), modified_gravelly_mountains => (0.500, 1.000, dh),
        shattered_savanna => (1.225, 0.3625, dh), shattered_savanna_plateau => (1.212, 1.050, dh), eroded_badlands => (0.200, 0.100, 0),
        modified_wooded_badlands_plateau => (0.300, 0.450, 0), modified_badlands_plateau => (0.300, 0.450, 0), bamboo_jungle => (0.200, 0.100, dh),
        bamboo_jungle_hills => (0.300, 0.450, dh),
        _ => return None,
    };
    Some((d, s, g))
}
