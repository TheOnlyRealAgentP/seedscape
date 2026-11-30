//! Gradient noises used by world generation (ported from the game's math; 26.x noise layout).
use crate::rng::{Positional, Rand};

const GRAD: [[f64; 3]; 16] = [
    [1., 1., 0.], [-1., 1., 0.], [1., -1., 0.], [-1., -1., 0.], [1., 0., 1.], [-1., 0., 1.], [1., 0., -1.], [-1., 0., -1.],
    [0., 1., 1.], [0., -1., 1.], [0., 1., -1.], [0., -1., -1.], [1., 1., 0.], [0., -1., 1.], [-1., 1., 0.], [0., -1., -1.],
];
#[inline]
fn grad_dot(h: i32, x: f64, y: f64, z: f64) -> f64 {
    let g = &GRAD[(h & 15) as usize];
    g[0] * x + g[1] * y + g[2] * z
}
#[inline]
fn smoothstep(x: f64) -> f64 {
    x * x * x * (x * (x * 6.0 - 15.0) + 10.0)
}
#[inline]
pub fn lerp(t: f64, a: f64, b: f64) -> f64 {
    a + t * (b - a)
}
#[inline]
fn wrap(x: f64) -> f64 {
    x - (x / 3.3554432E7 + 0.5).floor() * 3.3554432E7
}

#[derive(Clone)]
pub struct Improved {
    p: [u8; 256],
    pub xo: f64,
    pub yo: f64,
    pub zo: f64,
}
impl Improved {
    pub fn new(r: &mut Rand) -> Self {
        Self::with_offset(r, 256.0)
    }
    pub fn with_offset(r: &mut Rand, scale: f64) -> Self {
        let xo = r.next_double() * scale;
        let yo = r.next_double() * scale;
        let zo = r.next_double() * scale;
        let mut p = [0u8; 256];
        for (i, v) in p.iter_mut().enumerate() {
            *v = i as u8;
        }
        for i in 0..256 {
            let j = r.next_int_bound(256 - i as i32) as usize;
            p.swap(i, i + j);
        }
        Improved { p, xo, yo, zo }
    }
    #[inline]
    fn perm(&self, x: i32) -> i32 {
        self.p[(x & 255) as usize] as i32
    }
    /// sample at (x, y, z); `smear` is the y fudge scale for smeared noise
    pub fn sample(&self, x: f64, y: f64, z: f64, smear: f64) -> f64 {
        let x1 = wrap(x) + self.xo;
        let y1 = wrap(y) + self.yo;
        let z1 = wrap(z) + self.zo;
        let fx = x1.floor();
        let fy = y1.floor();
        let fz = z1.floor();
        let rx = x1 - fx;
        let ry = y1 - fy;
        let rz = z1 - fz;
        let mut fudged = ry;
        if smear != 0.0 {
            let lim = if y >= 0.0 && y < ry { y } else { ry };
            fudged = ry - (lim / smear + 1e-7).floor() * smear;
        }
        self.sample_lerp(fx as i32, fy as i32, fz as i32, rx, fudged, rz, ry)
    }
    fn sample_lerp(&self, x: i32, y: i32, z: i32, dx: f64, dy: f64, dz: f64, ody: f64) -> f64 {
        let x0 = self.perm(x);
        let x1 = self.perm(x + 1);
        let a = self.perm(x0 + y);
        let b = self.perm(x0 + y + 1);
        let c = self.perm(x1 + y);
        let d = self.perm(x1 + y + 1);
        let d000 = grad_dot(self.perm(a + z), dx, dy, dz);
        let d100 = grad_dot(self.perm(c + z), dx - 1.0, dy, dz);
        let d010 = grad_dot(self.perm(b + z), dx, dy - 1.0, dz);
        let d110 = grad_dot(self.perm(d + z), dx - 1.0, dy - 1.0, dz);
        let d001 = grad_dot(self.perm(a + z + 1), dx, dy, dz - 1.0);
        let d101 = grad_dot(self.perm(c + z + 1), dx - 1.0, dy, dz - 1.0);
        let d011 = grad_dot(self.perm(b + z + 1), dx, dy - 1.0, dz - 1.0);
        let d111 = grad_dot(self.perm(d + z + 1), dx - 1.0, dy - 1.0, dz - 1.0);
        let xa = smoothstep(dx);
        let ya = smoothstep(ody);
        let za = smoothstep(dz);
        lerp(za, lerp(ya, lerp(xa, d000, d100), lerp(xa, d010, d110)), lerp(ya, lerp(xa, d001, d101), lerp(xa, d011, d111)))
    }
}

#[derive(Clone)]
pub struct Layer {
    pub noise: Improved,
    pub smear: f64,
    pub freq: f64,
    pub amp: f64,
}
#[derive(Clone, Default)]
pub struct Stack {
    pub layers: Vec<Layer>,
    pub max: f64,
}
impl Stack {
    fn new(layers: Vec<Layer>) -> Self {
        let max = layers.iter().map(|l| l.amp.abs() * if l.smear != 0.0 { l.smear.abs() + 2.0 } else { 2.0 }).sum();
        Stack { layers, max }
    }
    #[inline]
    pub fn get(&self, x: f64, y: f64, z: f64) -> f64 {
        let mut v = 0.0;
        for l in &self.layers {
            v += l.amp * l.noise.sample(x * l.freq, y * l.freq, z * l.freq, l.smear);
        }
        v
    }
}

/// Noise parameters from `worldgen/noise/*.json` (26.x: base_amplitude, base_octave, octave_count, normalize).
#[derive(Clone)]
pub struct NoiseParams {
    pub base_amplitude: f64,
    pub base_octave: i32,
    pub octave_count: i32,
    pub normalize: u8, // 0 disabled, 1 enabled, 2 legacy
    pub mods: Vec<f64>,
    octaves: Vec<(i32, f64, f64)>, // index, frequency, amplitude
    factor: f64,
}
const INPUT_FACTOR: f64 = 1.0181268882175227;
const TARGET_DEV: f64 = 0.3333333333333333;
impl NoiseParams {
    pub fn from_json(v: &serde_json::Value) -> Self {
        let num = |k: &str, d: f64| v.get(k).and_then(|x| x.as_f64()).unwrap_or(d);
        let mut base_octave = num("base_octave", 0.0) as i32;
        let mut base_amplitude = num("base_amplitude", 1.0);
        let mut mods: Vec<f64> = v.get("amplitude_modifiers").and_then(|a| a.as_array()).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default();
        // older format: firstOctave + amplitudes
        if v.get("firstOctave").is_some() {
            base_octave = num("firstOctave", 0.0) as i32;
            mods = v.get("amplitudes").and_then(|a| a.as_array()).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default();
            base_amplitude = 1.0;
        }
        let octave_count = v.get("octave_count").and_then(|x| x.as_i64()).map(|x| x as i32).unwrap_or(if mods.is_empty() { 1 } else { mods.len() as i32 });
        let normalize = match v.get("normalize") {
            Some(serde_json::Value::Bool(b)) => if *b { 1 } else { 0 },
            Some(serde_json::Value::String(s)) => match s.trim_start_matches("minecraft:") { "disabled" => 0, "legacy" => 2, _ => 1 },
            _ => 1,
        };
        let mut p = NoiseParams { base_amplitude, base_octave, octave_count, normalize, mods, octaves: vec![], factor: 0.0 };
        p.build();
        p
    }
    fn modi(&self, i: i32) -> f64 {
        *self.mods.get(i as usize).unwrap_or(&1.0)
    }
    fn build(&mut self) {
        let mut freq = 2f64.powi(self.base_octave);
        let mut amp = self.base_amplitude;
        if self.normalize != 0 {
            amp *= 0.5f64.powi(-(self.octave_count - 1)) / (0.5f64.powi(-self.octave_count) - 1.0);
        }
        let mut oct = vec![];
        for i in 0..self.octave_count {
            let m = self.modi(i);
            if m != 0.0 {
                oct.push((self.base_octave + i, freq, amp * m));
            }
            freq *= 2.0;
            amp *= 0.5;
        }
        let mut target: f64 = oct.iter().map(|o| o.2.abs()).sum();
        let var: f64 = oct.iter().map(|o| (0.2702247831245211 * o.2.abs()).powi(2)).sum();
        let dev = var.sqrt();
        let mut factor = if dev == 0.0 { 0.0 } else { target * TARGET_DEV / (dev * std::f64::consts::SQRT_2) };
        if self.normalize == 2 && factor != 0.0 {
            let (mut lo, mut hi) = (i32::MAX, i32::MIN);
            for i in 0..self.octave_count {
                if self.modi(i) != 0.0 {
                    lo = lo.min(i);
                    hi = hi.max(i);
                }
            }
            let parity_dev = 0.1 * (1.0 + 1.0 / (hi - lo + 1) as f64);
            let pf = self.base_amplitude * 0.5 * TARGET_DEV / parity_dev;
            target *= pf / factor;
            factor = pf;
        }
        let _ = target;
        self.octaves = oct;
        self.factor = factor;
    }
    /// Instantiate from a positional random (`random.fromHashOf(noise id)` already applied by the caller).
    pub fn create(&self, r: &mut Rand) -> Stack {
        let first = r.fork_positional();
        let second = r.fork_positional();
        let mut layers = vec![];
        for &(idx, freq, amp) in &self.octaves {
            let name = format!("octave_{}", idx);
            let a = Improved::new(&mut first.from_hash(&name));
            let b = Improved::new(&mut second.from_hash(&name));
            let vf = self.factor * amp;
            layers.push(Layer { noise: a, smear: 0.0, freq, amp: vf });
            layers.push(Layer { noise: b, smear: 0.0, freq: freq * INPUT_FACTOR, amp: vf });
        }
        Stack::new(layers)
    }
    /// Legacy (Nether biome) construction from a java random: the game's old octave order and
    /// seeding, with the 26.x normalised amplitudes (which reproduce the old value factors).
    pub fn create_legacy(&self, r: &mut Rand) -> Stack {
        let amps: Vec<f64> = (0..self.octave_count.max(1)).map(|i| self.modi(i)).collect();
        let a = legacy_layers(r, self.base_octave, &amps);
        let b = legacy_layers(r, self.base_octave, &amps);
        let mut layers = vec![];
        for (set, mul) in [(a, 1.0), (b, INPUT_FACTOR)] {
            for (l, &(_, freq, amp)) in set.into_iter().zip(self.octaves.iter()) {
                layers.push(Layer { noise: l.noise, smear: 0.0, freq: freq * mul, amp: self.factor * amp });
            }
        }
        Stack::new(layers)
    }
}
fn legacy_layers(r: &mut Rand, first_octave: i32, amps: &[f64]) -> Vec<Layer> {
    let n = amps.len() as i32;
    let zero = -first_octave;
    let mut levels: Vec<Option<Improved>> = vec![None; n as usize];
    let z = Improved::new(r);
    if zero >= 0 && zero < n && amps[zero as usize] != 0.0 {
        levels[zero as usize] = Some(z);
    }
    let mut i = zero - 1;
    while i >= 0 {
        if i < n && amps[i as usize] != 0.0 {
            levels[i as usize] = Some(Improved::new(r));
        } else {
            r.consume(262);
        }
        i -= 1;
    }
    let mut f = 2f64.powi(-zero);
    let mut vf = 2f64.powi(n - 1) / (2f64.powi(n) - 1.0);
    let mut out = vec![];
    for lv in levels.into_iter() {
        if let Some(noise) = lv {
            out.push(Layer { noise, smear: 0.0, freq: f, amp: vf });
        }
        f *= 2.0;
        vf /= 2.0;
    }
    out
}

/// `old_blended_noise` (26.x: smeared perlin stacks)
#[derive(Clone)]
pub struct Blended {
    min_l: Stack,
    max_l: Stack,
    main: Stack,
    xz_mul: f64,
    y_mul: f64,
    xz_factor: f64,
    y_factor: f64,
}
impl Blended {
    pub fn new(r: &mut Rand, xz_scale: f64, y_scale: f64, xz_factor: f64, y_factor: f64, smear_mul: f64) -> Self {
        let xz_mul = 684.412 * xz_scale;
        let y_mul = 684.412 * y_scale;
        let limit_smear = y_mul * smear_mul;
        let main_smear = limit_smear / y_factor;
        let min_l = Self::make(r, -15, limit_smear, 0.99998474);
        let max_l = Self::make(r, -15, limit_smear, 0.99998474);
        let main = Self::make(r, -7, main_smear, 12.75);
        Blended { min_l, max_l, main, xz_mul, y_mul, xz_factor, y_factor }
    }
    fn make(r: &mut Rand, first: i32, smear: f64, value_factor: f64) -> Stack {
        let octaves = -first + 1;
        let mut f = 1.0;
        let mut vf = value_factor / (2f64.powi(octaves) - 1.0);
        let mut layers = vec![];
        for _ in (0..octaves).rev() {
            layers.push(Layer { noise: Improved::new(r), smear: smear * f, freq: f, amp: vf });
            f /= 2.0;
            vf *= 2.0;
        }
        Stack::new(layers)
    }
    pub fn sample(&self, x: f64, y: f64, z: f64) -> f64 {
        let xx = x * self.xz_mul;
        let yy = y * self.y_mul;
        let zz = z * self.xz_mul;
        let mut m = self.main.get(xx / self.xz_factor, yy / self.y_factor, zz / self.xz_factor);
        m = (m + 0.5).clamp(0.0, 1.0);
        if m == 0.0 {
            self.min_l.get(xx, yy, zz)
        } else if m == 1.0 {
            self.max_l.get(xx, yy, zz)
        } else {
            let a = self.min_l.get(xx, yy, zz) as f32;
            let b = self.max_l.get(xx, yy, zz) as f32;
            (a + (m as f32) * (b - a)) as f64
        }
    }
}

/// Simplex noise (End islands).
#[derive(Clone)]
pub struct Simplex {
    p: [u8; 256],
}
impl Simplex {
    pub fn new(r: &mut Rand) -> Self {
        let i = Improved::new(r);
        Simplex { p: i.p }
    }
    fn perm(&self, x: i32) -> i32 {
        self.p[(x & 255) as usize] as i32
    }
    fn corner(&self, g: i32, x: f64, y: f64, z: f64, base: f64) -> f64 {
        let mut t = base - x * x - y * y - z * z;
        if t < 0.0 {
            0.0
        } else {
            t *= t;
            t * t * grad_dot(g, x, y, z)
        }
    }
    pub fn get2d(&self, x: f64, y: f64) -> f64 {
        let f2 = 0.5 * (3f64.sqrt() - 1.0);
        let g2 = (3.0 - 3f64.sqrt()) / 6.0;
        let xin = x;
        let yin = y;
        let s = (xin + yin) * f2;
        let i = (xin + s).floor() as i32;
        let j = (yin + s).floor() as i32;
        let t = (i + j) as f64 * g2;
        let x0 = xin - (i as f64 - t);
        let y0 = yin - (j as f64 - t);
        let (i1, j1) = if x0 > y0 { (1, 0) } else { (0, 1) };
        let x1 = x0 - i1 as f64 + g2;
        let y1 = y0 - j1 as f64 + g2;
        let x2 = x0 - 1.0 + 2.0 * g2;
        let y2 = y0 - 1.0 + 2.0 * g2;
        let ii = i & 255;
        let jj = j & 255;
        let g0 = self.perm(ii + self.perm(jj)) % 12;
        let g1 = self.perm(ii + i1 + self.perm(jj + j1)) % 12;
        let gg = self.perm(ii + 1 + self.perm(jj + 1)) % 12;
        70.0 * (self.corner(g0, x0, y0, 0.0, 0.5) + self.corner(g1, x1, y1, 0.0, 0.5) + self.corner(gg, x2, y2, 0.0, 0.5))
    }
}

pub fn hashed(pos: &Positional, name: &str) -> Rand {
    pos.from_hash(name)
}
