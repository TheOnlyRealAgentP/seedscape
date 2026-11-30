//! Perlin / simplex / octave noise (port of cubiomes noise.c).
use crate::rng::*;

#[derive(Clone, Copy)]
pub struct PerlinNoise {
    pub d: [u8; 257],
    pub h2: u8,
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub amplitude: f64,
    pub lacunarity: f64,
    pub d2: f64,
    pub t2: f64,
}
impl Default for PerlinNoise {
    fn default() -> Self { PerlinNoise { d: [0; 257], h2: 0, a: 0.0, b: 0.0, c: 0.0, amplitude: 0.0, lacunarity: 0.0, d2: 0.0, t2: 0.0 } }
}
#[derive(Clone, Default)]
pub struct OctaveNoise { pub octaves: Vec<PerlinNoise> }
impl OctaveNoise { pub fn octcnt(&self) -> usize { self.octaves.len() } }
#[derive(Clone, Default)]
pub struct DoublePerlinNoise { pub amplitude: f64, pub oct_a: OctaveNoise, pub oct_b: OctaveNoise }

#[inline]
pub fn indexed_lerp(idx: u8, a: f64, b: f64, c: f64) -> f64 {
    match idx & 0xf {
        0 => a + b, 1 => -a + b, 2 => a - b, 3 => -a - b,
        4 => a + c, 5 => -a + c, 6 => a - c, 7 => -a - c,
        8 => b + c, 9 => -b + c, 10 => b - c, 11 => -b - c,
        12 => a + b, 13 => -b + c, 14 => -a + b, _ => -b - c,
    }
}
#[inline(always)] fn fade(d: f64) -> f64 { d * d * d * (d * (d * 6.0 - 15.0) + 10.0) }

fn finish_init(n: &mut PerlinNoise) {
    n.d[256] = n.d[0];
    let i2 = n.b.floor();
    let d2 = n.b - i2;
    n.h2 = (i2 as i32) as u8;
    n.d2 = d2;
    n.t2 = fade(d2);
}
pub fn perlin_init(seed: &mut u64) -> PerlinNoise {
    let mut n = PerlinNoise::default();
    n.a = next_double(seed) * 256.0;
    n.b = next_double(seed) * 256.0;
    n.c = next_double(seed) * 256.0;
    n.amplitude = 1.0;
    n.lacunarity = 1.0;
    for i in 0..256 { n.d[i] = i as u8; }
    for i in 0..256 {
        let j = next_int(seed, 256 - i as i32) as usize + i;
        n.d.swap(i, j);
    }
    finish_init(&mut n);
    n
}
pub fn x_perlin_init(xr: &mut Xoroshiro) -> PerlinNoise {
    let mut n = PerlinNoise::default();
    n.a = x_next_double(xr) * 256.0;
    n.b = x_next_double(xr) * 256.0;
    n.c = x_next_double(xr) * 256.0;
    n.amplitude = 1.0;
    n.lacunarity = 1.0;
    for i in 0..256 { n.d[i] = i as u8; }
    for i in 0..256 {
        let j = x_next_int(xr, 256 - i as u32) as usize + i;
        n.d.swap(i, j);
    }
    finish_init(&mut n);
    n
}

#[inline]
pub fn sample_perlin(n: &PerlinNoise, mut d1: f64, mut d2: f64, mut d3: f64, yamp: f64, ymin: f64) -> f64 {
    let (h2, t2): (u8, f64);
    if d2 == 0.0 {
        d2 = n.d2; h2 = n.h2; t2 = n.t2;
    } else {
        d2 += n.b;
        let i2 = d2.floor();
        d2 -= i2;
        h2 = (i2 as i32) as u8;
        t2 = fade(d2);
    }
    d1 += n.a;
    d3 += n.c;
    let i1 = d1.floor();
    let i3 = d3.floor();
    d1 -= i1;
    d3 -= i3;
    let h1 = (i1 as i32) as u8;
    let h3 = (i3 as i32) as u8;
    let t1 = fade(d1);
    let t3 = fade(d3);
    if yamp != 0.0 {
        let yclamp = if ymin < d2 { ymin } else { d2 };
        d2 -= (yclamp / yamp).floor() * yamp;
    }
    let idx = &n.d;
    let g = |i: u8| idx[i as usize];
    let g1 = |i: u8| idx[i as usize + 1];
    let v1a = g(h1).wrapping_add(h2);
    let v1b = g1(h1).wrapping_add(h2);
    let v2a = g(v1a).wrapping_add(h3);
    let v2b = g1(v1a).wrapping_add(h3);
    let v3a = g(v1b).wrapping_add(h3);
    let v3b = g1(v1b).wrapping_add(h3);
    let l1 = indexed_lerp(g(v2a), d1, d2, d3);
    let l5 = indexed_lerp(g1(v2a), d1, d2, d3 - 1.0);
    let l2 = indexed_lerp(g(v3a), d1 - 1.0, d2, d3);
    let l6 = indexed_lerp(g1(v3a), d1 - 1.0, d2, d3 - 1.0);
    let l3 = indexed_lerp(g(v2b), d1, d2 - 1.0, d3);
    let l7 = indexed_lerp(g1(v2b), d1, d2 - 1.0, d3 - 1.0);
    let l4 = indexed_lerp(g(v3b), d1 - 1.0, d2 - 1.0, d3);
    let l8 = indexed_lerp(g1(v3b), d1 - 1.0, d2 - 1.0, d3 - 1.0);
    let l1 = lerp(t1, l1, l2);
    let l3 = lerp(t1, l3, l4);
    let l5 = lerp(t1, l5, l6);
    let l7 = lerp(t1, l7, l8);
    let l1 = lerp(t2, l1, l3);
    let l5 = lerp(t2, l5, l7);
    lerp(t3, l1, l5)
}

fn sample_perlin_beta17_terrain(n: &PerlinNoise, v: &mut [f64; 2], mut d1: f64, mut d3: f64, y_lac_amp: f64) {
    let mut gen_flag: i32 = -1;
    let (mut l1, mut l3, mut l5, mut l7) = (0.0, 0.0, 0.0, 0.0);
    d1 += n.a;
    d3 += n.c;
    // the game's permutation table is 512 long (p[i+256] = p[i]); index modulo 256
    let idx = |i: i32| n.d[(i & 255) as usize] as i32;
    let mut i1 = d1.floor() as i32;
    let mut i3 = d3.floor() as i32;
    d1 -= i1 as f64;
    d3 -= i3 as f64;
    let t1 = fade(d1);
    let t3 = fade(d3);
    i1 &= 0xff;
    i3 &= 0xff;
    let (mut yic, mut gf_copy) = (0, 0);
    for yi in 0..=7 {
        let d2 = yi as f64 * n.lacunarity * y_lac_amp + n.b;
        let i2 = (d2.floor() as i32) & 0xff;
        if yi == 0 || i2 != gen_flag {
            yic = yi;
            gf_copy = gen_flag;
            gen_flag = i2;
        }
    }
    gen_flag = gf_copy;
    for yi in yic..=8 {
        let mut d2 = yi as f64 * n.lacunarity * y_lac_amp + n.b;
        let mut i2 = d2.floor() as i32;
        d2 -= i2 as f64;
        let t2 = fade(d2);
        i2 &= 0xff;
        if yi == 0 || i2 != gen_flag {
            gen_flag = i2;
            let a1 = idx(i1) + i2;
            let b1 = idx(i1 + 1) + i2;
            let a2 = idx(a1) + i3;
            let a3 = idx(a1 + 1) + i3;
            let b2 = idx(b1) + i3;
            let b3 = idx(b1 + 1) + i3;
            let m1 = indexed_lerp(idx(a2) as u8, d1, d2, d3);
            let l2 = indexed_lerp(idx(b2) as u8, d1 - 1.0, d2, d3);
            let m3 = indexed_lerp(idx(a3) as u8, d1, d2 - 1.0, d3);
            let l4 = indexed_lerp(idx(b3) as u8, d1 - 1.0, d2 - 1.0, d3);
            let m5 = indexed_lerp(idx(a2 + 1) as u8, d1, d2, d3 - 1.0);
            let l6 = indexed_lerp(idx(b2 + 1) as u8, d1 - 1.0, d2, d3 - 1.0);
            let m7 = indexed_lerp(idx(a3 + 1) as u8, d1, d2 - 1.0, d3 - 1.0);
            let l8 = indexed_lerp(idx(b3 + 1) as u8, d1 - 1.0, d2 - 1.0, d3 - 1.0);
            l1 = lerp(t1, m1, l2);
            l3 = lerp(t1, m3, l4);
            l5 = lerp(t1, m5, l6);
            l7 = lerp(t1, m7, l8);
        }
        if yi >= 7 {
            let n1 = lerp(t2, l1, l3);
            let n5 = lerp(t2, l5, l7);
            v[(yi - 7) as usize] += lerp(t3, n1, n5) * n.amplitude;
        }
    }
}

fn simplex_grad(idx: i32, x: f64, y: f64, z: f64, d: f64) -> f64 {
    let mut con = d - x * x - y * y - z * z;
    if con < 0.0 { return 0.0; }
    con *= con;
    con * con * indexed_lerp(idx as u8, x, y, z)
}
pub fn sample_simplex_2d(n: &PerlinNoise, x: f64, y: f64) -> f64 {
    let skew = 0.5 * (3f64.sqrt() - 1.0);
    let unskew = (3.0 - 3f64.sqrt()) / 6.0;
    let hf = (x + y) * skew;
    let hx = (x + hf).floor() as i32;
    let hz = (y + hf).floor() as i32;
    let mhxz = (hx + hz) as f64 * unskew;
    let x0 = x - (hx as f64 - mhxz);
    let y0 = y - (hz as f64 - mhxz);
    let offx = (x0 > y0) as i32;
    let offz = 1 - offx;
    let x1 = x0 - offx as f64 + unskew;
    let y1 = y0 - offz as f64 + unskew;
    let x2 = x0 - 1.0 + 2.0 * unskew;
    let y2 = y0 - 1.0 + 2.0 * unskew;
    let d = |i: i32| n.d[(i & 0xff) as usize] as i32;
    let mut gi0 = d(hz);
    let mut gi1 = d(hz + offz);
    let mut gi2 = d(hz + 1);
    gi0 = d(gi0 + hx);
    gi1 = d(gi1 + hx + offx);
    gi2 = d(gi2 + hx + 1);
    let mut t = 0.0;
    t += simplex_grad(gi0 % 12, x0, y0, 0.0, 0.5);
    t += simplex_grad(gi1 % 12, x1, y1, 0.0, 0.5);
    t += simplex_grad(gi2 % 12, x2, y2, 0.0, 0.5);
    70.0 * t
}

pub fn octave_init(seed: &mut u64, omin: i32, len: i32) -> OctaveNoise {
    let end = omin + len - 1;
    let mut persist = 1.0 / ((1i64 << len) as f64 - 1.0);
    let mut lacuna = 2f64.powi(end);
    let mut octs = vec![];
    if len < 1 || end > 0 {
        return OctaveNoise { octaves: octs };
    }
    let mut i;
    if end == 0 {
        let mut p = perlin_init(seed);
        p.amplitude = persist;
        p.lacunarity = lacuna;
        octs.push(p);
        persist *= 2.0;
        lacuna *= 0.5;
        i = 1;
    } else {
        skip_next_n(seed, ((-end) as i64 * 262) as u64);
        i = 0;
    }
    while i < len {
        let mut p = perlin_init(seed);
        p.amplitude = persist;
        p.lacunarity = lacuna;
        octs.push(p);
        persist *= 2.0;
        lacuna *= 0.5;
        i += 1;
    }
    OctaveNoise { octaves: octs }
}
pub fn octave_init_beta(seed: &mut u64, octcnt: i32, mut lac: f64, lac_mul: f64, mut persist: f64, persist_mul: f64) -> OctaveNoise {
    let mut octs = vec![];
    for _ in 0..octcnt {
        let mut p = perlin_init(seed);
        p.amplitude = persist;
        p.lacunarity = lac;
        persist *= persist_mul;
        lac *= lac_mul;
        octs.push(p);
    }
    OctaveNoise { octaves: octs }
}
const MD5_OCTAVE_N: [[u64; 2]; 13] = [
    [0xb198de63a8012672, 0x7b84cad43ef7b5a8], [0x0fd787bfbc403ec3, 0x74a4a31ca21b48b8], [0x36d326eed40efeb2, 0x5be9ce18223c636a],
    [0x082fe255f8be6631, 0x4e96119e22dedc81], [0x0ef68ec68504005e, 0x48b6bf93a2789640], [0xf11268128982754f, 0x257a1d670430b0aa],
    [0xe51c98ce7d1de664, 0x5f9478a733040c45], [0x6d7b49e7e429850a, 0x2e3063c622a24777], [0xbd90d5377ba1b762, 0xc07317d419a7548d],
    [0x53d39c6752dac858, 0xbcd1c5a80ab65b3e], [0xb4a24d7a84e7677b, 0x023ff9668e89b5c4], [0xdffa22b534c5f608, 0xb9b67517d3665ca9],
    [0xd50708086cef4d7c, 0x6e1651ecc7f43309],
];
const LACUNA_INI: [f64; 13] = [1.0, 0.5, 0.25, 1. / 8., 1. / 16., 1. / 32., 1. / 64., 1. / 128., 1. / 256., 1. / 512., 1. / 1024., 1. / 2048., 1. / 4096.];
const PERSIST_INI: [f64; 10] = [0.0, 1.0, 2. / 3., 4. / 7., 8. / 15., 16. / 31., 32. / 63., 64. / 127., 128. / 255., 256. / 511.];
pub fn x_octave_init(xr: &mut Xoroshiro, amplitudes: &[f64], omin: i32, len: i32, nmax: i32) -> OctaveNoise {
    let mut lacuna = LACUNA_INI[(-omin) as usize];
    let mut persist = PERSIST_INI[len as usize];
    let xlo = x_next_long(xr);
    let xhi = x_next_long(xr);
    let mut octs = vec![];
    let mut n = 0;
    let mut i = 0;
    while i < len && n != nmax {
        if amplitudes[i as usize] != 0.0 {
            let k = (12 + omin + i) as usize;
            let mut pxr = Xoroshiro { lo: xlo ^ MD5_OCTAVE_N[k][0], hi: xhi ^ MD5_OCTAVE_N[k][1] };
            let mut p = x_perlin_init(&mut pxr);
            p.amplitude = amplitudes[i as usize] * persist;
            p.lacunarity = lacuna;
            octs.push(p);
            n += 1;
        }
        i += 1;
        lacuna *= 2.0;
        persist *= 0.5;
    }
    OctaveNoise { octaves: octs }
}

pub fn sample_octave_amp(n: &OctaveNoise, x: f64, y: f64, z: f64, yamp: f64, ymin: f64, ydefault: bool) -> f64 {
    let mut v = 0.0;
    for p in &n.octaves {
        let lf = p.lacunarity;
        let ax = x * lf;
        let ay = if ydefault { -p.b } else { y * lf };
        let az = z * lf;
        v += p.amplitude * sample_perlin(p, ax, ay, az, yamp * lf, ymin * lf);
    }
    v
}
pub fn sample_octave(n: &OctaveNoise, x: f64, y: f64, z: f64) -> f64 {
    let mut v = 0.0;
    for p in &n.octaves {
        let lf = p.lacunarity;
        v += p.amplitude * sample_perlin(p, x * lf, y * lf, z * lf, 0.0, 0.0);
    }
    v
}
pub fn sample_octave_2d(n: &OctaveNoise, x: f64, z: f64) -> f64 {
    let mut v = 0.0;
    for p in &n.octaves {
        let lf = p.lacunarity;
        v += p.amplitude * sample_perlin(p, x * lf, -p.b, z * lf, 0.0, 0.0);
    }
    v
}
pub fn sample_octave_beta17_biome(n: &OctaveNoise, x: f64, z: f64) -> f64 {
    let mut v = 0.0;
    for p in &n.octaves {
        let lf = p.lacunarity;
        let ax = x * lf + p.a;
        let az = z * lf + p.b;
        v += p.amplitude * sample_simplex_2d(p, ax, az);
    }
    v
}
pub fn sample_octave_beta17_terrain(n: &OctaveNoise, v: &mut [f64; 2], x: f64, z: f64, y_lac_flag: bool, lacmin: f64) {
    v[0] = 0.0;
    v[1] = 0.0;
    for p in &n.octaves {
        let lf = p.lacunarity;
        if lacmin != 0.0 && lf > lacmin { continue; }
        sample_perlin_beta17_terrain(p, v, x * lf, z * lf, if y_lac_flag { 0.5 } else { 1.0 });
    }
}

pub fn double_perlin_init(seed: &mut u64, omin: i32, len: i32) -> DoublePerlinNoise {
    let amplitude = (10.0 / 6.0) * len as f64 / (len + 1) as f64;
    let oct_a = octave_init(seed, omin, len);
    let oct_b = octave_init(seed, omin, len);
    DoublePerlinNoise { amplitude, oct_a, oct_b }
}
const AMP_INI: [f64; 10] = [0.0, 5. / 6., 10. / 9., 15. / 12., 20. / 15., 25. / 18., 30. / 21., 35. / 24., 40. / 27., 45. / 30.];
pub fn x_double_perlin_init(xr: &mut Xoroshiro, amplitudes: &[f64], omin: i32, len: i32, nmax: i32) -> DoublePerlinNoise {
    let (mut na, mut nb) = (-1, -1);
    if nmax > 0 {
        na = (nmax + 1) >> 1;
        nb = nmax - na;
    }
    let oct_a = x_octave_init(xr, amplitudes, omin, len, na);
    let oct_b = x_octave_init(xr, amplitudes, omin, len, nb);
    let mut l = len;
    let mut i = len - 1;
    while i >= 0 && amplitudes[i as usize] == 0.0 { l -= 1; i -= 1; }
    let mut i = 0;
    while amplitudes[i as usize] == 0.0 { l -= 1; i += 1; }
    DoublePerlinNoise { amplitude: AMP_INI[l as usize], oct_a, oct_b }
}
pub fn sample_double_perlin(n: &DoublePerlinNoise, x: f64, y: f64, z: f64) -> f64 {
    let f = 337.0 / 331.0;
    let mut v = 0.0;
    v += sample_octave(&n.oct_a, x, y, z);
    v += sample_octave(&n.oct_b, x * f, y * f, z * f);
    v * n.amplitude
}
