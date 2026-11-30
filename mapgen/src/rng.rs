//! Java Random, Xoroshiro128++ and Minecraft's layer seed helpers (port of cubiomes rng.h).
#![allow(dead_code)]

#[inline] pub fn rotl64(x: u64, b: u32) -> u64 { x.rotate_left(b) }
#[inline] pub fn rotr32(a: u32, b: u32) -> u32 { a.rotate_right(b) }
#[inline] pub fn floordiv(a: i32, b: i32) -> i32 { let q = a / b; let r = a % b; q - (((a ^ b) < 0 && r != 0) as i32) }

#[inline] pub fn set_seed(seed: &mut u64, value: u64) { *seed = (value ^ 0x5deece66d) & ((1u64 << 48) - 1); }
#[inline] pub fn next(seed: &mut u64, bits: i32) -> i32 {
    *seed = (seed.wrapping_mul(0x5deece66d).wrapping_add(0xb)) & ((1u64 << 48) - 1);
    ((*seed as i64) >> (48 - bits)) as i32
}
#[inline] pub fn next_int(seed: &mut u64, n: i32) -> i32 {
    let m = n.wrapping_sub(1);
    if (m & n) == 0 {
        let x = (n as u64).wrapping_mul(next(seed, 31) as u64);
        return ((x as i64) >> 31) as i32;
    }
    loop {
        let bits = next(seed, 31);
        let val = bits % n;
        if ((bits as u32).wrapping_sub(val as u32).wrapping_add(m as u32) as i32) >= 0 { return val; }
    }
}
#[inline] pub fn next_long(seed: &mut u64) -> u64 {
    let a = next(seed, 32) as u64;
    let b = next(seed, 32) as i64 as u64;
    (a << 32).wrapping_add(b)
}
#[inline] pub fn next_float(seed: &mut u64) -> f32 { next(seed, 24) as f32 / (1 << 24) as f32 }
#[inline] pub fn next_double(seed: &mut u64) -> f64 {
    let mut x = next(seed, 26) as u64;
    x <<= 27;
    x = x.wrapping_add(next(seed, 27) as i64 as u64);
    (x as i64) as f64 / (1u64 << 53) as f64
}
pub fn skip_next_n(seed: &mut u64, n: u64) {
    let (mut m, mut a, mut im, mut ia) = (1u64, 0u64, 0x5deece66du64, 0xbu64);
    let mut k = n;
    while k != 0 {
        if k & 1 != 0 { m = m.wrapping_mul(im); a = im.wrapping_mul(a).wrapping_add(ia); }
        ia = (im.wrapping_add(1)).wrapping_mul(ia);
        im = im.wrapping_mul(im);
        k >>= 1;
    }
    *seed = seed.wrapping_mul(m).wrapping_add(a) & 0xffffffffffff;
}

#[derive(Clone, Copy, Default, Debug)]
pub struct Xoroshiro { pub lo: u64, pub hi: u64 }
pub fn x_set_seed(xr: &mut Xoroshiro, value: u64) {
    const XL: u64 = 0x9e3779b97f4a7c15; const XH: u64 = 0x6a09e667f3bcc909;
    const A: u64 = 0xbf58476d1ce4e5b9; const B: u64 = 0x94d049bb133111eb;
    let mut l = value ^ XH; let mut h = l.wrapping_add(XL);
    l = (l ^ (l >> 30)).wrapping_mul(A); h = (h ^ (h >> 30)).wrapping_mul(A);
    l = (l ^ (l >> 27)).wrapping_mul(B); h = (h ^ (h >> 27)).wrapping_mul(B);
    xr.lo = l ^ (l >> 31); xr.hi = h ^ (h >> 31);
}
#[inline] pub fn x_next_long(xr: &mut Xoroshiro) -> u64 {
    let (l, mut h) = (xr.lo, xr.hi);
    let n = rotl64(l.wrapping_add(h), 17).wrapping_add(l);
    h ^= l;
    xr.lo = rotl64(l, 49) ^ h ^ (h << 21);
    xr.hi = rotl64(h, 28);
    n
}
#[inline] pub fn x_next_int(xr: &mut Xoroshiro, n: u32) -> i32 {
    let mut r = (x_next_long(xr) & 0xFFFFFFFF).wrapping_mul(n as u64);
    if (r as u32) < n {
        while (r as u32) < (!n).wrapping_add(1) % n {
            r = (x_next_long(xr) & 0xFFFFFFFF).wrapping_mul(n as u64);
        }
    }
    (r >> 32) as i32
}
#[inline] pub fn x_next_double(xr: &mut Xoroshiro) -> f64 { (x_next_long(xr) >> (64 - 53)) as f64 * 1.1102230246251565E-16 }
#[inline] pub fn x_next_float(xr: &mut Xoroshiro) -> f32 { (x_next_long(xr) >> (64 - 24)) as f32 * 5.9604645E-8f32 }
pub fn x_skip_n(xr: &mut Xoroshiro, mut count: i32) { while count > 0 { x_next_long(xr); count -= 1; } }
pub fn x_next_long_j(xr: &mut Xoroshiro) -> u64 {
    let a = (x_next_long(xr) >> 32) as i32;
    let b = (x_next_long(xr) >> 32) as i32;
    ((a as i64 as u64) << 32).wrapping_add(b as i64 as u64)
}
pub fn x_next_int_j(xr: &mut Xoroshiro, n: u32) -> i32 {
    let n = n as i32;
    let m = n.wrapping_sub(1);
    if (m & n) == 0 {
        let x = (n as u64).wrapping_mul(x_next_long(xr) >> 33);
        return ((x as i64) >> 31) as i32;
    }
    loop {
        let bits = (x_next_long(xr) >> 33) as i32;
        let val = bits % n;
        if ((bits as u32).wrapping_sub(val as u32).wrapping_add(m as u32) as i32) >= 0 { return val; }
    }
}

#[inline] pub fn mc_step_seed(s: u64, salt: u64) -> u64 { s.wrapping_mul(s.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)).wrapping_add(salt) }
#[inline] pub fn mc_first_int(s: u64, m: i32) -> i32 { let mut r = (((s as i64) >> 24) % m as i64) as i32; if r < 0 { r += m; } r }
#[inline] pub fn mc_first_is_zero(s: u64, m: i32) -> bool { (((s as i64) >> 24) % m as i64) as i32 == 0 }
#[inline] pub fn get_chunk_seed(ss: u64, x: i32, z: i32) -> u64 {
    let mut cs = ss.wrapping_add(x as i64 as u64);
    cs = mc_step_seed(cs, z as i64 as u64);
    cs = mc_step_seed(cs, x as i64 as u64);
    mc_step_seed(cs, z as i64 as u64)
}
#[inline] pub fn get_layer_salt(salt: u64) -> u64 { let ls = mc_step_seed(salt, salt); let ls = mc_step_seed(ls, salt); mc_step_seed(ls, salt) }
#[inline] pub fn get_start_salt(ws: u64, ls: u64) -> u64 { let st = mc_step_seed(ws, ls); let st = mc_step_seed(st, ls); mc_step_seed(st, ls) }
#[inline] pub fn get_start_seed(ws: u64, ls: u64) -> u64 { mc_step_seed(get_start_salt(ws, ls), 0) }

#[inline] pub fn lerp(part: f64, from: f64, to: f64) -> f64 { from + part * (to - from) }
#[inline] pub fn lerp2(dx: f64, dy: f64, v00: f64, v10: f64, v01: f64, v11: f64) -> f64 { lerp(dy, lerp(dx, v00, v10), lerp(dx, v01, v11)) }
#[inline] pub fn lerp3(dx: f64, dy: f64, dz: f64, v000: f64, v100: f64, v010: f64, v110: f64, v001: f64, v101: f64, v011: f64, v111: f64) -> f64 {
    let a = lerp2(dx, dy, v000, v100, v010, v110);
    let b = lerp2(dx, dy, v001, v101, v011, v111);
    lerp(dz, a, b)
}
#[inline] pub fn clamped_lerp(part: f64, from: f64, to: f64) -> f64 { if part <= 0.0 { from } else if part >= 1.0 { to } else { lerp(part, from, to) } }
pub fn mul_inv(mut x: u64, mut m: u64) -> u64 {
    if (m as i64) <= 1 { return 0; }
    let n = m; let (mut a, mut b) = (0u64, 1u64);
    while (x as i64) > 1 {
        if m == 0 { return 0; }
        let q = x / m;
        let t = m; m = x % m; x = t;
        let t = a; a = b.wrapping_sub(q.wrapping_mul(a)); b = t;
    }
    if (b as i64) < 0 { b = b.wrapping_add(n); }
    b
}
