//! Jigsaw structures from the game's templates: an independent port of the game's jigsaw
//! assembly (JigsawPlacement) and template processors.
use crate::blocks::{ns, Registry, AIR};
use crate::data::Data;
use crate::rng::{pos_seed, JavaRandom, Positional, Rand};
use crate::world::World;
use serde_json::{json, Value};
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

// ---------------- NBT ----------------
#[derive(Clone, Debug)]
pub enum Nbt {
    Num(f64),
    Str(String),
    List(Vec<Nbt>),
    Comp(Vec<(String, Nbt)>),
    Bytes,
}
impl Nbt {
    pub fn get(&self, k: &str) -> Option<&Nbt> {
        if let Nbt::Comp(v) = self { v.iter().find(|(a, _)| a == k).map(|(_, b)| b) } else { None }
    }
    pub fn num(&self) -> Option<f64> {
        if let Nbt::Num(n) = self { Some(*n) } else { None }
    }
    pub fn str(&self) -> Option<&str> {
        if let Nbt::Str(s) = self { Some(s) } else { None }
    }
    pub fn list(&self) -> &[Nbt] {
        if let Nbt::List(v) = self { v } else { &[] }
    }
}
struct NbtReader<'a> {
    b: &'a [u8],
    p: usize,
}
impl<'a> NbtReader<'a> {
    fn u8(&mut self) -> u8 { let v = self.b[self.p]; self.p += 1; v }
    fn i16(&mut self) -> i16 { let v = i16::from_be_bytes([self.b[self.p], self.b[self.p + 1]]); self.p += 2; v }
    fn i32(&mut self) -> i32 { let v = i32::from_be_bytes(self.b[self.p..self.p + 4].try_into().unwrap()); self.p += 4; v }
    fn i64(&mut self) -> i64 { let v = i64::from_be_bytes(self.b[self.p..self.p + 8].try_into().unwrap()); self.p += 8; v }
    fn s(&mut self) -> String {
        let n = self.i16() as u16 as usize;
        let s = String::from_utf8_lossy(&self.b[self.p..self.p + n]).into_owned();
        self.p += n;
        s
    }
    fn val(&mut self, t: u8) -> Nbt {
        match t {
            1 => Nbt::Num(self.u8() as i8 as f64),
            2 => Nbt::Num(self.i16() as f64),
            3 => Nbt::Num(self.i32() as f64),
            4 => Nbt::Num(self.i64() as f64),
            5 => { let v = f32::from_bits(self.i32() as u32); Nbt::Num(v as f64) }
            6 => { let v = f64::from_bits(self.i64() as u64); Nbt::Num(v) }
            7 => { let n = self.i32().max(0) as usize; self.p += n; Nbt::Bytes }
            8 => Nbt::Str(self.s()),
            9 => {
                let et = self.u8();
                let n = self.i32().max(0) as usize;
                Nbt::List((0..n).map(|_| self.val(et)).collect())
            }
            10 => {
                let mut v = vec![];
                loop {
                    let ct = self.u8();
                    if ct == 0 { break; }
                    let k = self.s();
                    v.push((k, self.val(ct)));
                }
                Nbt::Comp(v)
            }
            11 => { let n = self.i32().max(0) as usize; Nbt::List((0..n).map(|_| Nbt::Num(self.i32() as f64)).collect()) }
            12 => { let n = self.i32().max(0) as usize; Nbt::List((0..n).map(|_| Nbt::Num(self.i64() as f64)).collect()) }
            _ => Nbt::Bytes,
        }
    }
}
pub fn read_nbt(bytes: &[u8]) -> Option<Nbt> {
    let raw;
    let b: &[u8] = if bytes.len() > 2 && bytes[0] == 0x1f && bytes[1] == 0x8b {
        // gzip: skip header, inflate the deflate stream
        let mut p = 10;
        let flg = bytes[3];
        if flg & 4 != 0 { let xl = u16::from_le_bytes([bytes[p], bytes[p + 1]]) as usize; p += 2 + xl; }
        if flg & 8 != 0 { while p < bytes.len() && bytes[p] != 0 { p += 1; } p += 1; }
        if flg & 16 != 0 { while p < bytes.len() && bytes[p] != 0 { p += 1; } p += 1; }
        if flg & 2 != 0 { p += 2; }
        raw = miniz_oxide::inflate::decompress_to_vec(&bytes[p..]).ok()?;
        &raw
    } else {
        bytes
    };
    let mut r = NbtReader { b, p: 0 };
    let t = r.u8();
    r.s();
    Some(r.val(t))
}

// ---------------- templates ----------------
#[derive(Clone)]
pub struct Jig {
    pub pos: [i32; 3],
    pub front: u8, // index into DIRNAMES
    pub top: u8,
    pub name: String,
    pub target: String,
    pub pool: String,
    pub final_state: String,
    pub rollable: bool,
    pub sel: i32,
    pub place: i32,
}
pub struct Template {
    pub size: [i32; 3],
    pub palette: Vec<u16>,
    pub blocks: Vec<[i32; 5]>, // x, y, z, palette index, nbt index (-1)
    pub finals: Vec<String>,   // jigsaw final states by nbt index
    pub jigsaws: Vec<Jig>,
}
const DIRNAMES: [&str; 6] = ["north", "east", "south", "west", "up", "down"];
fn dir_idx(s: &str) -> u8 { DIRNAMES.iter().position(|d| *d == s).unwrap_or(0) as u8 }
fn rot_dir(d: u8, r: i32) -> u8 { if d < 4 { ((d as i32 + r) & 3) as u8 } else { d } }
fn opp(d: u8) -> u8 { match d { 0 => 2, 1 => 3, 2 => 0, 3 => 1, 4 => 5, _ => 4 } }
fn step(d: u8) -> [i32; 3] { match d { 0 => [0, 0, -1], 1 => [1, 0, 0], 2 => [0, 0, 1], 3 => [-1, 0, 0], 4 => [0, 1, 0], _ => [0, -1, 0] } }

pub fn tf(p: [i32; 3], r: i32) -> [i32; 3] {
    let [x, y, z] = p;
    match r & 3 { 0 => [x, y, z], 1 => [-z, y, x], 2 => [-x, y, -z], _ => [z, y, -x] }
}
fn add(a: [i32; 3], b: [i32; 3]) -> [i32; 3] { [a[0] + b[0], a[1] + b[1], a[2] + b[2]] }
type BB = [i32; 6];
fn inside(bb: &BB, p: [i32; 3]) -> bool { p[0] >= bb[0] && p[0] <= bb[3] && p[1] >= bb[1] && p[1] <= bb[4] && p[2] >= bb[2] && p[2] <= bb[5] }
fn bb_from(a: [i32; 3], b: [i32; 3]) -> BB { [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2]), a[0].max(b[0]), a[1].max(b[1]), a[2].max(b[2])] }
fn mv(bb: &BB, dy: i32) -> BB { [bb[0], bb[1] + dy, bb[2], bb[3], bb[4] + dy, bb[5]] }

#[derive(Clone)]
enum El {
    Single { legacy: bool, loc: String, proc: Value, rigid: bool },
    List { rigid: bool, els: Vec<El> },
    Feature { rigid: bool },
    Empty,
}
impl El {
    fn rigid(&self) -> bool {
        match self { El::Single { rigid, .. } | El::List { rigid, .. } | El::Feature { rigid } => *rigid, El::Empty => true }
    }
}
struct Pool {
    id: String,
    templates: Vec<El>,
    fallback: String,
    missing: bool,
}

pub struct Structures {
    templates: HashMap<String, Option<Rc<Template>>>,
    pools: HashMap<String, Rc<Pool>>,
    max_size: HashMap<String, i32>,
    tags: HashMap<String, HashSet<String>>,
}

fn element(v: &Value, proj: Option<&str>) -> El {
    let t = v.get("element_type").and_then(|x| x.as_str()).unwrap_or("").trim_start_matches("minecraft:");
    let p = v.get("projection").and_then(|x| x.as_str()).or(proj).unwrap_or("rigid");
    let rigid = p == "rigid";
    match t {
        "single_pool_element" | "legacy_single_pool_element" => El::Single {
            legacy: t.starts_with("legacy"),
            loc: ns(v.get("location").and_then(|x| x.as_str()).unwrap_or("")),
            proc: v.get("processors").cloned().unwrap_or(Value::Null),
            rigid,
        },
        "list_pool_element" => El::List { rigid, els: v.get("elements").and_then(|x| x.as_array()).map(|a| a.iter().map(|e| element(e, Some(p))).collect()).unwrap_or_default() },
        "feature_pool_element" => El::Feature { rigid },
        _ => El::Empty,
    }
}

#[derive(Clone)]
struct Piece {
    el: El,
    pos: [i32; 3],
    rot: i32,
    bb: BB,
    gd: i32,
}
struct Shape {
    outer: BB, // [x0, y0, z0, x1, y1, z1) half-open
    holes: Vec<BB>,
}
fn fits(sh: &Shape, bb: &BB) -> bool {
    let o = &sh.outer;
    if bb[0] < o[0] || bb[1] < o[1] || bb[2] < o[2] || bb[3] + 1 > o[3] || bb[4] + 1 > o[4] || bb[5] + 1 > o[5] {
        return false;
    }
    !sh.holes.iter().any(|h| bb[0] <= h[3] && bb[3] >= h[0] && bb[1] <= h[4] && bb[4] >= h[1] && bb[2] <= h[5] && bb[5] >= h[2])
}

fn shuffle<T>(v: &mut [T], r: &mut Rand) {
    let mut i = v.len();
    while i > 1 {
        let j = r.next_int_bound(i as i32) as usize;
        v.swap(j, i - 1);
        i -= 1;
    }
}

impl Structures {
    pub fn new() -> Self {
        Structures { templates: HashMap::new(), pools: HashMap::new(), max_size: HashMap::new(), tags: HashMap::new() }
    }

    pub fn template(&mut self, d: &Data, reg: &mut Registry, id: &str) -> Option<Rc<Template>> {
        let id = ns(id);
        if let Some(t) = self.templates.get(&id) {
            return t.clone();
        }
        let path = format!("data/minecraft/structure/{}.nbt", id.trim_start_matches("minecraft:"));
        let t = d.nbt.get(&path).and_then(|b| read_nbt(b)).map(|root| {
            let pal_n = match root.get("palette") { Some(p) => p.list().to_vec(), None => root.get("palettes").map(|p| p.list().first().map(|x| x.list().to_vec()).unwrap_or_default()).unwrap_or_default() };
            let palette: Vec<u16> = pal_n.iter().map(|e| {
                let name = e.get("Name").or_else(|| e.get("id")).and_then(|x| x.str()).unwrap_or("minecraft:air").to_string();
                let props: Vec<(String, String)> = match e.get("Properties").or_else(|| e.get("properties")) {
                    Some(Nbt::Comp(v)) => v.iter().map(|(k, v)| (k.clone(), v.str().unwrap_or("").to_string())).collect(),
                    _ => vec![],
                };
                reg.get(&name, &props)
            }).collect();
            let sz = root.get("size").map(|s| s.list().iter().map(|x| x.num().unwrap_or(1.0) as i32).collect::<Vec<_>>()).unwrap_or(vec![1, 1, 1]);
            let mut blocks = vec![];
            let mut finals = vec![];
            let mut jigsaws = vec![];
            for b in root.get("blocks").map(|b| b.list()).unwrap_or(&[]) {
                let p: Vec<i32> = b.get("pos").map(|p| p.list().iter().map(|x| x.num().unwrap_or(0.0) as i32).collect()).unwrap_or(vec![0, 0, 0]);
                let si = b.get("state").and_then(|x| x.num()).unwrap_or(0.0) as i32;
                let mut ni = -1;
                if let (Some(nbt), Some(&sid)) = (b.get("nbt"), palette.get(si as usize)) {
                    if reg.name(sid) == "minecraft:jigsaw" {
                        let st = reg.states[sid as usize].clone();
                        let orient = st.prop("orientation").unwrap_or("north_up").to_string();
                        let mut it = orient.splitn(2, '_');
                        let front = dir_idx(it.next().unwrap_or("north"));
                        let top = dir_idx(it.next().unwrap_or("up"));
                        let s = |k: &str, dv: &str| nbt.get(k).and_then(|x| x.str()).unwrap_or(dv).to_string();
                        let fs = s("final_state", "minecraft:air");
                        finals.push(fs.clone());
                        ni = finals.len() as i32 - 1;
                        let joint = nbt.get("joint").and_then(|x| x.str()).map(|j| j == "rollable").unwrap_or(front >= 4);
                        jigsaws.push(Jig {
                            pos: [p[0], p[1], p[2]], front, top, name: ns(&s("name", "minecraft:empty")), target: ns(&s("target", "minecraft:empty")),
                            pool: ns(&s("pool", "minecraft:empty")), final_state: fs, rollable: joint,
                            sel: nbt.get("selection_priority").and_then(|x| x.num()).unwrap_or(0.0) as i32,
                            place: nbt.get("placement_priority").and_then(|x| x.num()).unwrap_or(0.0) as i32,
                        });
                    }
                }
                blocks.push([p[0], p[1], p[2], si, ni]);
            }
            jigsaws.sort_by(|a, b| (a.pos[1], a.pos[0], a.pos[2]).cmp(&(b.pos[1], b.pos[0], b.pos[2])));
            Rc::new(Template { size: [sz[0], sz[1], sz[2]], palette, blocks, finals, jigsaws })
        });
        self.templates.insert(id, t.clone());
        t
    }

    fn pool(&mut self, d: &Data, id: &str) -> Rc<Pool> {
        let id = ns(id);
        if let Some(p) = self.pools.get(&id) {
            return p.clone();
        }
        let p = match d.pools.get(&id) {
            None => Pool { id: id.clone(), templates: vec![], fallback: "minecraft:empty".into(), missing: id != "minecraft:empty" },
            Some(j) => {
                let mut templates = vec![];
                for e in j.get("elements").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
                    let el = element(e.get("element").unwrap_or(&Value::Null), None);
                    for _ in 0..e.get("weight").and_then(|x| x.as_i64()).unwrap_or(1) {
                        templates.push(el.clone());
                    }
                }
                Pool { id: id.clone(), templates, fallback: ns(j.get("fallback").and_then(|x| x.as_str()).unwrap_or("minecraft:empty")), missing: false }
            }
        };
        let p = Rc::new(p);
        self.pools.insert(id, p.clone());
        p
    }

    fn el_box(&mut self, d: &Data, reg: &mut Registry, el: &El, pos: [i32; 3], r: i32) -> BB {
        match el {
            El::Single { loc, .. } => match self.template(d, reg, loc) {
                Some(t) => bb_from(pos, add(tf([t.size[0] - 1, t.size[1] - 1, t.size[2] - 1], r), pos)),
                None => [pos[0], pos[1], pos[2], pos[0], pos[1], pos[2]],
            },
            El::List { els, .. } => {
                let mut bb: Option<BB> = None;
                for e in els {
                    let b = self.el_box(d, reg, e, pos, r);
                    bb = Some(match bb { None => b, Some(a) => [a[0].min(b[0]), a[1].min(b[1]), a[2].min(b[2]), a[3].max(b[3]), a[4].max(b[4]), a[5].max(b[5])] });
                }
                bb.unwrap_or([pos[0], pos[1], pos[2], pos[0], pos[1], pos[2]])
            }
            _ => [pos[0], pos[1], pos[2], pos[0], pos[1], pos[2]],
        }
    }
    fn jigsaws(&mut self, d: &Data, reg: &mut Registry, el: &El, pos: [i32; 3], r: i32, rnd: &mut Rand) -> Vec<Jig> {
        match el {
            El::Single { loc, .. } => {
                let t = match self.template(d, reg, loc) { Some(t) => t, None => return vec![] };
                let mut list: Vec<Jig> = t.jigsaws.iter().map(|j| Jig { pos: add(tf(j.pos, r), pos), front: rot_dir(j.front, r), top: rot_dir(j.top, r), ..j.clone() }).collect();
                shuffle(&mut list, rnd);
                list.sort_by(|a, b| b.sel.cmp(&a.sel));
                list
            }
            El::List { els, .. } => match els.first() { Some(e) => { let e = e.clone(); self.jigsaws(d, reg, &e, pos, r, rnd) } None => vec![] },
            El::Feature { .. } => vec![Jig { pos, front: 5, top: 2, name: "minecraft:bottom".into(), target: "minecraft:empty".into(), pool: "minecraft:empty".into(), final_state: "minecraft:air".into(), rollable: true, sel: 0, place: 0 }],
            El::Empty => vec![],
        }
    }
    fn pool_max(&mut self, d: &Data, reg: &mut Registry, id: &str) -> i32 {
        if let Some(&m) = self.max_size.get(id) {
            return m;
        }
        let p = self.pool(d, id);
        let mut m = 0;
        for el in &p.templates {
            if !matches!(el, El::Empty) {
                let b = self.el_box(d, reg, el, [0, 0, 0], 0);
                m = m.max(b[4] - b[1] + 1);
            }
        }
        self.max_size.insert(id.to_string(), m);
        m
    }

    pub fn biome_tag(&mut self, d: &Data, id: &str) -> HashSet<String> {
        self.tag(d, "biome", id)
    }
    fn tag(&mut self, d: &Data, kind: &str, id: &str) -> HashSet<String> {
        let key = format!("{}|{}", kind, ns(id));
        if let Some(s) = self.tags.get(&key) {
            return s.clone();
        }
        self.tags.insert(key.clone(), HashSet::new());
        let src = if kind == "biome" { &d.biome_tags } else { &d.block_tags };
        let mut out = HashSet::new();
        if let Some(j) = src.get(&ns(id)) {
            for v in j.get("values").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
                let s = v.as_str().map(|s| s.to_string()).or_else(|| v.get("id").and_then(|x| x.as_str()).map(|s| s.to_string())).unwrap_or_default();
                if let Some(t) = s.strip_prefix('#') {
                    for x in self.tag(d, kind, t) {
                        out.insert(x);
                    }
                } else {
                    out.insert(ns(&s));
                }
            }
        }
        self.tags.insert(key, out.clone());
        out
    }

    /// Assemble one jigsaw structure start at chunk (cx, cz). Returns the JSON layout or None.
    pub fn assemble(&mut self, d: &Data, reg: &mut Registry, w: &mut World, struct_id: &str, cx: i32, cz: i32, lenient: bool) -> Option<Value> {
        let st = d.structures.get(&ns(struct_id))?.clone();
        if st.get("type").and_then(|x| x.as_str()).map(|t| t.trim_start_matches("minecraft:")) != Some("jigsaw") {
            return None;
        }
        let mut rnd = Rand::Java(JavaRandom::large_feature(w.seed, cx, cz));
        let y0 = height_provider(st.get("start_height").unwrap_or(&Value::Null), &mut rnd, w.min_y, w.height);
        let start_pos = [cx << 4, y0, cz << 4];
        let aliases = alias_lookup(st.get("pool_aliases").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]), start_pos, w.seed);
        let al = |id: &str| -> String { aliases.get(&ns(id)).cloned().unwrap_or_else(|| ns(id)) };
        let rot = rnd.next_int_bound(4);
        let sp = self.pool(d, &al(st.get("start_pool").and_then(|x| x.as_str()).unwrap_or("")));
        if sp.templates.is_empty() {
            return None;
        }
        let start_el = sp.templates[rnd.next_int_bound(sp.templates.len() as i32) as usize].clone();
        if matches!(start_el, El::Empty) {
            return None;
        }
        let mut anchor = start_pos;
        if let Some(name) = st.get("start_jigsaw_name").and_then(|x| x.as_str()) {
            let want = ns(name);
            let j = self.jigsaws(d, reg, &start_el, start_pos, rot, &mut rnd).into_iter().find(|q| q.name == want)?;
            anchor = j.pos;
        }
        let off = [anchor[0] - start_pos[0], anchor[1] - start_pos[1], anchor[2] - start_pos[2]];
        let p2 = [start_pos[0] - off[0], start_pos[1] - off[1], start_pos[2] - off[2]];
        let bb = self.el_box(d, reg, &start_el, p2, rot);
        let ci = (bb[3] + bb[0]) / 2;
        let cj = (bb[5] + bb[2]) / 2;
        let k = if st.get("project_start_to_heightmap").is_some() { start_pos[1] + w.base_height(ci, cj, false) } else { p2[1] };
        let dy = k - (bb[1] + 1);
        let start = Piece { el: start_el, pos: [p2[0], p2[1] + dy, p2[2]], rot, bb: mv(&bb, dy), gd: 1 };
        let m = k + off[1];
        // biome at the structure's centre must allow it
        let biomes = st.get("biomes").cloned().unwrap_or(Value::Null);
        let allowed: HashSet<String> = match &biomes {
            Value::String(s) if s.starts_with('#') => self.biome_tag(d, &s[1..]),
            Value::String(s) => [ns(s)].into_iter().collect(),
            Value::Array(a) => a.iter().filter_map(|x| x.as_str()).map(ns).collect(),
            _ => HashSet::new(),
        };
        let cb = w.quart_biome(ci >> 2, m >> 2, cj >> 2);
        let biome_ok = allowed.contains(&format!("minecraft:{}", crate::biome::name_of(cb)));
        if !biome_ok && !lenient {
            return None;
        }
        let max_depth = st.get("size").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
        let max_dist = st.get("max_distance_from_center").and_then(|x| x.as_i64()).unwrap_or(80) as i32;
        let (pt, pb) = match st.get("dimension_padding") {
            Some(Value::Number(n)) => (n.as_i64().unwrap_or(0) as i32, n.as_i64().unwrap_or(0) as i32),
            Some(o) => (o.get("top").and_then(|x| x.as_i64()).unwrap_or(0) as i32, o.get("bottom").and_then(|x| x.as_i64()).unwrap_or(0) as i32),
            None => (0, 0),
        };
        let expansion = st.get("use_expansion_hack").and_then(|x| x.as_bool()).unwrap_or(false);
        let mut pieces: Vec<Piece> = vec![start.clone()];
        if max_depth > 0 {
            let outer = [ci - max_dist, (m - max_dist).max(w.min_y + pb), cj - max_dist, ci + max_dist + 1, (m + max_dist + 1).min(w.min_y + w.height - pt), cj + max_dist + 1];
            let mut shapes: Vec<Shape> = vec![Shape { outer, holes: vec![start.bb] }];
            let mut queue: std::collections::BTreeMap<i32, std::collections::VecDeque<(usize, usize, i32)>> = Default::default();
            let mut work: Vec<(usize, usize, i32)> = vec![(0, 0, 0)];
            let mut guard = 0;
            while let Some((pi, free_si, depth)) = work.pop().or_else(|| {
                let mut best = None;
                for (p, q) in queue.iter_mut().rev() {
                    if let Some(it) = q.pop_front() { best = Some(it); let _ = p; break; }
                }
                best
            }) {
                guard += 1;
                if guard > 6000 {
                    break;
                }
                let piece = pieces[pi].clone();
                let rigid = piece.el.rigid();
                let i0 = piece.bb[1];
                let mut inner: Option<usize> = None;
                let jbs = self.jigsaws(d, reg, &piece.el, piece.pos, piece.rot, &mut rnd);
                for jb in jbs {
                    let fstep = step(jb.front);
                    let jpos = jb.pos;
                    let tpos = add(jpos, fstep);
                    let j = jpos[1] - i0;
                    let mut kk: Option<i32> = None;
                    let target = self.pool(d, &al(&jb.pool));
                    if target.missing { continue; }
                    if target.templates.is_empty() && target.id != "minecraft:empty" { continue; }
                    let fb = self.pool(d, &target.fallback);
                    if fb.missing || (fb.templates.is_empty() && fb.id != "minecraft:empty") { continue; }
                    let si = if inside(&piece.bb, tpos) {
                        if inner.is_none() {
                            let b = piece.bb;
                            shapes.push(Shape { outer: [b[0], b[1], b[2], b[3] + 1, b[4] + 1, b[5] + 1], holes: vec![] });
                            inner = Some(shapes.len() - 1);
                        }
                        inner.unwrap()
                    } else {
                        free_si
                    };
                    let mut cands: Vec<El> = vec![];
                    if depth != max_depth {
                        let mut a = target.templates.clone();
                        shuffle(&mut a, &mut rnd);
                        cands.extend(a);
                    }
                    let mut b = fb.templates.clone();
                    shuffle(&mut b, &mut rnd);
                    cands.extend(b);
                    'cands: for el2 in cands {
                        if matches!(el2, El::Empty) {
                            break;
                        }
                        let mut rots = [0, 1, 2, 3];
                        shuffle(&mut rots, &mut rnd);
                        for r2 in rots {
                            let js2 = self.jigsaws(d, reg, &el2, [0, 0, 0], r2, &mut rnd);
                            let bb2 = self.el_box(d, reg, &el2, [0, 0, 0], r2);
                            let mut mexp = 0;
                            if expansion && bb2[4] - bb2[1] + 1 <= 16 {
                                for q in &js2 {
                                    if !inside(&bb2, add(q.pos, step(q.front))) { continue; }
                                    let pid = al(&q.pool);
                                    let pl = self.pool(d, &pid);
                                    let a = if pl.missing { 0 } else { self.pool_max(d, reg, &pid) };
                                    let fbid = pl.fallback.clone();
                                    let b = if pl.missing { 0 } else { self.pool_max(d, reg, &fbid) };
                                    mexp = mexp.max(a).max(b);
                                }
                            }
                            for q in &js2 {
                                let attach = jb.front == opp(q.front) && (jb.rollable || jb.top == q.top) && jb.target == q.name;
                                if !attach { continue; }
                                let qp = q.pos;
                                let p5 = [tpos[0] - qp[0], tpos[1] - qp[1], tpos[2] - qp[2]];
                                let bb3 = self.el_box(d, reg, &el2, p5, r2);
                                let n = bb3[1];
                                let rigid2 = el2.rigid();
                                let o = qp[1];
                                let pp = j - o + fstep[1];
                                let qy = if rigid && rigid2 { i0 + pp } else {
                                    if kk.is_none() { kk = Some(w.base_height(jpos[0], jpos[2], false)); }
                                    kk.unwrap() - o
                                };
                                let rr = qy - n;
                                let mut bb4 = mv(&bb3, rr);
                                let p6 = [p5[0], p5[1] + rr, p5[2]];
                                if mexp > 0 {
                                    let s = (mexp + 1).max(bb4[4] - bb4[1]);
                                    bb4[4] = bb4[4].max(bb4[1] + s);
                                }
                                if !fits(&shapes[si], &bb4) { continue; }
                                shapes[si].holes.push(bb4);
                                let gd = if rigid2 { piece.gd - pp } else { 1 };
                                pieces.push(Piece { el: el2.clone(), pos: p6, rot: r2, bb: bb4, gd });
                                if depth + 1 <= max_depth {
                                    queue.entry(q.place).or_default().push_back((pieces.len() - 1, si, depth + 1));
                                }
                                break 'cands;
                            }
                        }
                    }
                }
            }
        }
        // flatten: one entry per template
        let refp = [(start.bb[0] + start.bb[3]) / 2, start.bb[1], (start.bb[2] + start.bb[5]) / 2];
        let mut out = vec![];
        fn emit(el: &El, pc: &Piece, refp: [i32; 3], out: &mut Vec<Value>) {
            match el {
                El::Single { legacy, loc, proc, rigid } => out.push(json!({
                    "t": loc, "x": pc.pos[0], "y": pc.pos[1], "z": pc.pos[2], "r": pc.rot, "rigid": rigid, "legacy": legacy,
                    "proc": proc, "bb": pc.bb, "gd": pc.gd, "ref": refp })),
                El::List { els, .. } => for e in els { emit(e, pc, refp, out); },
                _ => {}
            }
        }
        for pc in &pieces {
            emit(&pc.el, pc, refp, &mut out);
        }
        Some(json!({ "name": ns(struct_id), "adapt": st.get("terrain_adaptation").and_then(|x| x.as_str()).unwrap_or("none"), "pieces": out, "biomeOk": biome_ok, "centre": [ci, m, cj] }))
    }

    // ---------------- placement ----------------
    fn processors(d: &Data, v: &Value) -> Vec<Value> {
        match v {
            Value::String(s) => d.processors.get(&ns(s)).and_then(|p| p.get("processors")).and_then(|x| x.as_array()).cloned().unwrap_or_default(),
            Value::Array(a) => a.clone(),
            Value::Object(o) => o.get("processors").and_then(|x| x.as_array()).cloned().unwrap_or_default(),
            _ => vec![],
        }
    }
    fn test(&mut self, d: &Data, reg: &mut Registry, pred: &Value, state: u16, rnd: &mut JavaRandom) -> bool {
        let t = pred.get("predicate_type").and_then(|x| x.as_str()).unwrap_or("").trim_start_matches("minecraft:");
        let name = reg.name(state).to_string();
        match t {
            "always_true" => true,
            "block_match" => name == ns(pred.get("block").and_then(|x| x.as_str()).unwrap_or("")),
            "random_block_match" => name == ns(pred.get("block").and_then(|x| x.as_str()).unwrap_or("")) && (rnd.next_float() as f64) < pred.get("probability").and_then(|x| x.as_f64()).unwrap_or(0.0),
            "blockstate_match" | "random_blockstate_match" => {
                let w = reg.from_json(pred.get("block_state").unwrap_or(&Value::Null));
                let (ws, ss) = (reg.states[w as usize].clone(), reg.states[state as usize].clone());
                let ok = ws.name == ss.name && ws.props.iter().all(|(k, v)| ss.prop(k) == Some(v.as_str()));
                if t == "blockstate_match" { ok } else { ok && (rnd.next_float() as f64) < pred.get("probability").and_then(|x| x.as_f64()).unwrap_or(0.0) }
            }
            "tag_match" => {
                let tag = pred.get("tag").and_then(|x| x.as_str()).unwrap_or("").to_string();
                self.tag(d, "block", &tag).contains(&name)
            }
            _ => false,
        }
    }

    /// Place pieces into a chunk. `world` gives block access in chunk coordinates.
    pub fn place(&mut self, d: &Data, reg: &mut Registry, pieces: &[Value], acc: &mut dyn BlockAccess) {
        for pc in pieces {
            let t = match self.template(d, reg, pc.get("t").and_then(|x| x.as_str()).unwrap_or("")) { Some(t) => t, None => continue };
            let gi = |k: &str| pc.get(k).and_then(|x| x.as_i64()).unwrap_or(0) as i32;
            let (px, py, pz, r) = (gi("x"), gi("y"), gi("z"), gi("r"));
            let rigid = pc.get("rigid").and_then(|x| x.as_bool()).unwrap_or(true);
            let legacy = pc.get("legacy").and_then(|x| x.as_bool()).unwrap_or(false);
            let refp: Vec<i32> = pc.get("ref").and_then(|x| x.as_array()).map(|a| a.iter().map(|v| v.as_i64().unwrap_or(0) as i32).collect()).unwrap_or(vec![0, 0, 0]);
            let mut procs = Self::processors(d, pc.get("proc").unwrap_or(&Value::Null));
            if !rigid {
                procs.push(json!({ "processor_type": "minecraft:gravity", "heightmap": "WORLD_SURFACE_WG", "offset": -1 }));
            }
            let jigsaw_id = reg.get("minecraft:jigsaw", &[]);
            for b in &t.blocks {
                let q = tf([b[0], b[1], b[2]], r);
                let mut pos = [q[0] + px, q[1] + py, q[2] + pz];
                if !acc.in_box(pos[0], pos[2]) { continue; }
                let orig = match t.palette.get(b[3] as usize) { Some(&s) => s, None => continue };
                let mut cur = orig;
                if reg.name(cur) == "minecraft:jigsaw" || cur == jigsaw_id {
                    let fs = if b[4] >= 0 { t.finals[b[4] as usize].clone() } else { "minecraft:air".into() };
                    cur = reg.parse(&fs);
                    if reg.name(cur) == "minecraft:structure_void" { continue; }
                }
                if !legacy && reg.name(cur) == "minecraft:structure_block" { continue; }
                let mut drop = false;
                for pr in &procs {
                    let pt = pr.get("processor_type").and_then(|x| x.as_str()).unwrap_or("").trim_start_matches("minecraft:");
                    match pt {
                        "rule" => {
                            let mut rnd = JavaRandom::new(pos_seed(pos[0], pos[1], pos[2]));
                            let at = acc.get(pos[0], pos[1], pos[2]);
                            for rule in pr.get("rules").and_then(|x| x.as_array()).map(|a| a.as_slice()).unwrap_or(&[]) {
                                if !self.test(d, reg, rule.get("input_predicate").unwrap_or(&Value::Null), cur, &mut rnd) { continue; }
                                let loc = rule.get("location_predicate").cloned().unwrap_or(json!({"predicate_type": "minecraft:always_true"}));
                                if !self.test(d, reg, &loc, at, &mut rnd) { continue; }
                                if let Some(pp) = rule.get("position_predicate") {
                                    if pp.get("predicate_type").and_then(|x| x.as_str()).map(|s| s.ends_with("axis_aligned_linear_pos")) == Some(true) {
                                        let ax = pp.get("axis").and_then(|x| x.as_str()).unwrap_or("y");
                                        let dd = match ax { "x" => (pos[0] - refp[0]).abs(), "z" => (pos[2] - refp[2]).abs(), _ => (pos[1] - refp[1]).abs() } as f64;
                                        let f = |k: &str| pp.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0);
                                        let (a, bb) = (f("min_dist"), f("max_dist"));
                                        let t2 = if bb == a { 0.0 } else { ((dd - a) / (bb - a)).clamp(0.0, 1.0) };
                                        let ch = f("min_chance") + (f("max_chance") - f("min_chance")) * t2;
                                        if !((rnd.next_float() as f64) <= ch) { continue; }
                                    }
                                }
                                cur = reg.from_json(rule.get("output_state").unwrap_or(&Value::Null));
                                break;
                            }
                        }
                        "block_rot" => {
                            if let Some(rb) = pr.get("rottable_blocks").and_then(|x| x.as_str()) {
                                let n = reg.name(orig).to_string();
                                if !self.tag(d, "block", rb.trim_start_matches('#')).contains(&n) { continue; }
                            }
                            let mut rnd = JavaRandom::new(pos_seed(pos[0], pos[1], pos[2]));
                            if !((rnd.next_float() as f64) <= pr.get("integrity").and_then(|x| x.as_f64()).unwrap_or(1.0)) { drop = true; break; }
                        }
                        "block_ignore" => {
                            let n = reg.name(cur).to_string();
                            let hit = pr.get("blocks").and_then(|x| x.as_array()).map(|a| a.iter().any(|b| ns(b.as_str().or_else(|| b.get("Name").or_else(|| b.get("id")).and_then(|x| x.as_str())).unwrap_or("")) == n)).unwrap_or(false);
                            if hit { drop = true; break; }
                        }
                        "protected_blocks" => {
                            let at = acc.get(pos[0], pos[1], pos[2]);
                            let n = reg.name(at).to_string();
                            let tg = pr.get("value").and_then(|x| x.as_str()).unwrap_or("").trim_start_matches('#').to_string();
                            if self.tag(d, "block", &tg).contains(&n) { drop = true; break; }
                        }
                        "gravity" => {
                            let h = acc.height(pos[0], pos[2]) + pr.get("offset").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
                            pos[1] = h + b[1];
                        }
                        _ => {}
                    }
                }
                if drop { continue; }
                let n = reg.name(cur).to_string();
                if legacy && (n == "minecraft:structure_block" || n == "minecraft:air") { continue; }
                let rs = rotate_state(reg, cur, r);
                acc.set(pos[0], pos[1], pos[2], rs);
            }
        }
    }
}

pub trait BlockAccess {
    fn get(&self, x: i32, y: i32, z: i32) -> u16;
    fn set(&mut self, x: i32, y: i32, z: i32, b: u16);
    fn height(&mut self, x: i32, z: i32) -> i32;
    fn in_box(&self, x: i32, z: i32) -> bool;
}

const CYC: [&str; 4] = ["north", "east", "south", "west"];
pub fn rotate_state(reg: &mut Registry, id: u16, r: i32) -> u16 {
    if r & 3 == 0 {
        return id;
    }
    let st = reg.states[id as usize].clone();
    let rot = |d: &str| -> String { match CYC.iter().position(|x| *x == d) { Some(i) => CYC[(i + r as usize) & 3].to_string(), None => d.to_string() } };
    let mut p: Vec<(String, String)> = vec![];
    let mut dirs: Vec<(String, String)> = vec![];
    for (k, v) in &st.props {
        match k.as_str() {
            "facing" | "horizontal_facing" => p.push((k.clone(), rot(v))),
            "axis" if r & 1 == 1 => p.push((k.clone(), match v.as_str() { "x" => "z".into(), "z" => "x".into(), o => o.into() })),
            "rotation" => p.push((k.clone(), v.parse::<i32>().map(|n| ((n + r * 4) & 15).to_string()).unwrap_or(v.clone()))),
            "north" | "east" | "south" | "west" => dirs.push((rot(k), v.clone())),
            "shape" if ["north_south", "east_west"].contains(&v.as_str()) || v.starts_with("ascending_") || ["north_east", "south_east", "south_west", "north_west"].contains(&v.as_str()) => {
                let parts: Vec<String> = v.split('_').map(|s| if CYC.contains(&s) { rot(s) } else { s.to_string() }).collect();
                let mut s = parts.join("_");
                s = match s.as_str() { "east_south" => "south_east".into(), "west_south" => "south_west".into(), "east_north" => "north_east".into(), "west_north" => "north_west".into(), "south_north" => "north_south".into(), "west_east" => "east_west".into(), o => o.into() };
                p.push((k.clone(), s));
            }
            _ => p.push((k.clone(), v.clone())),
        }
    }
    p.extend(dirs);
    let name = st.name.clone();
    reg.get(&name, &p)
}

fn height_provider(v: &Value, rnd: &mut Rand, min_y: i32, height: i32) -> i32 {
    let anchor = |a: Option<&Value>| -> i32 {
        let a = match a { Some(a) => a, None => return 0 };
        if let Some(n) = a.as_i64() { return n as i32; }
        let g = |k: &str| a.get(k).and_then(|x| x.as_i64()).map(|x| x as i32);
        if let Some(x) = g("absolute") { x } else if let Some(x) = g("above_bottom") { min_y + x } else if let Some(x) = g("below_top") { min_y + height - 1 - x } else { 0 }
    };
    let t = v.get("type").and_then(|x| x.as_str()).map(|s| s.trim_start_matches("minecraft:"));
    match t {
        None => anchor(Some(v)),
        Some("constant") => anchor(v.get("value")),
        Some("uniform") => {
            let (a, b) = (anchor(v.get("min_inclusive")), anchor(v.get("max_inclusive")));
            if a > b { a } else { rnd.next_int_bound(b - a + 1) + a }
        }
        Some("biased_to_bottom") | Some("very_biased_to_bottom") | Some("trapezoid") => {
            let (a, b) = (anchor(v.get("min_inclusive")), anchor(v.get("max_inclusive")));
            if a >= b { a } else { rnd.next_int_bound(b - a + 1) + a }
        }
        _ => 0,
    }
}

fn alias_lookup(bindings: &[Value], pos: [i32; 3], seed: i64) -> HashMap<String, String> {
    let mut map = HashMap::new();
    if bindings.is_empty() {
        return map;
    }
    let pr: Positional = Rand::Java(JavaRandom::new(seed)).fork_positional();
    let mut rnd = pr.at(pos[0], pos[1], pos[2]);
    fn pick<'a>(rnd: &mut Rand, list: &'a [Value]) -> Option<&'a Value> {
        let tot: i64 = list.iter().map(|e| e.get("weight").and_then(|x| x.as_i64()).unwrap_or(1)).sum();
        if tot <= 0 { return None; }
        let mut v = rnd.next_int_bound(tot as i32) as i64;
        for e in list {
            v -= e.get("weight").and_then(|x| x.as_i64()).unwrap_or(1);
            if v < 0 { return e.get("data"); }
        }
        None
    }
    fn resolve(b: &Value, rnd: &mut Rand, map: &mut HashMap<String, String>) {
        let t = b.get("type").and_then(|x| x.as_str()).unwrap_or("").trim_start_matches("minecraft:");
        let s = |k: &str| b.get(k).and_then(|x| x.as_str()).map(ns);
        match t {
            "direct" => if let (Some(a), Some(t)) = (s("alias"), s("target")) { map.insert(a, t); },
            "random" => {
                let list = b.get("targets").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                if let (Some(a), Some(d)) = (s("alias"), pick(rnd, &list).and_then(|x| x.as_str()).map(ns)) { map.insert(a, d); }
            }
            "random_group" => {
                let list = b.get("groups").and_then(|x| x.as_array()).cloned().unwrap_or_default();
                if let Some(g) = pick(rnd, &list).cloned() {
                    for x in g.as_array().cloned().unwrap_or_default() { resolve(&x, rnd, map); }
                }
            }
            _ => {}
        }
    }
    for b in bindings {
        resolve(b, &mut rnd, &mut map);
    }
    let _ = AIR;
    map
}
