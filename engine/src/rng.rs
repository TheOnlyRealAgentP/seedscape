//! Minecraft's random number generators: java.util.Random ("legacy"), Xoroshiro128++,
//! and their positional factories (seeded from block positions or names).
use md5::{Digest, Md5};

/// The game's `Mth.getSeed(x, y, z)` (note the 32-bit overflow on `x * 3129871`).
pub fn pos_seed(x: i32, y: i32, z: i32) -> i64 {
    let mut l = (x.wrapping_mul(3129871) as i64) ^ (z as i64).wrapping_mul(116129781) ^ (y as i64);
    l = l.wrapping_mul(l).wrapping_mul(42317861).wrapping_add(l.wrapping_mul(11));
    l >> 16
}

pub fn java_hash(s: &str) -> i32 {
    let mut h: i32 = 0;
    for c in s.encode_utf16() {
        h = h.wrapping_mul(31).wrapping_add(c as i32);
    }
    h
}

const MUL: i64 = 0x5DEECE66D;
const MASK: i64 = (1 << 48) - 1;

#[derive(Clone)]
pub struct JavaRandom {
    seed: i64,
}
impl JavaRandom {
    pub fn new(seed: i64) -> Self {
        JavaRandom { seed: (seed ^ MUL) & MASK }
    }
    pub fn set_seed(&mut self, seed: i64) {
        self.seed = (seed ^ MUL) & MASK;
    }
    /// `WorldgenRandom.setLargeFeatureSeed`
    pub fn large_feature(world_seed: i64, cx: i32, cz: i32) -> Self {
        let mut r = JavaRandom::new(world_seed);
        let a = r.next_long();
        let b = r.next_long();
        let s = (cx as i64).wrapping_mul(a) ^ (cz as i64).wrapping_mul(b) ^ world_seed;
        JavaRandom::new(s)
    }
    #[inline]
    pub fn next(&mut self, bits: u32) -> i32 {
        self.seed = (self.seed.wrapping_mul(MUL).wrapping_add(11)) & MASK;
        (self.seed >> (48 - bits)) as i32
    }
    pub fn next_int(&mut self) -> i32 {
        self.next(32)
    }
    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        if bound & bound.wrapping_neg() == bound {
            return ((bound as i64 * self.next(31) as i64) >> 31) as i32;
        }
        loop {
            let bits = self.next(31);
            let val = bits % bound;
            if bits.wrapping_sub(val).wrapping_add(bound - 1) >= 0 {
                return val;
            }
        }
    }
    pub fn next_long(&mut self) -> i64 {
        ((self.next(32) as i64) << 32).wrapping_add(self.next(32) as i64)
    }
    pub fn next_bool(&mut self) -> bool {
        self.next(1) != 0
    }
    pub fn next_float(&mut self) -> f32 {
        self.next(24) as f32 * (1.0 / (1u32 << 24) as f32)
    }
    pub fn next_double(&mut self) -> f64 {
        let a = self.next(26) as i64;
        let b = self.next(27) as i64;
        ((a << 27) + b) as f64 * (1.0 / (1u64 << 53) as f64)
    }
    pub fn consume(&mut self, n: usize) {
        for _ in 0..n {
            self.seed = (self.seed.wrapping_mul(MUL).wrapping_add(11)) & MASK;
        }
    }
}

#[derive(Clone)]
pub struct Xoroshiro {
    lo: u64,
    hi: u64,
}
fn mix_stafford13(mut v: u64) -> u64 {
    v = (v ^ (v >> 30)).wrapping_mul(0xBF58476D1CE4E5B9);
    v = (v ^ (v >> 27)).wrapping_mul(0x94D049BB133111EB);
    v ^ (v >> 31)
}
impl Xoroshiro {
    pub fn new(seed: i64) -> Self {
        let lo = (seed as u64) ^ 0x6A09E667F3BCC909;
        let hi = lo.wrapping_add(0x9E3779B97F4A7C15);
        Xoroshiro { lo: mix_stafford13(lo), hi: mix_stafford13(hi) }
    }
    pub fn from_parts(lo: u64, hi: u64) -> Self {
        let mut r = Xoroshiro { lo, hi };
        if r.lo == 0 && r.hi == 0 {
            r.lo = 0x9E3779B97F4A7C15;
            r.hi = 0x6A09E667F3BCC909;
        }
        r
    }
    #[inline]
    pub fn next_u64(&mut self) -> u64 {
        let (lo, mut hi) = (self.lo, self.hi);
        let v = lo.wrapping_add(hi).rotate_left(17).wrapping_add(lo);
        hi ^= lo;
        self.lo = lo.rotate_left(49) ^ hi ^ (hi << 21);
        self.hi = hi.rotate_left(28);
        v
    }
    pub fn next_long(&mut self) -> i64 {
        self.next_u64() as i64
    }
    pub fn next_int(&mut self) -> i32 {
        self.next_u64() as i32
    }
    pub fn next_int_bound(&mut self, bound: i32) -> i32 {
        if bound <= 0 {
            return 0;
        }
        let b = bound as u64;
        let mut r = (self.next_u64() as u32) as u64;
        let mut m = r * b;
        let mut l = m & 0xFFFF_FFFF;
        if l < b {
            let t = ((!(bound as u32)).wrapping_add(1) % (bound as u32)) as u64;
            while l < t {
                r = (self.next_u64() as u32) as u64;
                m = r * b;
                l = m & 0xFFFF_FFFF;
            }
        }
        (m >> 32) as i32
    }
    pub fn next_bool(&mut self) -> bool {
        (self.next_u64() & 1) != 0
    }
    pub fn next_float(&mut self) -> f32 {
        (self.next_u64() >> 40) as f32 * (1.0 / (1u32 << 24) as f32)
    }
    pub fn next_double(&mut self) -> f64 {
        (self.next_u64() >> 11) as f64 * 1.110_223_024_625_156_5E-16
    }
    pub fn consume(&mut self, n: usize) {
        for _ in 0..n {
            self.next_u64();
        }
    }
}

/// Either kind of game random, so code can be written once.
#[derive(Clone)]
pub enum Rand {
    Java(JavaRandom),
    Xoro(Xoroshiro),
}
impl Rand {
    pub fn next_int_bound(&mut self, b: i32) -> i32 {
        match self { Rand::Java(r) => r.next_int_bound(b), Rand::Xoro(r) => r.next_int_bound(b) }
    }
    pub fn next_long(&mut self) -> i64 {
        match self { Rand::Java(r) => r.next_long(), Rand::Xoro(r) => r.next_long() }
    }
    pub fn next_float(&mut self) -> f32 {
        match self { Rand::Java(r) => r.next_float(), Rand::Xoro(r) => r.next_float() }
    }
    pub fn next_double(&mut self) -> f64 {
        match self { Rand::Java(r) => r.next_double(), Rand::Xoro(r) => r.next_double() }
    }
    pub fn next_bool(&mut self) -> bool {
        match self { Rand::Java(r) => r.next_bool(), Rand::Xoro(r) => r.next_bool() }
    }
    pub fn consume(&mut self, n: usize) {
        match self { Rand::Java(r) => r.consume(n), Rand::Xoro(r) => r.consume(n) }
    }
    pub fn between(&mut self, lo: i32, hi: i32) -> i32 {
        self.next_int_bound(hi - lo + 1) + lo
    }
    pub fn fork_positional(&mut self) -> Positional {
        match self {
            Rand::Java(r) => Positional::Java(r.next_long()),
            Rand::Xoro(r) => {
                let lo = r.next_u64();
                let hi = r.next_u64();
                Positional::Xoro(lo, hi)
            }
        }
    }
}

#[derive(Clone, Copy)]
pub enum Positional {
    Java(i64),
    Xoro(u64, u64),
}
impl Positional {
    pub fn at(&self, x: i32, y: i32, z: i32) -> Rand {
        match *self {
            Positional::Java(s) => Rand::Java(JavaRandom::new(pos_seed(x, y, z) ^ s)),
            Positional::Xoro(lo, hi) => Rand::Xoro(Xoroshiro::from_parts((pos_seed(x, y, z) as u64) ^ lo, hi)),
        }
    }
    pub fn from_hash(&self, name: &str) -> Rand {
        match *self {
            Positional::Java(s) => Rand::Java(JavaRandom::new((java_hash(name) as i64) ^ s)),
            Positional::Xoro(lo, hi) => {
                let h = Md5::digest(name.as_bytes());
                let a = u64::from_be_bytes(h[0..8].try_into().unwrap());
                let b = u64::from_be_bytes(h[8..16].try_into().unwrap());
                Rand::Xoro(Xoroshiro::from_parts(a ^ lo, b ^ hi))
            }
        }
    }
}

/// The game's world random for a settings preset: Xoroshiro unless `legacy_random_source`.
pub fn world_positional(seed: i64, legacy: bool) -> Positional {
    if legacy { Rand::Java(JavaRandom::new(seed)).fork_positional() } else { Rand::Xoro(Xoroshiro::new(seed)).fork_positional() }
}

#[inline]
pub fn floor_div(a: i32, b: i32) -> i32 {
    a.div_euclid(b)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn java_random_matches_java() {
        // new Random(0).nextInt() == -1155484576, nextLong of Random(42) first = -5025562857975149833
        assert_eq!(JavaRandom::new(0).next_int(), -1155484576);
        assert_eq!(JavaRandom::new(42).next_long(), -5025562857975149833);
        let mut r = JavaRandom::new(12345);
        assert_eq!(r.next_int_bound(100), 51);
    }
    #[test]
    fn pos_seed_overflow() {
        // x*3129871 wraps in 32 bits for large x
        assert_eq!(pos_seed(0, 0, 0), 0);
        let _ = pos_seed(30_000_000, 64, -30_000_000);
    }
}
