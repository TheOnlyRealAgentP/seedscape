//! Material rules (26.x `material_rule` / `material_condition`; formerly surface rules).
use crate::blocks::{ns, Registry};
use crate::density::{Builder, Graph, State};
use crate::noise::Stack;
use crate::rng::Positional;
use serde_json::Value;
use std::collections::HashMap;

pub enum Cond {
    True,
    False,
    Biome(Vec<bool>),
    Noise { n: usize, min: f64, max: f64, is3d: bool },
    VGrad { rand: Positional, t: i32, f: i32 },
    YAbove { y: i32, mul: i32, add: bool },
    Water { off: i32, mul: i32, add: bool },
    Steep,
    Hole,
    AbovePrelim,
    StoneDepth { off: i32, add: bool, range: i32, ceiling: bool },
    Not(Box<Cond>),
}
pub enum Rule {
    Nop,
    Block(u16),
    Seq(Vec<Rule>),
    Cond(Cond, Box<Rule>),
    Bands,
    Ore { density: usize, gap: usize, richness: usize, filler: u16, ore: u16, raw: u16, chance: f32 },
}

pub struct MatCtx<'a> {
    pub rules: &'a HashMap<String, Value>,
    pub conds: &'a HashMap<String, Value>,
    pub biome_tags: &'a HashMap<String, Value>,
    pub min_y: i32,
    pub height: i32,
    pub sea: i32,
}

pub struct Materials {
    pub rule: Rule,
    pub noises: Vec<Stack>,
    noise_ids: HashMap<String, usize>,
    pub surface: usize,
    pub secondary: usize,
    pub band_off: usize,
    pub bands: Vec<u16>,
    pub ore_rand: Positional,
    pub base: Positional,
    pub pillar: [usize; 3],
}

fn biome_set(ctx: &MatCtx, v: &Value, out: &mut Vec<bool>, depth: u32) {
    let add = |name: &str, out: &mut Vec<bool>| {
        let id = crate::biome::id_of(name);
        if id >= 0 && (id as usize) < out.len() {
            out[id as usize] = true;
        }
    };
    match v {
        Value::String(s) if s.starts_with('#') => {
            if depth > 8 {
                return;
            }
            if let Some(t) = ctx.biome_tags.get(&ns(&s[1..])) {
                if let Some(vals) = t.get("values").and_then(|x| x.as_array()) {
                    for e in vals {
                        let e = if let Some(id) = e.get("id") { id.clone() } else { e.clone() };
                        biome_set(ctx, &e, out, depth + 1);
                    }
                }
            }
        }
        Value::String(s) => add(s, out),
        Value::Array(a) => {
            for e in a {
                biome_set(ctx, e, out, depth);
            }
        }
        _ => {}
    }
}

impl Materials {
    pub fn build(ctx: &MatCtx, root: &Value, b: &mut Builder, reg: &mut Registry, pos: Positional) -> Materials {
        let mut m = Materials {
            rule: Rule::Nop, noises: vec![], noise_ids: HashMap::new(), surface: 0, secondary: 0, band_off: 0, bands: vec![],
            ore_rand: pos.from_hash("minecraft:ore").fork_positional(), base: pos, pillar: [0; 3],
        };
        m.surface = m.noise(b, "minecraft:surface");
        m.secondary = m.noise(b, "minecraft:surface_secondary");
        m.band_off = m.noise(b, "minecraft:clay_bands_offset");
        m.pillar = [m.noise(b, "minecraft:badlands_surface"), m.noise(b, "minecraft:badlands_pillar"), m.noise(b, "minecraft:badlands_pillar_roof")];
        m.bands = gen_bands(reg, pos);
        m.rule = m.rule(ctx, root, b, reg, 0);
        m
    }
    fn noise(&mut self, b: &mut Builder, id: &str) -> usize {
        let id = ns(id);
        if let Some(&i) = self.noise_ids.get(&id) {
            return i;
        }
        let gi = b.noise(&id);
        // share the instance with the density graph by index into the builder's list
        self.noise_ids.insert(id, gi);
        gi
    }
    fn rule(&mut self, ctx: &MatCtx, v: &Value, b: &mut Builder, reg: &mut Registry, depth: u32) -> Rule {
        if depth > 64 {
            return Rule::Nop;
        }
        match v {
            Value::String(s) => match ctx.rules.get(&ns(s)) {
                Some(j) => {
                    let j = j.clone();
                    self.rule(ctx, &j, b, reg, depth + 1)
                }
                None => Rule::Nop,
            },
            Value::Object(o) => {
                let t = o.get("type").and_then(|x| x.as_str()).unwrap_or("").trim_start_matches("minecraft:");
                match t {
                    "block" => Rule::Block(reg.from_json(o.get("result_state").unwrap_or(&Value::Null))),
                    "sequence" => Rule::Seq(o.get("sequence").and_then(|x| x.as_array()).map(|a| a.iter().map(|e| self.rule(ctx, e, b, reg, depth + 1)).collect()).unwrap_or_default()),
                    "condition" => {
                        let c = self.cond(ctx, o.get("if_true").unwrap_or(&Value::Null), b, depth + 1);
                        let r = self.rule(ctx, o.get("then_run").unwrap_or(&Value::Null), b, reg, depth + 1);
                        Rule::Cond(c, Box::new(r))
                    }
                    "bandlands" => Rule::Bands,
                    "ore_vein" => {
                        let mut df = |k: &str| b.df(o.get(k).unwrap_or(&Value::Null));
                        let density = df("density");
                        let gap = df("filler_gap");
                        let richness = df("richness");
                        Rule::Ore {
                            density, gap, richness,
                            filler: reg.from_json(o.get("filler_block").unwrap_or(&Value::Null)),
                            ore: reg.from_json(o.get("ore_block").unwrap_or(&Value::Null)),
                            raw: reg.from_json(o.get("raw_ore_block").unwrap_or(&Value::Null)),
                            chance: o.get("raw_ore_chance").and_then(|x| x.as_f64()).unwrap_or(0.02) as f32,
                        }
                    }
                    _ => Rule::Nop,
                }
            }
            _ => Rule::Nop,
        }
    }
    fn cond(&mut self, ctx: &MatCtx, v: &Value, b: &mut Builder, depth: u32) -> Cond {
        if depth > 64 {
            return Cond::False;
        }
        let anchor = |a: Option<&Value>| -> i32 {
            let a = match a { Some(a) => a, None => return 0 };
            let n = |k: &str| a.get(k).and_then(|x| x.as_f64()).map(|x| x as i32);
            if let Some(v) = n("absolute") { v } else if let Some(v) = n("above_bottom") { ctx.min_y + v } else if let Some(v) = n("below_top") { ctx.min_y + ctx.height - 1 - v } else if let Some(v) = n("relative_to_sea_level") { ctx.sea + v } else { 0 }
        };
        match v {
            Value::String(s) => match ctx.conds.get(&ns(s)) {
                Some(j) => {
                    let j = j.clone();
                    self.cond(ctx, &j, b, depth + 1)
                }
                None => Cond::False,
            },
            Value::Object(o) => {
                let t = o.get("type").and_then(|x| x.as_str()).unwrap_or("").trim_start_matches("minecraft:");
                let i = |k: &str, d: i32| o.get(k).and_then(|x| x.as_f64()).map(|x| x as i32).unwrap_or(d);
                let bo = |k: &str| o.get(k).and_then(|x| x.as_bool()).unwrap_or(false);
                match t {
                    "biome" => {
                        let mut set = vec![false; 256];
                        biome_set(ctx, o.get("biome_is").unwrap_or(&Value::Null), &mut set, 0);
                        Cond::Biome(set)
                    }
                    "noise_threshold" => {
                        let id = o.get("noise").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        let n = self.noise(b, &id);
                        Cond::Noise { n, min: o.get("min_threshold").and_then(|x| x.as_f64()).unwrap_or(0.0), max: o.get("max_threshold").and_then(|x| x.as_f64()).unwrap_or(0.0), is3d: bo("is_3d") }
                    }
                    "vertical_gradient" => {
                        let name = o.get("random_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        Cond::VGrad { rand: self.base.from_hash(&ns(&name)).fork_positional(), t: anchor(o.get("true_at_and_below")), f: anchor(o.get("false_at_and_above")) }
                    }
                    "y_above" => Cond::YAbove { y: anchor(o.get("anchor")), mul: i("surface_depth_multiplier", 0), add: bo("add_stone_depth") },
                    "water" => Cond::Water { off: i("offset", 0), mul: i("surface_depth_multiplier", 0), add: bo("add_stone_depth") },
                    "steep" => Cond::Steep,
                    "hole" => Cond::Hole,
                    "above_preliminary_surface" => Cond::AbovePrelim,
                    "stone_depth" => Cond::StoneDepth { off: i("offset", 0), add: bo("add_surface_depth"), range: i("secondary_depth_range", 0), ceiling: o.get("surface_type").and_then(|x| x.as_str()) == Some("ceiling") },
                    "not" => Cond::Not(Box::new(self.cond(ctx, o.get("invert").unwrap_or(&Value::Null), b, depth + 1))),
                    _ => Cond::False,
                }
            }
            _ => Cond::False,
        }
    }
}

fn gen_bands(reg: &mut Registry, pos: Positional) -> Vec<u16> {
    let mut r = pos.from_hash("minecraft:clay_bands");
    let t = reg.get("minecraft:terracotta", &[]);
    let orange = reg.get("minecraft:orange_terracotta", &[]);
    let yellow = reg.get("minecraft:yellow_terracotta", &[]);
    let brown = reg.get("minecraft:brown_terracotta", &[]);
    let red = reg.get("minecraft:red_terracotta", &[]);
    let white = reg.get("minecraft:white_terracotta", &[]);
    let lgray = reg.get("minecraft:light_gray_terracotta", &[]);
    let mut b = vec![t; 192];
    let mut i = 0usize;
    while i < b.len() {
        i += r.next_int_bound(5) as usize + 1;
        if i >= b.len() {
            break;
        }
        b[i] = orange;
        i += 1;
    }
    let bands = |min: i32, s: u16, r: &mut crate::rng::Rand, b: &mut Vec<u16>| {
        let n = r.between(6, 15);
        for _ in 0..n {
            let k = min + r.next_int_bound(3);
            let l = r.next_int_bound(b.len() as i32);
            let mut m = 0;
            while (l + m) < b.len() as i32 && m < k {
                b[(l + m) as usize] = s;
                m += 1;
            }
        }
    };
    bands(1, yellow, &mut r, &mut b);
    bands(2, brown, &mut r, &mut b);
    bands(1, red, &mut r, &mut b);
    let n = r.between(9, 15);
    let mut j = 0;
    let mut k = 0usize;
    while j < n && k < b.len() {
        b[k] = white;
        if k >= 2 && r.next_bool() {
            b[k - 1] = lgray;
        }
        if k + 1 < b.len() && r.next_bool() {
            b[k + 1] = lgray;
        }
        j += 1;
        k += r.next_int_bound(16) as usize + 4;
    }
    b
}

/// Per-column / per-block evaluation context for material rules.
pub struct Ctx<'a> {
    pub g: &'a Graph,
    pub m: &'a Materials,
    pub x: i32,
    pub z: i32,
    pub y: i32,
    pub surface_depth: i32,
    pub stone_above: i32,
    pub stone_below: i32,
    pub water: i32,
    pub secondary: Option<f64>,
    pub min_surface: Option<i32>,
    pub chunk_surface: usize,
    pub biome: Option<i32>,
    pub steep: bool,
    pub noise2d: Vec<(usize, f64)>,
}

impl<'a> Ctx<'a> {
    fn secondary(&mut self) -> f64 {
        if let Some(v) = self.secondary {
            return v;
        }
        let v = self.g.noises[self.m.secondary].get(self.x as f64, 0.0, self.z as f64);
        self.secondary = Some(v);
        v
    }
    fn min_surface(&mut self, st: &mut State) -> i32 {
        if let Some(v) = self.min_surface {
            return v;
        }
        let p = self.g.eval(st, self.chunk_surface, self.x, 0, self.z);
        let v = p.floor() as i32 + self.surface_depth - 8;
        self.min_surface = Some(v);
        v
    }
    fn cond<B: FnMut(&mut State, i32, i32, i32) -> i32>(&mut self, st: &mut State, c: &Cond, biome: &mut B) -> bool {
        match c {
            Cond::True => true,
            Cond::False => false,
            Cond::Biome(set) => {
                let b = match self.biome { Some(b) => b, None => { let b = biome(st, self.x, self.y, self.z); self.biome = Some(b); b } };
                b >= 0 && set.get(b as usize).copied().unwrap_or(false)
            }
            Cond::Noise { n, min, max, is3d } => {
                let v = if *is3d {
                    self.g.noises[*n].get(self.x as f64, self.y as f64, self.z as f64)
                } else if let Some(&(_, v)) = self.noise2d.iter().find(|(k, _)| k == n) {
                    v
                } else {
                    let v = self.g.noises[*n].get(self.x as f64, 0.0, self.z as f64);
                    self.noise2d.push((*n, v));
                    v
                };
                *min <= v && v <= *max
            }
            Cond::VGrad { rand, t, f } => {
                if self.y <= *t {
                    return true;
                }
                if self.y >= *f {
                    return false;
                }
                let p = 1.0 + (self.y - t) as f64 / (f - t) as f64 * (0.0 - 1.0);
                (rand.at(self.x, self.y, self.z).next_float() as f64) < p
            }
            Cond::YAbove { y, mul, add } => self.y + if *add { self.stone_above } else { 0 } >= y + self.surface_depth * mul,
            Cond::Water { off, mul, add } => {
                self.water == i32::MIN || self.y + if *add { self.stone_above } else { 0 } >= self.water + off + self.surface_depth * mul
            }
            Cond::Steep => self.steep,
            Cond::Hole => self.surface_depth <= 0,
            Cond::AbovePrelim => self.y >= self.min_surface(st),
            Cond::StoneDepth { off, add, range, ceiling } => {
                let s = if *ceiling { self.stone_below } else { self.stone_above };
                let j = if *add { self.surface_depth } else { 0 };
                let k = if *range == 0 { 0 } else { ((self.secondary() + 1.0) / 2.0 * *range as f64) as i32 };
                s <= 1 + off + j + k
            }
            Cond::Not(c) => !self.cond(st, c, biome),
        }
    }
    pub fn apply<B: FnMut(&mut State, i32, i32, i32) -> i32>(&mut self, st: &mut State, r: &Rule, biome: &mut B) -> Option<u16> {
        match r {
            Rule::Nop => None,
            Rule::Block(b) => Some(*b),
            Rule::Seq(v) => {
                for x in v {
                    if let Some(b) = self.apply(st, x, biome) {
                        return Some(b);
                    }
                }
                None
            }
            Rule::Cond(c, then) => if self.cond(st, c, biome) { self.apply(st, then, biome) } else { None },
            Rule::Bands => {
                let off = (self.g.noises[self.m.band_off].get(self.x as f64, 0.0, self.z as f64) * 4.0 + 0.5).floor() as i32;
                let n = self.m.bands.len() as i32;
                Some(self.m.bands[(self.y + off + n).rem_euclid(n) as usize])
            }
            Rule::Ore { density, gap, richness, filler, ore, raw, chance } => {
                let d = self.g.eval(st, *density, self.x, self.y, self.z);
                if d <= 0.0 {
                    return None;
                }
                let mut rnd = self.m.ore_rand.at(self.x, self.y, self.z);
                if rnd.next_float() as f64 > d {
                    return None;
                }
                let rich = self.g.eval(st, *richness, self.x, self.y, self.z);
                if (rnd.next_float() as f64) < rich && self.g.eval(st, *gap, self.x, self.y, self.z) < 0.0 {
                    Some(if rnd.next_float() < *chance { *raw } else { *ore })
                } else {
                    Some(*filler)
                }
            }
        }
    }
}

/// Surface depth for a column (int, as in the game).
pub fn surface_depth(g: &Graph, m: &Materials, x: i32, z: i32) -> i32 {
    let d = g.noises[m.surface].get(x as f64, 0.0, z as f64);
    (d * 2.75 + 3.0 + m.base.at(x, 0, z).next_double() * 0.25) as i32
}
