//! Block models: the game's blockstates + model JSON baked into quads (0..1 block space, atlas UVs).
use crate::blocks::Registry;
use crate::data::Data;
use serde_json::Value;
use std::collections::HashMap;

pub const DIRS: [&str; 6] = ["down", "up", "north", "south", "west", "east"];
pub const DV: [[i32; 3]; 6] = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const SHADE: [f32; 6] = [0.5, 1.0, 0.8, 0.8, 0.6, 0.6];

#[derive(Clone)]
pub struct Quad {
    pub p: [f32; 12],
    pub uv: [f32; 8],
    pub cull: i8,
    pub dir: u8,
    pub tint: u32, // 0 none, 1 grass, 2 foliage, 3 water, else 0xRRGGBB | 1<<24
    pub layer: u8,
    pub ao: bool,
    pub shade: f32,
}
#[derive(Clone, Default)]
pub struct Baked {
    pub quads: Vec<Quad>,
    pub occl: bool,
    pub empty: bool,
    pub self_cull: bool,
}

struct Resolved {
    elements: Vec<Value>,
    textures: HashMap<String, String>,
    ao: bool,
}

pub struct Models {
    resolved: HashMap<String, Resolved>,
    pub baked: Vec<Option<Baked>>,
}

fn corners(d: usize, a: [f32; 3], b: [f32; 3]) -> [[f32; 3]; 4] {
    let ([x1, y1, z1], [x2, y2, z2]) = (a, b);
    match d {
        0 => [[x1, y1, z2], [x1, y1, z1], [x2, y1, z1], [x2, y1, z2]],
        1 => [[x1, y2, z1], [x1, y2, z2], [x2, y2, z2], [x2, y2, z1]],
        2 => [[x2, y2, z1], [x2, y1, z1], [x1, y1, z1], [x1, y2, z1]],
        3 => [[x1, y2, z2], [x1, y1, z2], [x2, y1, z2], [x2, y2, z2]],
        4 => [[x1, y2, z1], [x1, y1, z1], [x1, y1, z2], [x1, y2, z2]],
        _ => [[x2, y2, z2], [x2, y1, z2], [x2, y1, z1], [x2, y2, z1]],
    }
}
fn default_uv(d: usize, a: [f32; 3], b: [f32; 3]) -> [f32; 4] {
    let ([x1, y1, z1], [x2, y2, z2]) = (a, b);
    match d {
        0 => [x1, 16. - z2, x2, 16. - z1],
        1 => [x1, z1, x2, z2],
        2 => [16. - x2, 16. - y2, 16. - x1, 16. - y1],
        3 => [x1, 16. - y2, x2, 16. - y1],
        4 => [z1, 16. - y2, z2, 16. - y1],
        _ => [16. - z2, 16. - y2, 16. - z1, 16. - y1],
    }
}
fn rot_x(p: [f32; 3]) -> [f32; 3] { [p[0], p[2], 16. - p[1]] }
fn rot_y(p: [f32; 3]) -> [f32; 3] { [16. - p[2], p[1], p[0]] }
fn rot_xv(v: [i32; 3]) -> [i32; 3] { [v[0], v[2], -v[1]] }
fn rot_yv(v: [i32; 3]) -> [i32; 3] { [-v[2], v[1], v[0]] }
fn dir_of(v: [i32; 3]) -> usize {
    if v[1] < 0 { 0 } else if v[1] > 0 { 1 } else if v[2] < 0 { 2 } else if v[2] > 0 { 3 } else if v[0] < 0 { 4 } else { 5 }
}
fn arr3(v: Option<&Value>, d: f32) -> [f32; 3] {
    let a = v.and_then(|x| x.as_array());
    let g = |i: usize| a.and_then(|a| a.get(i)).and_then(|x| x.as_f64()).map(|x| x as f32).unwrap_or(d);
    [g(0), g(1), g(2)]
}

fn tint_for(name: &str) -> u32 {
    let n = name.trim_start_matches("minecraft:");
    match n {
        "oak_leaves" | "jungle_leaves" | "acacia_leaves" | "dark_oak_leaves" | "mangrove_leaves" | "vine" => 2,
        "birch_leaves" => 0x80a755 | 1 << 24,
        "spruce_leaves" => 0x619961 | 1 << 24,
        "lily_pad" => 0x208030 | 1 << 24,
        "water_cauldron" | "water" => 3,
        "redstone_wire" => 0xb01010 | 1 << 24,
        _ if n.ends_with("_stem") => 0x9bb83a | 1 << 24,
        _ => 1,
    }
}

fn stand_in(n: &str) -> Option<Value> {
    let bx = |from: [i32; 3], to: [i32; 3], tex: &dyn Fn(&str) -> String| -> Value {
        let mut faces = serde_json::Map::new();
        for d in DIRS {
            faces.insert(d.into(), serde_json::json!({ "texture": tex(d) }));
        }
        serde_json::json!({ "elements": [ { "from": from, "to": to, "faces": faces } ] })
    };
    let n = n.trim_start_matches("minecraft:");
    if n == "chest" || n == "trapped_chest" {
        return Some(bx([1, 0, 1], [15, 14, 15], &|_| "minecraft:block/oak_planks".into()));
    }
    if n == "ender_chest" {
        return Some(bx([1, 0, 1], [15, 14, 15], &|_| "minecraft:block/obsidian".into()));
    }
    if let Some(c) = n.strip_suffix("_bed") {
        let c = c.to_string();
        return Some(bx([0, 0, 0], [16, 9, 16], &move |d| if d == "down" { "minecraft:block/oak_planks".into() } else { format!("minecraft:block/{}_wool", c) }));
    }
    if n == "decorated_pot" {
        return Some(bx([1, 0, 1], [15, 16, 15], &|_| "minecraft:block/terracotta".into()));
    }
    if n.ends_with("shulker_box") {
        let c = n.strip_suffix("_shulker_box").unwrap_or("purple").to_string();
        return Some(bx([0, 0, 0], [16, 16, 16], &move |_| format!("minecraft:block/{}_concrete", c)));
    }
    None
}

fn rotate_el(p: [f32; 3], r: &Value) -> [f32; 3] {
    let o = arr3(r.get("origin"), 8.0);
    let a = (r.get("angle").and_then(|x| x.as_f64()).unwrap_or(0.0) as f32).to_radians();
    let (c, s) = (a.cos(), a.sin());
    let sc = if r.get("rescale").and_then(|x| x.as_bool()).unwrap_or(false) { 1.0 / a.abs().cos() } else { 1.0 };
    let (mut x, mut y, mut z) = (p[0] - o[0], p[1] - o[1], p[2] - o[2]);
    match r.get("axis").and_then(|x| x.as_str()).unwrap_or("y") {
        "y" => { let nx = x * c + z * s; let nz = -x * s + z * c; x = nx * sc; z = nz * sc; }
        "x" => { let ny = y * c - z * s; let nz = y * s + z * c; y = ny * sc; z = nz * sc; }
        _ => { let nx = x * c - y * s; let ny = x * s + y * c; x = nx * sc; y = ny * sc; }
    }
    [x + o[0], y + o[1], z + o[2]]
}

impl Models {
    pub fn new() -> Self {
        Models { resolved: HashMap::new(), baked: vec![] }
    }
    fn slot(d: &Data, tex: Option<&str>) -> u16 {
        match tex {
            None => 0,
            Some(t) => {
                let n = t.trim_start_matches("minecraft:");
                let n = n.strip_prefix("block/").unwrap_or(n);
                *d.tex.get(n).unwrap_or(&0)
            }
        }
    }
    fn resolve(&mut self, d: &Data, id: &str) -> &Resolved {
        let id = id.trim_start_matches("minecraft:").to_string();
        if !self.resolved.contains_key(&id) {
            let mut chain = vec![];
            let mut cur = Some(id.clone());
            let mut guard = 0;
            while let Some(c) = cur {
                if guard > 12 {
                    break;
                }
                guard += 1;
                let c = c.trim_start_matches("minecraft:").to_string();
                match d.models.get(&c) {
                    Some(m) => {
                        cur = m.get("parent").and_then(|x| x.as_str()).map(|s| s.to_string());
                        chain.push(m.clone());
                    }
                    None => break,
                }
            }
            let mut textures = HashMap::new();
            let mut elements = vec![];
            let mut ao = true;
            for m in chain.iter().rev() {
                if let Some(t) = m.get("textures").and_then(|x| x.as_object()) {
                    for (k, v) in t {
                        if let Some(s) = v.as_str() {
                            textures.insert(k.clone(), s.to_string());
                        } else if let Some(s) = v.get("sprite").and_then(|x| x.as_str()) {
                            textures.insert(k.clone(), s.to_string());
                        }
                    }
                }
                if let Some(e) = m.get("elements").and_then(|x| x.as_array()) {
                    elements = e.clone();
                }
                if m.get("ambientocclusion").and_then(|x| x.as_bool()) == Some(false) {
                    ao = false;
                }
            }
            self.resolved.insert(id.clone(), Resolved { elements, textures, ao });
        }
        &self.resolved[&id]
    }
    fn variants(d: &Data, name: &str, props: &[(String, String)]) -> Vec<Value> {
        let short = name.trim_start_matches("minecraft:");
        let bs = match d.blockstates.get(short) { Some(b) => b, None => return vec![] };
        let get = |k: &str| props.iter().find(|(a, _)| a == k).map(|(_, b)| b.as_str()).unwrap_or("");
        let pick = |v: &Value| -> Value { if let Some(a) = v.as_array() { a.first().cloned().unwrap_or(Value::Null) } else { v.clone() } };
        if let Some(vs) = bs.get("variants").and_then(|x| x.as_object()) {
            for (k, v) in vs {
                if k.is_empty() || k.split(',').all(|kv| { let mut it = kv.splitn(2, '='); let a = it.next().unwrap_or(""); let b = it.next().unwrap_or(""); get(a) == b }) {
                    return vec![pick(v)];
                }
            }
            return vs.values().next().map(|v| vec![pick(v)]).unwrap_or_default();
        }
        if let Some(mp) = bs.get("multipart").and_then(|x| x.as_array()) {
            fn when(w: &Value, get: &dyn Fn(&str) -> String) -> bool {
                if let Some(a) = w.get("OR").and_then(|x| x.as_array()) {
                    return a.iter().any(|c| when(c, get));
                }
                if let Some(a) = w.get("AND").and_then(|x| x.as_array()) {
                    return a.iter().all(|c| when(c, get));
                }
                w.as_object().map(|o| o.iter().all(|(k, v)| {
                    let want = match v { Value::String(s) => s.clone(), other => other.to_string() };
                    let have = get(k);
                    want.split('|').any(|x| x == have)
                })).unwrap_or(true)
            }
            let getter = |k: &str| get(k).to_string();
            let mut out = vec![];
            for part in mp {
                let ok = match part.get("when") { Some(w) => when(w, &getter), None => true };
                if ok {
                    if let Some(a) = part.get("apply") {
                        out.push(pick(a));
                    }
                }
            }
            return out;
        }
        vec![]
    }

    pub fn get(&mut self, d: &Data, reg: &Registry, id: u16) -> &Baked {
        let i = id as usize;
        if self.baked.len() <= i {
            self.baked.resize(i + 1, None);
        }
        if self.baked[i].is_none() {
            let st = &reg.states[i];
            let b = self.bake(d, &st.name, &st.props);
            self.baked[i] = Some(b);
        }
        self.baked[i].as_ref().unwrap()
    }

    fn bake(&mut self, d: &Data, name: &str, props: &[(String, String)]) -> Baked {
        let mut quads = vec![];
        let mut occl = false;
        let tint = tint_for(name);
        let parts: Vec<(Value, Option<Value>)> = match stand_in(name) {
            Some(m) => vec![(Value::Null, Some(m))],
            None => Self::variants(d, name, props).into_iter().map(|v| (v, None)).collect(),
        };
        let cell = d.cell.max(16) as f32;
        let pad = d.pad as f32;
        let (cols, w, h) = (d.cols.max(1), d.cols as f32 * cell, d.rows as f32 * cell);
        for (v, stand) in parts {
            let (elements, textures, ao) = match &stand {
                Some(m) => (m.get("elements").and_then(|x| x.as_array()).cloned().unwrap_or_default(), HashMap::new(), true),
                None => {
                    let mid = v.get("model").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let r = self.resolve(d, &mid);
                    (r.elements.clone(), r.textures.clone(), r.ao)
                }
            };
            let rx = ((v.get("x").and_then(|x| x.as_i64()).unwrap_or(0) / 90) & 3) as usize;
            let ry = ((v.get("y").and_then(|x| x.as_i64()).unwrap_or(0) / 90) & 3) as usize;
            let uvlock = v.get("uvlock").and_then(|x| x.as_bool()).unwrap_or(false);
            for el in &elements {
                let from = arr3(el.get("from"), 0.0);
                let to = arr3(el.get("to"), 16.0);
                let rot = el.get("rotation");
                let full = from.iter().all(|x| *x <= 0.0) && to.iter().all(|x| *x >= 16.0) && rot.is_none();
                let mut opaque = 0;
                let faces = match el.get("faces").and_then(|x| x.as_object()) { Some(f) => f, None => continue };
                for dd in 0..6 {
                    let f = match faces.get(DIRS[dd]) { Some(f) => f, None => continue };
                    let mut tref = f.get("texture").and_then(|x| x.as_str()).map(|s| s.to_string());
                    for _ in 0..10 {
                        match &tref {
                            Some(t) if t.starts_with('#') => tref = textures.get(&t[1..]).cloned(),
                            _ => break,
                        }
                    }
                    let slot = Self::slot(d, tref.as_deref().filter(|t| !t.starts_with('#')));
                    let layer = *d.alpha.get(slot as usize).unwrap_or(&0);
                    let mut pts = corners(dd, from, to);
                    if let Some(r) = rot {
                        for p in pts.iter_mut() {
                            *p = rotate_el(*p, r);
                        }
                    }
                    let mut n = DV[dd];
                    let mut cull: i8 = f.get("cullface").and_then(|x| x.as_str()).map(|c| { let c = if c == "bottom" { "down" } else { c }; DIRS.iter().position(|x| *x == c).map(|p| p as i8).unwrap_or(-1) }).unwrap_or(-1);
                    let mut cv = if cull >= 0 { Some(DV[cull as usize]) } else { None };
                    for _ in 0..rx {
                        for p in pts.iter_mut() { *p = rot_x(*p); }
                        n = rot_xv(n);
                        cv = cv.map(rot_xv);
                    }
                    for _ in 0..ry {
                        for p in pts.iter_mut() { *p = rot_y(*p); }
                        n = rot_yv(n);
                        cv = cv.map(rot_yv);
                    }
                    let dir = dir_of(n);
                    if let Some(c) = cv {
                        cull = dir_of(c) as i8;
                    }
                    let mut uv: [f32; 4] = match f.get("uv").and_then(|x| x.as_array()) {
                        Some(a) if a.len() >= 4 => [0, 1, 2, 3].map(|i| a[i].as_f64().unwrap_or(0.0) as f32),
                        _ => default_uv(dd, from, to),
                    };
                    let mut frot = ((f.get("rotation").and_then(|x| x.as_i64()).unwrap_or(0) / 90) & 3) as usize;
                    if uvlock && (rx != 0 || ry != 0) {
                        let lo = [0, 1, 2].map(|k| pts.iter().map(|p| p[k]).fold(f32::INFINITY, f32::min));
                        let hi = [0, 1, 2].map(|k| pts.iter().map(|p| p[k]).fold(f32::NEG_INFINITY, f32::max));
                        uv = default_uv(dir, lo, hi);
                        frot = 0;
                        pts = corners(dir, lo, hi);
                    }
                    let c = [[uv[0], uv[1]], [uv[0], uv[3]], [uv[2], uv[3]], [uv[2], uv[1]]];
                    let (col, row) = ((slot as u32 % cols) as f32, (slot as u32 / cols) as f32);
                    let mut q = Quad { p: [0.0; 12], uv: [0.0; 8], cull, dir: dir as u8, tint: if f.get("tintindex").is_some() { tint } else { 0 }, layer, ao: false, shade: if el.get("shade").and_then(|x| x.as_bool()) == Some(false) { 1.0 } else { SHADE[dir] } };
                    for j in 0..4 {
                        q.p[j * 3] = pts[j][0] / 16.0;
                        q.p[j * 3 + 1] = pts[j][1] / 16.0;
                        q.p[j * 3 + 2] = pts[j][2] / 16.0;
                        let cc = c[(j + frot) & 3];
                        q.uv[j * 2] = (col * cell + pad + cc[0].clamp(0.02, 15.98)) / w;
                        q.uv[j * 2 + 1] = (row * cell + pad + cc[1].clamp(0.02, 15.98)) / h;
                    }
                    let coord = match dir >> 1 { 0 => 1, 1 => 2, _ => 0 };
                    let plane = if dir == 0 || dir == 2 || dir == 4 { 0.0 } else { 1.0 };
                    q.ao = ao && rot.is_none() && (0..4).all(|j| (q.p[j * 3 + coord] - plane).abs() < 1e-4);
                    quads.push(q);
                    if full && layer == 0 {
                        opaque += 1;
                    }
                }
                if full && opaque == 6 {
                    occl = true;
                }
            }
        }
        let short = name.trim_start_matches("minecraft:");
        let self_cull = short.contains("glass") || short == "ice" || short == "packed_ice" || short == "blue_ice" || short == "slime_block" || short == "honey_block";
        Baked { empty: quads.is_empty(), quads, occl, self_cull }
    }
}
