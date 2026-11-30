//! Native test harness: build the data bundle from an extracted client jar, generate chunks.
//! cargo run --release --example gen -- <jar dir> <seed> <dim> <cx> <cz> [structure key x z]
use serde_json::{json, Map, Value};
use std::path::Path;
use std::time::Instant;

fn walk(dir: &Path, base: &Path, out: &mut Vec<(String, std::path::PathBuf)>) {
    if let Ok(rd) = std::fs::read_dir(dir) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, base, out); } else {
                out.push((p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/"), p));
            }
        }
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let root = Path::new(&a[1]);
    let seed: i64 = a.get(2).map(|s| s.parse().unwrap()).unwrap_or(6666);
    let dim: i32 = a.get(3).map(|s| s.parse().unwrap()).unwrap_or(0);
    let cx: i32 = a.get(4).map(|s| s.parse().unwrap()).unwrap_or(0);
    let cz: i32 = a.get(5).map(|s| s.parse().unwrap()).unwrap_or(0);
    let mut files = vec![];
    walk(root, root, &mut files);
    let mut cats: Map<String, Value> = Map::new();
    for k in ["density_function", "noise", "noise_settings", "material_rule", "material_condition", "template_pool", "structure", "structure_set", "processor_list", "tags_biome", "tags_block", "blockstates", "models", "placed_feature", "feature", "block_state_provider", "biome_features"] {
        cats.insert(k.into(), json!({}));
    }
    let mut nbt = vec![];
    for (rel, p) in &files {
        if rel.ends_with(".nbt") { nbt.push((rel.clone(), std::fs::read(p).unwrap())); continue; }
        if !rel.ends_with(".json") { continue; }
        let stem = rel.trim_end_matches(".json");
        let (cat, id) = if let Some(r) = stem.strip_prefix("data/minecraft/worldgen/") {
            let (c, rest) = r.split_once('/').unwrap();
            (c.to_string(), format!("minecraft:{}", rest))
        } else if let Some(r) = stem.strip_prefix("data/minecraft/tags/worldgen/biome/") {
            ("tags_biome".into(), format!("minecraft:{}", r))
        } else if let Some(r) = stem.strip_prefix("data/minecraft/tags/block/") {
            ("tags_block".into(), format!("minecraft:{}", r))
        } else if let Some(r) = stem.strip_prefix("assets/minecraft/blockstates/") {
            ("blockstates".into(), r.to_string())
        } else if let Some(r) = stem.strip_prefix("assets/minecraft/models/") {
            ("models".into(), r.to_string())
        } else { continue };
        if cat == "biome" {
            let v: Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap_or(Value::Null);
            cats.get_mut("biome_features").unwrap().as_object_mut().unwrap().insert(id.clone(), v.get("features").cloned().unwrap_or(Value::Null));
            continue;
        }
        if let Some(m) = cats.get_mut(&cat).and_then(|v| v.as_object_mut()) {
            let v: Value = serde_json::from_slice(&std::fs::read(p).unwrap()).unwrap_or(Value::Null);
            m.insert(id, v);
        }
    }
    cats.insert("version".into(), json!("26.3"));
    let bundle = Value::Object(cats).to_string();
    let t0 = Instant::now();
    let mut e = seedscape_engine::Engine::new(&bundle).unwrap();
    for (k, v) in nbt { e.data.nbt.insert(k, v); }
    println!("bundle {:.0} KB, parse {:?}", bundle.len() as f64 / 1024.0, t0.elapsed());
    let t1 = Instant::now();
    e.set_world(seed, dim, false).unwrap();
    println!("world {:?}", t1.elapsed());
    let mut pieces: Vec<Value> = vec![];
    if a.len() > 8 {
        let t = Instant::now();
        let l = e.layout(&a[6], a[7].parse().unwrap(), a[8].parse().unwrap(), false).unwrap();
        let adapt = l.get("adapt").cloned().unwrap_or(json!("none"));
        pieces = l.get("pieces").and_then(|x| x.as_array()).cloned().unwrap_or_default();
        for p in pieces.iter_mut() { p.as_object_mut().unwrap().insert("adapt".into(), adapt.clone()); }
        println!("layout {} pieces in {:?} ({})", pieces.len(), t.elapsed(), l.get("name").map(|x| x.to_string()).unwrap_or_default());
    }
    for k in 0..3 {
        let t = Instant::now();
        let w = e.world.as_mut().unwrap();
        let ch = w.fill(cx + k, cz);
        let el = t.elapsed();
        let mut counts = std::collections::BTreeMap::new();
        for &b in &ch.blocks { *counts.entry(b).or_insert(0) += 1; }
        let mut tops = vec![];
        for lx in [0, 5, 10, 15] {
            let mut y = ch.top() - 1;
            while y >= ch.min_y && ch.get(lx, y, 0) == 0 { y -= 1; }
            tops.push((y, e.reg.name(ch.get(lx, y, 0)).trim_start_matches("minecraft:").to_string()));
        }
        let mut c: Vec<_> = counts.into_iter().collect();
        c.sort_by(|a, b| b.1.cmp(&a.1));
        let names: Vec<String> = c.iter().take(10).map(|(b, n)| format!("{}:{}", e.reg.name(*b).trim_start_matches("minecraft:"), n)).collect();
        println!("fill ({},{}) {:?}  tops {:?}\n   {}", cx + k, cz, el, tops, names.join(" "));
    }
    let t = Instant::now();
    let r = e.chunk(cx, cz, None, &pieces);
    let o = e.out.as_ref().unwrap();
    println!("mesh chunk {:?} {:?}: quads {} / {} / {}", r, t.elapsed(), o.layers[0].i.len() / 6, o.layers[1].i.len() / 6, o.layers[2].i.len() / 6);
}
