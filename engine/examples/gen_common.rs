use serde_json::{json, Map, Value};
use std::path::Path;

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


pub fn engine(dir: &str) -> seedscape_engine::Engine {
    let root = Path::new(dir);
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
    let mut e = seedscape_engine::Engine::new(&Value::Object(cats).to_string()).unwrap();
    for (k, v) in nbt { e.data.nbt.insert(k, v); }
    e
}

/// Shared helper for the other examples (not run on its own).
#[allow(dead_code)]
pub fn main() {}
