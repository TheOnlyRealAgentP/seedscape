//! Density functions (`worldgen/density_function`, 26.x format) compiled into a node graph.
//! `interpolated` nodes keep a per-volume grid of cell corners; `cache` nodes remember the
//! last position. Ranges let `min`/`max` skip their right side when it can't matter.
use crate::noise::{Blended, NoiseParams, Simplex, Stack};
use crate::rng::{JavaRandom, Positional, Rand};
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Copy, PartialEq)]
pub enum Bin { Add, Sub, Mul, Div, Min, Max }
#[derive(Clone, Copy, PartialEq)]
pub enum Un { Abs, Square, Cube, Sqrt, HalfNeg, QuarterNeg, Squeeze, Recip, Negate, Log, Sign }

pub enum Node {
    Const(f64),
    Bin(Bin, usize, usize),
    Un(Un, usize),
    Clamp(usize, f64, f64),
    Noise { n: usize, xz: f64, y: f64, sx: usize, sy: usize, sz: usize },
    ShiftA(usize),
    ShiftB(usize),
    Shift(usize),
    Blended(usize),
    EndIslands,
    RangeChoice { i: usize, min: f64, max: f64, a: usize, b: usize },
    IntervalSelect { i: usize, thr: Vec<f64>, f: Vec<usize> },
    Spline(usize),
    Gradient { axis: u8, tiling: u8, from: i32, to: i32, fv: f64, tv: f64 },
    Lerp(usize, usize, usize),
    Round(u8, usize, usize),
    Pow(usize, usize),
    Dist([f64; 3], u8),
    Slice(u8, i32, usize),
    FindTop { d: usize, upper: usize, lower: i32, cell: i32 },
    Cache(usize, usize),
    Interp { i: usize, cxz: i32, cy: i32, slot: usize },
    Beard,
}

pub enum Spline {
    Const(f32),
    Multi { coord: usize, locs: Vec<f32>, vals: Vec<usize>, ders: Vec<f32> },
}

pub struct Graph {
    pub nodes: Vec<Node>,
    pub range: Vec<(f64, f64)>,
    pub dep_y: Vec<bool>,
    pub splines: Vec<Spline>,
    pub noises: Vec<Stack>,
    pub blended: Vec<Blended>,
    pub islands: Option<Simplex>,
    pub n_cache: usize,
    pub n_interp: usize,
    pub interp_cells: Vec<(i32, i32)>,
}

/// Mutable evaluation state (caches) for one graph.
pub struct State {
    cache: Vec<(i32, i32, i32, f64)>,
    grids: Vec<Grid>,
    pub beard: Option<Box<dyn Fn(i32, i32, i32) -> f64>>,
}
struct Grid {
    x0: i32,
    y0: i32,
    z0: i32,
    nx: i32,
    ny: i32,
    nz: i32,
    v: Vec<f64>,
    extra: HashMap<(i32, i32, i32), f64>,
}

const INF: (f64, f64) = (f64::NEG_INFINITY, f64::INFINITY);

pub struct Builder<'a> {
    pub dfs: &'a HashMap<String, Value>,
    pub noise_defs: &'a HashMap<String, NoiseParams>,
    pub pos: Positional,
    pub seed: i64,
    pub legacy: bool,
    ids: HashMap<String, usize>,
    noise_ids: HashMap<String, usize>,
    g: Graph,
    zero: usize,
}

fn ns(s: &str) -> String {
    if s.contains(':') { s.to_string() } else { format!("minecraft:{}", s) }
}

impl<'a> Builder<'a> {
    pub fn new(dfs: &'a HashMap<String, Value>, noise_defs: &'a HashMap<String, NoiseParams>, pos: Positional, seed: i64, legacy: bool) -> Self {
        let mut b = Builder {
            dfs, noise_defs, pos, seed, legacy, ids: HashMap::new(), noise_ids: HashMap::new(),
            g: Graph { nodes: vec![], range: vec![], dep_y: vec![], splines: vec![], noises: vec![], blended: vec![], islands: None, n_cache: 0, n_interp: 0, interp_cells: vec![] },
            zero: 0,
        };
        b.zero = b.push(Node::Const(0.0), (0.0, 0.0));
        b
    }
    fn push(&mut self, n: Node, r: (f64, f64)) -> usize {
        self.g.nodes.push(n);
        self.g.range.push(r);
        self.g.nodes.len() - 1
    }
    pub fn finish(mut self) -> Graph {
        // which nodes depend on y (caches of y-independent nodes are shared down a column)
        let n = self.g.nodes.len();
        let mut dep = vec![false; n];
        for i in 0..n {
            dep[i] = self.dep_y_of(i, &dep);
        }
        self.g.dep_y = dep;
        self.g
    }
    fn spline_dep(&self, s: usize, dep: &[bool]) -> bool {
        match &self.g.splines[s] {
            Spline::Const(_) => false,
            Spline::Multi { coord, vals, .. } => dep[*coord] || vals.iter().any(|v| self.spline_dep(*v, dep)),
        }
    }
    fn dep_y_of(&self, i: usize, dep: &[bool]) -> bool {
        match &self.g.nodes[i] {
            Node::Const(_) | Node::ShiftA(_) | Node::ShiftB(_) | Node::EndIslands | Node::Dist(..) => matches!(self.g.nodes[i], Node::Dist(..)),
            Node::Bin(_, a, b) => dep[*a] || dep[*b],
            Node::Un(_, a) | Node::Clamp(a, ..) | Node::Cache(a, _) => dep[*a],
            Node::Noise { y, sx, sy, sz, .. } => *y != 0.0 || dep[*sx] || dep[*sy] || dep[*sz],
            Node::Shift(_) | Node::Blended(_) | Node::Beard => true,
            Node::RangeChoice { i, a, b, .. } => dep[*i] || dep[*a] || dep[*b],
            Node::IntervalSelect { i, f, .. } => dep[*i] || f.iter().any(|x| dep[*x]),
            Node::Spline(s) => self.spline_dep(*s, dep),
            Node::Gradient { axis, .. } => *axis == 1,
            Node::Lerp(a, b, c) => dep[*a] || dep[*b] || dep[*c],
            Node::Round(_, a, b) | Node::Pow(a, b) => dep[*a] || dep[*b],
            Node::Slice(axis, _, a) => *axis != 1 && dep[*a],
            Node::FindTop { upper, .. } => dep[*upper],
            Node::Interp { i, cy, .. } => dep[*i] || *cy > 1,
        }
    }
    fn r(&self, i: usize) -> (f64, f64) {
        self.g.range[i]
    }
    pub fn noise(&mut self, id: &str) -> usize {
        let id = ns(id);
        if let Some(&i) = self.noise_ids.get(&id) {
            return i;
        }
        let st = match self.noise_defs.get(&id) {
            Some(p) => {
                let short = id.trim_start_matches("minecraft:").trim_start_matches("nether/");
                if self.legacy && (short == "temperature" || short == "vegetation") {
                    let off = if short == "temperature" { 0 } else { 1 };
                    p.create_legacy(&mut Rand::Java(JavaRandom::new(self.seed.wrapping_add(off))))
                } else {
                    p.create(&mut self.pos.from_hash(&id))
                }
            }
            None => Stack::default(),
        };
        self.g.noises.push(st);
        let i = self.g.noises.len() - 1;
        self.noise_ids.insert(id, i);
        i
    }
    fn noise_range(&self, n: usize) -> (f64, f64) {
        let m = self.g.noises[n].max;
        (-m, m)
    }
    /// Parse a density function (inline object, number, or registry id).
    pub fn df(&mut self, v: &Value) -> usize {
        match v {
            Value::Number(n) => {
                let x = n.as_f64().unwrap_or(0.0);
                self.push(Node::Const(x), (x, x))
            }
            Value::String(s) => {
                let id = ns(s);
                if let Some(&i) = self.ids.get(&id) {
                    return i;
                }
                let j = match self.dfs.get(&id) {
                    Some(j) => j.clone(),
                    None => return self.zero,
                };
                let i = self.df(&j);
                self.ids.insert(id, i);
                i
            }
            Value::Object(o) => self.obj(o),
            _ => self.zero,
        }
    }
    fn get<'b>(o: &'b serde_json::Map<String, Value>, keys: &[&str]) -> Option<&'b Value> {
        keys.iter().find_map(|k| o.get(*k))
    }
    fn sub(&mut self, o: &serde_json::Map<String, Value>, keys: &[&str]) -> usize {
        match Self::get(o, keys) {
            Some(v) => {
                let v = v.clone();
                self.df(&v)
            }
            None => self.zero,
        }
    }
    fn obj(&mut self, o: &serde_json::Map<String, Value>) -> usize {
        let t = o.get("type").and_then(|t| t.as_str()).unwrap_or("").trim_start_matches("minecraft:").to_string();
        let num = |k: &str, d: f64| o.get(k).and_then(|x| x.as_f64()).unwrap_or(d);
        match t.as_str() {
            "constant" => {
                let x = num("value", num("argument", 0.0));
                self.push(Node::Const(x), (x, x))
            }
            "blend_alpha" => self.push(Node::Const(1.0), (0.0, 1.0)),
            "blend_offset" => self.push(Node::Const(0.0), INF),
            "beardifier" => self.push(Node::Beard, INF),
            "blend_density" => self.sub(o, &["input", "argument"]),
            "old_blended_noise" => {
                let r = if self.legacy { Rand::Java(JavaRandom::new(self.seed)) } else { self.pos.from_hash("minecraft:terrain") };
                let mut r = r;
                let b = Blended::new(&mut r, num("xz_scale", 1.0), num("y_scale", 1.0), num("xz_factor", 80.0), num("y_factor", 160.0), num("smear_scale_multiplier", 8.0));
                self.g.blended.push(b);
                let bi = self.g.blended.len() - 1;
                self.push(Node::Blended(bi), INF)
            }
            "interpolated" => {
                let i = self.sub(o, &["input", "argument"]);
                let cxz = num("cell_size_xz", 4.0) as i32;
                let cy = num("cell_size_y", 4.0) as i32;
                let slot = self.g.n_interp;
                self.g.n_interp += 1;
                self.g.interp_cells.push((cxz.max(1), cy.max(1)));
                let r = self.r(i);
                self.push(Node::Interp { i, cxz: cxz.max(1), cy: cy.max(1), slot }, r)
            }
            "cache" | "flat_cache" | "cache_2d" | "cache_once" | "cache_all_in_cell" => {
                let i = self.sub(o, &["input", "argument"]);
                let slot = self.g.n_cache;
                self.g.n_cache += 1;
                let r = self.r(i);
                self.push(Node::Cache(i, slot), r)
            }
            "noise" | "shifted_noise" => {
                let id = o.get("noise").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let n = self.noise(&id);
                let sx = self.sub(o, &["shift_x"]);
                let sy = self.sub(o, &["shift_y"]);
                let sz = self.sub(o, &["shift_z"]);
                let r = self.noise_range(n);
                self.push(Node::Noise { n, xz: num("xz_scale", 1.0), y: num("y_scale", 1.0), sx, sy, sz }, r)
            }
            "shift_a" | "shift_b" | "shift" => {
                let id = Self::get(o, &["noise", "argument"]).and_then(|x| x.as_str()).unwrap_or("").to_string();
                let n = self.noise(&id);
                let (a, b) = self.noise_range(n);
                let node = match t.as_str() { "shift_a" => Node::ShiftA(n), "shift_b" => Node::ShiftB(n), _ => Node::Shift(n) };
                self.push(node, (a * 4.0, b * 4.0))
            }
            "end_islands" | "end_outer_islands" => {
                if self.g.islands.is_none() {
                    let mut r = Rand::Java(JavaRandom::new(self.seed));
                    r.consume(17292);
                    self.g.islands = Some(Simplex::new(&mut r));
                }
                self.push(Node::EndIslands, (-0.84375, 0.5625))
            }
            "find_top_surface" => {
                let d = self.sub(o, &["density"]);
                let upper = self.sub(o, &["upper_bound"]);
                let lower = num("lower_bound", 0.0) as i32;
                let cell = (num("cell_height", 1.0) as i32).max(1);
                let ur = self.r(upper);
                self.push(Node::FindTop { d, upper, lower, cell }, (lower as f64, ur.1.max(lower as f64)))
            }
            "range_choice" => {
                let i = self.sub(o, &["input"]);
                let a = self.sub(o, &["when_in_range"]);
                let b = self.sub(o, &["when_out_of_range"]);
                let (ra, rb) = (self.r(a), self.r(b));
                self.push(Node::RangeChoice { i, min: num("min_inclusive", 0.0), max: num("max_exclusive", 1.0), a, b }, (ra.0.min(rb.0), ra.1.max(rb.1)))
            }
            "clamp" => {
                let i = self.sub(o, &["input"]);
                let (mn, mx) = (num("min", 0.0), num("max", 1.0));
                let r = self.r(i);
                self.push(Node::Clamp(i, mn, mx), (r.0.clamp(mn, mx), r.1.clamp(mn, mx)))
            }
            "interval_select" => {
                let i = self.sub(o, &["input"]);
                let mut thr: Vec<f64> = o.get("thresholds").and_then(|a| a.as_array()).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default();
                let fv: Vec<Value> = o.get("functions").and_then(|a| a.as_array()).cloned().unwrap_or_default();
                let mut f: Vec<usize> = fv.iter().map(|v| self.df(v)).collect();
                if f.is_empty() {
                    f.push(self.zero);
                }
                let n = thr.len().min(f.len() - 1);
                thr.truncate(n);
                f.truncate(n + 1);
                let mut r = (f64::INFINITY, f64::NEG_INFINITY);
                for &x in &f {
                    let q = self.r(x);
                    r = (r.0.min(q.0), r.1.max(q.1));
                }
                self.push(Node::IntervalSelect { i, thr, f }, r)
            }
            "abs" | "square" | "cube" | "sqrt" | "half_negative" | "quarter_negative" | "squeeze" | "reciprocal" | "negate" | "log" | "sign" => {
                let i = self.sub(o, &["input", "argument"]);
                let u = match t.as_str() {
                    "abs" => Un::Abs, "square" => Un::Square, "cube" => Un::Cube, "sqrt" => Un::Sqrt, "half_negative" => Un::HalfNeg,
                    "quarter_negative" => Un::QuarterNeg, "squeeze" => Un::Squeeze, "reciprocal" => Un::Recip, "negate" => Un::Negate, "log" => Un::Log, _ => Un::Sign,
                };
                let (a, b) = self.r(i);
                let r = match u {
                    Un::Abs => if a >= 0.0 { (a, b) } else if b <= 0.0 { (-b, -a) } else { (0.0, a.abs().max(b.abs())) },
                    Un::Square => if a >= 0.0 { (a * a, b * b) } else if b <= 0.0 { (b * b, a * a) } else { (0.0, (a * a).max(b * b)) },
                    Un::Cube | Un::HalfNeg | Un::QuarterNeg | Un::Squeeze => (un(u, a), un(u, b)),
                    Un::Negate => (-b, -a),
                    Un::Sign => (-1.0, 1.0),
                    _ => INF,
                };
                let r = if r.0.is_nan() || r.1.is_nan() { INF } else { r };
                self.push(Node::Un(u, i), r)
            }
            "add" | "sub" | "mul" | "div" | "min" | "max" => {
                let a = self.sub(o, &["left", "argument1"]);
                let b = self.sub(o, &["right", "argument2"]);
                let op = match t.as_str() { "add" => Bin::Add, "sub" => Bin::Sub, "mul" => Bin::Mul, "div" => Bin::Div, "min" => Bin::Min, _ => Bin::Max };
                let (ra, rb) = (self.r(a), self.r(b));
                let r = match op {
                    Bin::Add => (ra.0 + rb.0, ra.1 + rb.1),
                    Bin::Sub => (ra.0 - rb.1, ra.1 - rb.0),
                    Bin::Mul => {
                        let c = [ra.0 * rb.0, ra.0 * rb.1, ra.1 * rb.0, ra.1 * rb.1];
                        if c.iter().any(|x| x.is_nan()) { INF } else { (c.iter().cloned().fold(f64::INFINITY, f64::min), c.iter().cloned().fold(f64::NEG_INFINITY, f64::max)) }
                    }
                    Bin::Div => INF,
                    Bin::Min => (ra.0.min(rb.0), ra.1.min(rb.1)),
                    Bin::Max => (ra.0.max(rb.0), ra.1.max(rb.1)),
                };
                let r = if r.0.is_nan() || r.1.is_nan() { INF } else { r };
                self.push(Node::Bin(op, a, b), r)
            }
            "spline" => {
                let sv = o.get("spline").cloned().unwrap_or(Value::Null);
                let s = self.spline(&sv);
                self.push(Node::Spline(s), INF)
            }
            "gradient" | "y_clamped_gradient" => {
                let axis = match o.get("axis").and_then(|x| x.as_str()).unwrap_or("y") { "x" => 0, "z" => 2, _ => 1 };
                let tiling = match o.get("tiling").and_then(|x| x.as_str()).unwrap_or("clamp_to_edge") { "repeat" => 1, "mirrored_repeat" => 2, _ => 0 };
                let (from, to, fv, tv) = if t == "y_clamped_gradient" {
                    (num("from_y", 0.0) as i32, num("to_y", 1.0) as i32, num("from_value", 0.0), num("to_value", 1.0))
                } else {
                    (num("from_coordinate", 0.0) as i32, num("to_coordinate", 1.0) as i32, num("from_value", 0.0), num("to_value", 1.0))
                };
                self.push(Node::Gradient { axis, tiling, from, to, fv, tv }, (fv.min(tv), fv.max(tv)))
            }
            "lerp" => {
                let a = self.sub(o, &["alpha"]);
                let f = self.sub(o, &["first"]);
                let s = self.sub(o, &["second"]);
                let (ra, rf, rs) = (self.r(a), self.r(f), self.r(s));
                let r = if ra.0 >= 0.0 && ra.1 <= 1.0 { (rf.0.min(rs.0), rf.1.max(rs.1)) } else { INF };
                self.push(Node::Lerp(a, f, s), r)
            }
            "floor" | "round" | "ceil" | "truncate" => {
                let i = self.sub(o, &["input"]);
                let m = self.sub(o, &["multiple"]);
                let k = match t.as_str() { "floor" => 0, "round" => 1, "ceil" => 2, _ => 3 };
                self.push(Node::Round(k, i, m), INF)
            }
            "pow" => {
                let b = self.sub(o, &["base"]);
                let e = self.sub(o, &["exponent"]);
                self.push(Node::Pow(b, e), INF)
            }
            "distance_to_point" => {
                let p: Vec<f64> = o.get("point").and_then(|a| a.as_array()).map(|a| a.iter().map(|x| x.as_f64().unwrap_or(0.0)).collect()).unwrap_or_default();
                let m = match o.get("metric").and_then(|x| x.as_str()).unwrap_or("euclidean") { "euclidean_squared" => 1, "manhattan" => 2, "chebyshev" => 3, _ => 0 };
                self.push(Node::Dist([*p.first().unwrap_or(&0.0), *p.get(1).unwrap_or(&0.0), *p.get(2).unwrap_or(&0.0)], m), (0.0, f64::INFINITY))
            }
            "slice" => {
                let axis = match o.get("axis").and_then(|x| x.as_str()).unwrap_or("y") { "x" => 0, "z" => 2, _ => 1 };
                let i = self.sub(o, &["input"]);
                let r = self.r(i);
                self.push(Node::Slice(axis, num("coordinate", 0.0) as i32, i), r)
            }
            _ => self.zero,
        }
    }
    fn spline(&mut self, v: &Value) -> usize {
        let s = match v {
            Value::Number(n) => Spline::Const(n.as_f64().unwrap_or(0.0) as f32),
            Value::Object(o) => {
                let cv = o.get("coordinate").cloned().unwrap_or(Value::Null);
                let coord = self.df(&cv);
                let pts: Vec<Value> = o.get("points").and_then(|a| a.as_array()).cloned().unwrap_or_default();
                if pts.is_empty() {
                    Spline::Const(0.0)
                } else {
                    let (mut locs, mut vals, mut ders) = (vec![], vec![], vec![]);
                    for p in &pts {
                        locs.push(p.get("location").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32);
                        ders.push(p.get("derivative").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32);
                        let pv = p.get("value").cloned().unwrap_or(Value::Null);
                        vals.push(self.spline(&pv));
                    }
                    Spline::Multi { coord, locs, vals, ders }
                }
            }
            _ => Spline::Const(0.0),
        };
        self.g.splines.push(s);
        self.g.splines.len() - 1
    }
}

#[inline]
fn un(u: Un, d: f64) -> f64 {
    match u {
        Un::Abs => d.abs(),
        Un::Square => d * d,
        Un::Cube => d * d * d,
        Un::HalfNeg => if d > 0.0 { d } else { d * 0.5 },
        Un::QuarterNeg => if d > 0.0 { d } else { d * 0.25 },
        Un::Squeeze => {
            let c = d.clamp(-1.0, 1.0);
            c / 2.0 - c * c * c / 24.0
        }
        Un::Recip => 1.0 / d,
        Un::Negate => -d,
        Un::Sqrt => d.sqrt(),
        Un::Log => d.ln(),
        Un::Sign => if d > 0.0 { 1.0 } else if d < 0.0 { -1.0 } else { 0.0 },
    }
}

impl Graph {
    pub fn new_state(&self) -> State {
        State {
            cache: vec![(i32::MIN, i32::MIN, i32::MIN, 0.0); self.n_cache],
            grids: (0..self.n_interp).map(|_| Grid { x0: 0, y0: 0, z0: 0, nx: 0, ny: 0, nz: 0, v: vec![], extra: HashMap::new() }).collect(),
            beard: None,
        }
    }
    /// Prepare corner grids for a block volume (inclusive bounds). Clears all caches.
    pub fn set_volume(&self, st: &mut State, x0: i32, y0: i32, z0: i32, x1: i32, y1: i32, z1: i32) {
        for c in st.cache.iter_mut() {
            c.0 = i32::MIN;
        }
        for (k, g) in st.grids.iter_mut().enumerate() {
            let (cxz, cy) = self.interp_cells[k];
            g.x0 = x0.div_euclid(cxz);
            g.z0 = z0.div_euclid(cxz);
            g.y0 = y0.div_euclid(cy);
            g.nx = x1.div_euclid(cxz) - g.x0 + 2;
            g.nz = z1.div_euclid(cxz) - g.z0 + 2;
            g.ny = y1.div_euclid(cy) - g.y0 + 2;
            let n = (g.nx * g.ny * g.nz) as usize;
            g.v.clear();
            g.v.resize(n, f64::NAN);
            if g.extra.len() > 20000 {
                g.extra.clear();
            }
        }
    }
    pub fn clear_extra(&self, st: &mut State) {
        for g in st.grids.iter_mut() {
            g.extra.clear();
        }
        for c in st.cache.iter_mut() {
            c.0 = i32::MIN;
        }
    }

    fn corner(&self, st: &mut State, slot: usize, input: usize, cx: i32, cy: i32, cz: i32, sxz: i32, sy: i32) -> f64 {
        let g = &st.grids[slot];
        let (ix, iy, iz) = (cx - g.x0, cy - g.y0, cz - g.z0);
        if ix >= 0 && iy >= 0 && iz >= 0 && ix < g.nx && iy < g.ny && iz < g.nz {
            let k = ((iy * g.nz + iz) * g.nx + ix) as usize;
            let v = g.v[k];
            if !v.is_nan() {
                return v;
            }
            let v = self.eval(st, input, cx * sxz, cy * sy, cz * sxz);
            st.grids[slot].v[k] = v;
            v
        } else {
            if let Some(&v) = g.extra.get(&(cx, cy, cz)) {
                return v;
            }
            let v = self.eval(st, input, cx * sxz, cy * sy, cz * sxz);
            st.grids[slot].extra.insert((cx, cy, cz), v);
            v
        }
    }

    pub fn eval(&self, st: &mut State, n: usize, x: i32, y: i32, z: i32) -> f64 {
        match &self.nodes[n] {
            Node::Const(v) => *v,
            Node::Bin(op, a, b) => {
                let va = self.eval(st, *a, x, y, z);
                match op {
                    Bin::Add => va + self.eval(st, *b, x, y, z),
                    Bin::Sub => va - self.eval(st, *b, x, y, z),
                    Bin::Mul => if va == 0.0 { 0.0 } else { va * self.eval(st, *b, x, y, z) },
                    Bin::Div => if va == 0.0 { 0.0 } else { va / self.eval(st, *b, x, y, z) },
                    Bin::Min => if va < self.range[*b].0 { va } else { va.min(self.eval(st, *b, x, y, z)) },
                    Bin::Max => if va > self.range[*b].1 { va } else { va.max(self.eval(st, *b, x, y, z)) },
                }
            }
            Node::Un(u, i) => un(*u, self.eval(st, *i, x, y, z)),
            Node::Clamp(i, a, b) => self.eval(st, *i, x, y, z).clamp(*a, *b),
            Node::Noise { n, xz, y: ys, sx, sy, sz } => {
                let px = x as f64 * xz + self.eval(st, *sx, x, y, z);
                let py = y as f64 * ys + self.eval(st, *sy, x, y, z);
                let pz = z as f64 * xz + self.eval(st, *sz, x, y, z);
                self.noises[*n].get(px, py, pz)
            }
            Node::ShiftA(n) => self.noises[*n].get(x as f64 * 0.25, 0.0, z as f64 * 0.25) * 4.0,
            Node::ShiftB(n) => self.noises[*n].get(z as f64 * 0.25, x as f64 * 0.25, 0.0) * 4.0,
            Node::Shift(n) => self.noises[*n].get(x as f64 * 0.25, y as f64 * 0.25, z as f64 * 0.25) * 4.0,
            Node::Blended(b) => self.blended[*b].sample(x as f64, y as f64, z as f64),
            Node::EndIslands => (self.island_height(x / 8, z / 8) - 8.0) / 128.0,
            Node::RangeChoice { i, min, max, a, b } => {
                let v = self.eval(st, *i, x, y, z);
                if *min <= v && v < *max { self.eval(st, *a, x, y, z) } else { self.eval(st, *b, x, y, z) }
            }
            Node::IntervalSelect { i, thr, f } => {
                let v = self.eval(st, *i, x, y, z);
                for (k, t) in thr.iter().enumerate() {
                    if v < *t {
                        return self.eval(st, f[k], x, y, z);
                    }
                }
                self.eval(st, f[f.len() - 1], x, y, z)
            }
            Node::Spline(s) => self.spline(st, *s, x, y, z) as f64,
            Node::Gradient { axis, tiling, from, to, fv, tv } => {
                let range = (*to - *from) as f64;
                let mut c = (match axis { 0 => x, 1 => y, _ => z } - *from) as f64;
                match tiling {
                    1 => c = ((c % range) + range) % range,
                    2 => {
                        let ti = (c / range).floor();
                        let lc = c - ti * range;
                        c = if (ti as i64) & 1 == 0 { lc } else { range - lc };
                    }
                    _ => {}
                }
                let t = c / range;
                if t < 0.0 { *fv } else if t > 1.0 { *tv } else { fv + t * (tv - fv) }
            }
            Node::Lerp(a, f, s) => {
                let t = self.eval(st, *a, x, y, z);
                if t == 0.0 {
                    self.eval(st, *f, x, y, z)
                } else if t == 1.0 {
                    self.eval(st, *s, x, y, z)
                } else {
                    let p = self.eval(st, *f, x, y, z) as f32;
                    let q = self.eval(st, *s, x, y, z) as f32;
                    (p + (t as f32) * (q - p)) as f64
                }
            }
            Node::Round(k, i, m) => {
                let a = self.eval(st, *i, x, y, z);
                let mm = self.eval(st, *m, x, y, z);
                if mm == 0.0 {
                    a
                } else {
                    let q = a / mm;
                    let r = match k { 0 => q.floor(), 1 => (q + 0.5).floor(), 2 => q.ceil(), _ => q.trunc() };
                    r * mm
                }
            }
            Node::Pow(b, e) => self.eval(st, *b, x, y, z).powf(self.eval(st, *e, x, y, z)),
            Node::Dist(p, m) => {
                let (dx, dy, dz) = (p[0] - x as f64, p[1] - y as f64, p[2] - z as f64);
                match m {
                    0 => (dx * dx + dy * dy + dz * dz).sqrt(),
                    1 => dx * dx + dy * dy + dz * dz,
                    2 => dx.abs() + dy.abs() + dz.abs(),
                    _ => dx.abs().max(dy.abs()).max(dz.abs()),
                }
            }
            Node::Slice(axis, c, i) => match axis {
                0 => self.eval(st, *i, *c, y, z),
                1 => self.eval(st, *i, x, *c, z),
                _ => self.eval(st, *i, x, y, *c),
            },
            Node::FindTop { d, upper, lower, cell } => {
                let ub = self.eval(st, *upper, x, y, z);
                let top = (ub / *cell as f64).floor() as i32 * cell;
                if top < *lower {
                    return *lower as f64;
                }
                let mut by = top;
                while by >= *lower {
                    if self.eval(st, *d, x, by, z) > 0.0 {
                        return by as f64;
                    }
                    by -= cell;
                }
                *lower as f64
            }
            Node::Cache(i, slot) => {
                let ky = if self.dep_y[n] { y } else { 0 };
                let c = st.cache[*slot];
                if c.0 == x && c.1 == ky && c.2 == z {
                    return c.3;
                }
                let v = self.eval(st, *i, x, y, z);
                st.cache[*slot] = (x, ky, z, v);
                v
            }
            Node::Interp { i, cxz, cy, slot } => {
                let (sxz, sy) = (*cxz, *cy);
                let (gx, gy, gz) = (x.div_euclid(sxz), y.div_euclid(sy), z.div_euclid(sxz));
                let fx = x.rem_euclid(sxz) as f64 / sxz as f64;
                let fy = y.rem_euclid(sy) as f64 / sy as f64;
                let fz = z.rem_euclid(sxz) as f64 / sxz as f64;
                let c000 = self.corner(st, *slot, *i, gx, gy, gz, sxz, sy);
                if fx == 0.0 && fy == 0.0 && fz == 0.0 {
                    return c000;
                }
                let c100 = self.corner(st, *slot, *i, gx + 1, gy, gz, sxz, sy);
                let c010 = self.corner(st, *slot, *i, gx, gy + 1, gz, sxz, sy);
                let c110 = self.corner(st, *slot, *i, gx + 1, gy + 1, gz, sxz, sy);
                let c001 = self.corner(st, *slot, *i, gx, gy, gz + 1, sxz, sy);
                let c101 = self.corner(st, *slot, *i, gx + 1, gy, gz + 1, sxz, sy);
                let c011 = self.corner(st, *slot, *i, gx, gy + 1, gz + 1, sxz, sy);
                let c111 = self.corner(st, *slot, *i, gx + 1, gy + 1, gz + 1, sxz, sy);
                use crate::noise::lerp;
                lerp(fz, lerp(fy, lerp(fx, c000, c100), lerp(fx, c010, c110)), lerp(fy, lerp(fx, c001, c101), lerp(fx, c011, c111)))
            }
            Node::Beard => match &st.beard { Some(f) => f(x, y, z), None => 0.0 },
        }
    }

    fn spline(&self, st: &mut State, s: usize, x: i32, y: i32, z: i32) -> f32 {
        match &self.splines[s] {
            Spline::Const(v) => *v,
            Spline::Multi { coord, locs, vals, ders } => {
                let f = self.eval(st, *coord, x, y, z) as f32;
                // first index whose location is > f, minus one
                let mut lo = 0usize;
                let mut n = locs.len();
                while n > 0 {
                    let h = n / 2;
                    if f < locs[lo + h] { n = h; } else { lo += h + 1; n -= h + 1; }
                }
                let i = lo as i32 - 1;
                let last = locs.len() - 1;
                if i < 0 {
                    let v = self.spline(st, vals[0], x, y, z);
                    return if ders[0] == 0.0 { v } else { v + ders[0] * (f - locs[0]) };
                }
                let i = i as usize;
                if i == last {
                    let v = self.spline(st, vals[last], x, y, z);
                    return if ders[last] == 0.0 { v } else { v + ders[last] * (f - locs[last]) };
                }
                let (g, h) = (locs[i], locs[i + 1]);
                let k = (f - g) / (h - g);
                let (l, m) = (ders[i], ders[i + 1]);
                let nv = self.spline(st, vals[i], x, y, z);
                let o = self.spline(st, vals[i + 1], x, y, z);
                let p = l * (h - g) - (o - nv);
                let q = -m * (h - g) + (o - nv);
                (nv + k * (o - nv)) + k * (1.0 - k) * (p + k * (q - p))
            }
        }
    }

    fn island_height(&self, x: i32, z: i32) -> f64 {
        let noise = match &self.islands { Some(n) => n, None => return 0.0 };
        let (x0, z0) = (x / 2, z / 2);
        let (x1, z1) = (x % 2, z % 2);
        let mut f = (100.0 - (((x as i64 * x as i64 + z as i64 * z as i64) as f32).sqrt()) * 8.0).clamp(-100.0, 80.0);
        for i in -12..=12 {
            for j in -12..=12 {
                let (x2, z2) = ((x0 + i) as i64, (z0 + j) as i64);
                if x2 * x2 + z2 * z2 <= 4096 || noise.get2d(x2 as f64, z2 as f64) >= -0.9f32 as f64 {
                    continue;
                }
                let f1 = ((x2.abs() as f32 * 3439.0 + z2.abs() as f32 * 147.0) % 13.0) + 9.0;
                let (x3, z3) = ((x1 - i * 2) as f32, (z1 - j * 2) as f32);
                let f2 = 100.0 - (x3 * x3 + z3 * z3).sqrt() * f1;
                f = f.max(f2.clamp(-100.0, 80.0));
            }
        }
        f as f64
    }
}
