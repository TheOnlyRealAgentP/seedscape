//! Game data handed over from the page: worldgen JSON, block models, structure data, atlas.
use crate::noise::NoiseParams;
use serde_json::Value;
use std::collections::HashMap;

#[derive(Clone, Copy)]
pub struct Tint {
    pub grass: u32,
    pub foliage: u32,
    pub water: u32,
    pub sky: u32,
    pub temp: f32,
}

#[derive(Default)]
pub struct Data {
    pub version: String,
    pub dfs: HashMap<String, Value>,
    pub noises: HashMap<String, NoiseParams>,
    pub noise_settings: HashMap<String, Value>,
    pub material_rules: HashMap<String, Value>,
    pub material_conds: HashMap<String, Value>,
    pub biome_tags: HashMap<String, Value>,
    pub block_tags: HashMap<String, Value>,
    pub pools: HashMap<String, Value>,
    pub structures: HashMap<String, Value>,
    pub sets: HashMap<String, Value>,
    pub processors: HashMap<String, Value>,
    pub blockstates: HashMap<String, Value>,
    pub models: HashMap<String, Value>,
    pub tex: HashMap<String, u16>,
    pub alpha: Vec<u8>,
    pub cols: u32,
    /// Atlas cell size and the padding round each 16px texture (edges repeated, so distant
    /// mipmaps don't bleed into neighbours).
    pub cell: u32,
    pub pad: u32,
    pub rows: u32,
    pub tints: HashMap<String, Tint>,
    pub nbt: HashMap<String, Vec<u8>>,
    pub placed: HashMap<String, Value>,
    pub features: HashMap<String, Value>,
    pub providers: HashMap<String, Value>,
    /// Biome (short name) -> placed feature ids per decoration step.
    pub biome_features: HashMap<String, Vec<Vec<String>>>,
}

fn map_of(v: &Value, k: &str) -> HashMap<String, Value> {
    v.get(k).and_then(|x| x.as_object()).map(|m| m.iter().map(|(a, b)| (a.clone(), b.clone())).collect()).unwrap_or_default()
}

impl Data {
    pub fn from_bundle(text: &str) -> Result<Data, String> {
        let v: Value = serde_json::from_str(text).map_err(|e| format!("bad data bundle: {}", e))?;
        let mut d = Data { version: v.get("version").and_then(|x| x.as_str()).unwrap_or("").to_string(), ..Default::default() };
        d.dfs = map_of(&v, "density_function");
        d.noises = map_of(&v, "noise").iter().map(|(k, j)| (k.clone(), NoiseParams::from_json(j))).collect();
        d.noise_settings = map_of(&v, "noise_settings");
        d.material_rules = map_of(&v, "material_rule");
        d.material_conds = map_of(&v, "material_condition");
        d.biome_tags = map_of(&v, "tags_biome");
        d.block_tags = map_of(&v, "tags_block");
        d.pools = map_of(&v, "template_pool");
        d.structures = map_of(&v, "structure");
        d.sets = map_of(&v, "structure_set");
        d.processors = map_of(&v, "processor_list");
        d.blockstates = map_of(&v, "blockstates");
        d.models = map_of(&v, "models");
        d.placed = map_of(&v, "placed_feature");
        d.features = map_of(&v, "feature");
        d.providers = map_of(&v, "block_state_provider");
        if let Some(b) = v.get("biome_features").and_then(|x| x.as_object()) {
            for (k, steps) in b {
                let l: Vec<Vec<String>> = steps.as_array().map(|a| a.iter().map(|s| s.as_array().map(|x| x.iter().filter_map(|y| y.as_str()).map(|y| crate::blocks::ns(y)).collect()).unwrap_or_default()).collect()).unwrap_or_default();
                d.biome_features.insert(k.trim_start_matches("minecraft:").to_string(), l);
            }
        }
        if let Some(a) = v.get("atlas") {
            d.tex = a.get("tex").and_then(|x| x.as_object()).map(|m| m.iter().map(|(k, v)| (k.clone(), v.as_u64().unwrap_or(0) as u16)).collect()).unwrap_or_default();
            d.alpha = a.get("alpha").and_then(|x| x.as_array()).map(|a| a.iter().map(|x| x.as_u64().unwrap_or(0) as u8).collect()).unwrap_or_default();
            d.cols = a.get("cols").and_then(|x| x.as_u64()).unwrap_or(64) as u32;
            d.rows = a.get("rows").and_then(|x| x.as_u64()).unwrap_or(32) as u32;
            d.cell = a.get("cell").and_then(|x| x.as_u64()).unwrap_or(16) as u32;
            d.pad = a.get("pad").and_then(|x| x.as_u64()).unwrap_or(0) as u32;
        }
        if let Some(t) = v.get("tints").and_then(|x| x.as_object()) {
            for (k, e) in t {
                let n = |f: &str, dv: f64| e.get(f).and_then(|x| x.as_f64()).unwrap_or(dv);
                d.tints.insert(k.trim_start_matches("minecraft:").to_string(), Tint {
                    grass: n("grass", 9551193.0) as u32, foliage: n("foliage", 7842607.0) as u32, water: n("water", 4159204.0) as u32,
                    sky: n("sky", 7907327.0) as u32, temp: n("temp", 0.8) as f32,
                });
            }
        }
        Ok(d)
    }
}
