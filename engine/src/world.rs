//! A generated world (seed + dimension): the compiled noise router, aquifers, materials and
//! biome source, producing chunks of block states.
use crate::aquifer::{Aquifer, AquiferDfs, Fluid, Global};
use crate::biome::{BiomeSource, Climate, Kind};
use crate::blocks::{Registry, AIR, LAVA, STONE};
use crate::data::Data;
use crate::density::{Builder, Graph, State};
use crate::rng::world_positional;
use crate::surface::{surface_depth, Ctx, MatCtx, Materials};
use serde_json::Value;
use std::collections::HashMap;

pub const W: i32 = 18; // chunk plus a 1-block border
pub const A: i32 = W * W;

pub struct Chunk {
    pub cx: i32,
    pub cz: i32,
    pub min_y: i32,
    pub height: i32,
    pub blocks: Vec<u16>,
}
impl Chunk {
    #[inline]
    pub fn idx(&self, lx: i32, y: i32, lz: i32) -> usize {
        ((y - self.min_y) * A + (lz + 1) * W + (lx + 1)) as usize
    }
    #[inline]
    pub fn get(&self, lx: i32, y: i32, lz: i32) -> u16 {
        if y < self.min_y || y >= self.min_y + self.height || lx < -1 || lx > 16 || lz < -1 || lz > 16 {
            return AIR;
        }
        self.blocks[self.idx(lx, y, lz)]
    }
    #[inline]
    pub fn set(&mut self, lx: i32, y: i32, lz: i32, b: u16) {
        if y < self.min_y || y >= self.min_y + self.height || lx < -1 || lx > 16 || lz < -1 || lz > 16 {
            return;
        }
        let i = self.idx(lx, y, lz);
        self.blocks[i] = b;
    }
    pub fn top(&self) -> i32 {
        self.min_y + self.height
    }
}

pub struct World {
    pub kind: Kind,
    pub seed: i64,
    pub g: Graph,
    pub st: State,
    pub final_density: usize,
    pub chunk_surface: usize,
    pub aq_dfs: AquiferDfs,
    pub aquifer: Aquifer,
    pub glob: Global,
    pub mats: Materials,
    pub biomes: BiomeSource,
    pub min_y: i32,
    pub height: i32,
    pub sea: i32,
    pub default_block: u16,
    pub quart_cache: HashMap<(i32, i32, i32), i32>,
    pub deco: crate::features::Cache,
}

fn ns(s: &str) -> String {
    crate::blocks::ns(s)
}

impl World {
    pub fn new(data: &Data, reg: &mut Registry, seed: i64, dim: i32, large: bool) -> Result<World, String> {
        let preset = match dim { -1 => "minecraft:nether", 1 => "minecraft:end", _ => if large { "minecraft:large_biomes" } else { "minecraft:overworld" } };
        let ns_json = data.noise_settings.get(preset).or_else(|| data.noise_settings.get("minecraft:overworld")).ok_or("missing noise settings")?;
        let legacy = ns_json.get("legacy_random_source").and_then(|x| x.as_bool()).unwrap_or(false);
        let noise = ns_json.get("noise").cloned().unwrap_or(Value::Null);
        let min_y = noise.get("min_y").and_then(|x| x.as_i64()).unwrap_or(0) as i32;
        let height = noise.get("height").and_then(|x| x.as_i64()).unwrap_or(256) as i32;
        let sea = ns_json.get("sea_level").and_then(|x| x.as_i64()).unwrap_or(63) as i32;
        let default_block = reg.from_json(ns_json.get("default_block").unwrap_or(&Value::String("minecraft:stone".into())));
        let default_fluid = reg.from_json(ns_json.get("default_fluid").unwrap_or(&Value::String("minecraft:water".into())));
        // 26.x writes the fluid as a bare name: use the engine's water/lava states (level 0)
        let default_fluid = match reg.name(default_fluid) { "minecraft:water" => crate::blocks::WATER, "minecraft:lava" => LAVA, _ => default_fluid };
        let pos = world_positional(seed, legacy);
        let mut b = Builder::new(&data.dfs, &data.noises, pos, seed, legacy);
        let router = ns_json.get("noise_router").cloned().unwrap_or(Value::Null);
        let r = |b: &mut Builder, k: &str| -> usize { b.df(router.get(k).unwrap_or(&Value::Number(0.into()))) };
        let final_density = r(&mut b, "final_density");
        let chunk_surface = {
            let v = router.get("chunk_surface_level").or_else(|| router.get("preliminary_surface_level")).cloned().unwrap_or(Value::Number(0.into()));
            b.df(&v)
        };
        let climate = Climate {
            temperature: r(&mut b, "temperature"),
            vegetation: r(&mut b, "vegetation"),
            continents: r(&mut b, "continents"),
            erosion: r(&mut b, "erosion"),
            depth: r(&mut b, "depth"),
            ridges: r(&mut b, "ridges"),
        };
        let aq = ns_json.get("aquifers").cloned();
        let aq_on = aq.as_ref().map(|v| v.is_object()).unwrap_or(false) || ns_json.get("aquifers_enabled").and_then(|x| x.as_bool()).unwrap_or(false);
        let zero = Value::Number(0.into());
        let aqv = aq.unwrap_or(Value::Null);
        let mut af = |k: &str| -> usize { b.df(aqv.get(k).unwrap_or(&zero)) };
        let aq_dfs = AquiferDfs {
            barrier: af("barrier"),
            floodedness: af("fluid_level_floodedness"),
            spread: af("fluid_level_spread"),
            lava: af("lava"),
            exclusion: af("exclusion"),
            surface: af("surface_level"),
        };
        let mctx = MatCtx { rules: &data.material_rules, conds: &data.material_conds, biome_tags: &data.biome_tags, min_y, height, sea };
        let rule_json = ns_json.get("material_rule").or_else(|| ns_json.get("surface_rule")).cloned().unwrap_or(Value::Null);
        let mats = Materials::build(&mctx, &rule_json, &mut b, reg, pos);
        let g = b.finish();
        let st = g.new_state();
        let kind = match dim { -1 => Kind::Nether, 1 => Kind::End, _ => Kind::Overworld };
        let lava_level = -54;
        let glob = Global { sea: Fluid { level: sea, block: default_fluid }, lava: Fluid { level: lava_level, block: LAVA }, lava_below: lava_level.min(sea) };
        let aq_rand = pos.from_hash(&ns("aquifer")).fork_positional();
        let _ = STONE;
        Ok(World {
            kind, seed, st, final_density, chunk_surface, aq_dfs, aquifer: Aquifer::new(aq_on, aq_rand), glob, mats,
            biomes: BiomeSource::new(kind, climate, seed), min_y, height, sea, default_block, quart_cache: HashMap::new(), g,
            deco: crate::features::Cache::new(),
        })
    }

    pub fn quart_biome(&mut self, qx: i32, qy: i32, qz: i32) -> i32 {
        if let Some(&b) = self.quart_cache.get(&(qx, qy, qz)) {
            return b;
        }
        if self.quart_cache.len() > 200_000 {
            self.quart_cache.clear();
        }
        let b = self.biomes.noise_biome(&self.g, &mut self.st, qx, qy, qz);
        self.quart_cache.insert((qx, qy, qz), b);
        b
    }
    pub fn block_biome(&mut self, x: i32, y: i32, z: i32) -> i32 {
        if self.quart_cache.len() > 200_000 {
            self.quart_cache.clear();
        }
        crate::biome::zoomed(&self.biomes, &self.g, &mut self.st, &mut self.quart_cache, x, y, z)
    }

    /// First free y above the column (WORLD_SURFACE_WG / OCEAN_FLOOR_WG), noise only.
    pub fn base_height(&mut self, x: i32, z: i32, ocean_floor: bool) -> i32 {
        let top = self.min_y + self.height;
        self.aquifer.begin(&self.g, &mut self.st, &self.aq_dfs, x, z, x, z);
        for y in (self.min_y..top).rev() {
            let d = self.g.eval(&mut self.st, self.final_density, x, y, z);
            let b = self.aquifer.substance(&self.g, &mut self.st, &self.aq_dfs, &self.glob, x, y, z, d);
            let solid = match b { None => true, Some(f) => !ocean_floor && f != AIR };
            if solid {
                return y + 1;
            }
        }
        self.min_y
    }

    /// Noise terrain + aquifers for an 18x18 column area, then material rules on the inner 16x16.
    pub fn fill(&mut self, cx: i32, cz: i32) -> Chunk {
        self.fill_range(cx, cz, self.min_y, self.min_y + self.height, true)
    }

    /// The y range decoration needs for a chunk: in the overworld, from a little below the
    /// preliminary surface to well above it; elsewhere the whole height.
    pub fn band(&mut self, cx: i32, cz: i32) -> (i32, i32) {
        let top = self.min_y + self.height;
        if self.kind != Kind::Overworld {
            return (self.min_y, if self.kind == Kind::Nether { top.min(128) } else { top });
        }
        let (mut lo, mut hi) = (i32::MAX, i32::MIN);
        for (dx, dz) in [(0, 0), (15, 0), (0, 15), (15, 15), (8, 8)] {
            let p = self.g.eval(&mut self.st, self.chunk_surface, cx * 16 + dx, 0, cz * 16 + dz) as i32;
            lo = lo.min(p);
            hi = hi.max(p);
        }
        ((lo - 20).max(self.min_y), (hi + 56).max(self.sea + 8).min(top))
    }

    /// `fill` restricted to y in [y0, y1), with or without the 1-block border.
    pub fn fill_range(&mut self, cx: i32, cz: i32, y0: i32, y1: i32, border: bool) -> Chunk {
        let (b0, b1) = if border { (-1, 16) } else { (0, 15) };
        let (x0, z0) = (cx * 16, cz * 16);
        let top = y1;
        let mut ch = Chunk { cx, cz, min_y: y0, height: y1 - y0, blocks: vec![AIR; (A * (y1 - y0)) as usize] };
        self.g.set_volume(&mut self.st, x0 + b0, y0, z0 + b0, x0 + b1, top - 1, z0 + b1);
        self.aquifer.begin(&self.g, &mut self.st, &self.aq_dfs, x0 + b0, z0 + b0, x0 + b1, z0 + b1);
        for lz in b0..=b1 {
            for lx in b0..=b1 {
                let (x, z) = (x0 + lx, z0 + lz);
                for y in (y0..top).rev() {
                    let d = self.g.eval(&mut self.st, self.final_density, x, y, z);
                    let b = match self.aquifer.substance(&self.g, &mut self.st, &self.aq_dfs, &self.glob, x, y, z, d) {
                        None => self.default_block,
                        Some(f) => f,
                    };
                    if b != AIR {
                        let i = ch.idx(lx, y, lz);
                        ch.blocks[i] = b;
                    }
                }
            }
        }
        self.apply_materials(&mut ch);
        ch
    }

    fn apply_materials(&mut self, ch: &mut Chunk) {
        let (x0, z0) = (ch.cx * 16, ch.cz * 16);
        let top = ch.top();
        // WORLD_SURFACE_WG heights of the inner columns (for "steep")
        let mut hm = [0i32; 256];
        for lz in 0..16 {
            for lx in 0..16 {
                let mut y = top - 1;
                while y >= ch.min_y && ch.get(lx, y, lz) == AIR {
                    y -= 1;
                }
                hm[(lz * 16 + lx) as usize] = y;
            }
        }
        for lz in 0..16i32 {
            for lx in 0..16i32 {
                let (x, z) = (x0 + lx, z0 + lz);
                let sd = surface_depth(&self.g, &self.mats, x, z);
                let h = |a: i32, b: i32| hm[(b.clamp(0, 15) * 16 + a.clamp(0, 15)) as usize];
                let steep = h(lx, lz + 1) >= h(lx, lz - 1) + 4 || h(lx - 1, lz) >= h(lx + 1, lz) + 4;
                let start = hm[(lz * 16 + lx) as usize] + 1;
                // eroded badlands pillars
                if self.kind == Kind::Overworld {
                    let b = self.block_biome(x, start, z);
                    if crate::biome::name_of(b) == "eroded_badlands" {
                        self.eroded_badlands(ch, lx, lz, start);
                    }
                }
                let mut stone_above = 0;
                let mut water = i32::MIN;
                let mut next_ceiling = i32::MAX;
                let mut y = top - 1;
                // shared lazy values for this column
                let mut c = Ctx {
                    g: &self.g, m: &self.mats, x, z, y: 0, surface_depth: sd, stone_above: 0, stone_below: 0, water: i32::MIN,
                    secondary: None, min_surface: None, chunk_surface: self.chunk_surface, biome: None, steep, noise2d: vec![],
                };
                while y >= ch.min_y {
                    let old = ch.get(lx, y, lz);
                    if old == AIR {
                        stone_above = 0;
                        water = i32::MIN;
                        y -= 1;
                        continue;
                    }
                    if old == crate::blocks::WATER || old == LAVA {
                        if water == i32::MIN {
                            water = y + 1;
                        }
                        y -= 1;
                        continue;
                    }
                    if next_ceiling >= y {
                        next_ceiling = i32::MIN;
                        let mut ly = y - 1;
                        while ly >= ch.min_y {
                            let s = ch.get(lx, ly, lz);
                            if s == AIR || s == crate::blocks::WATER || s == LAVA {
                                next_ceiling = ly + 1;
                                break;
                            }
                            ly -= 1;
                        }
                    }
                    stone_above += 1;
                    c.y = y;
                    c.stone_above = stone_above;
                    c.stone_below = y - next_ceiling + 1;
                    c.water = water;
                    c.biome = None;
                    let (bs, g, qc) = (&self.biomes, &self.g, &mut self.quart_cache);
                    let mut biome = |st: &mut State, bx: i32, by: i32, bz: i32| crate::biome::zoomed(bs, g, st, qc, bx, by, bz);
                    if let Some(nb) = c.apply(&mut self.st, &self.mats.rule, &mut biome) {
                        ch.set(lx, y, lz, nb);
                    }
                    y -= 1;
                }
            }
        }
    }

    fn eroded_badlands(&mut self, ch: &mut Chunk, lx: i32, lz: i32, height: i32) {
        let (x, z) = ((ch.cx * 16 + lx) as f64, (ch.cz * 16 + lz) as f64);
        let n = &self.g.noises;
        let p = &self.mats.pillar;
        let e = (n[p[0]].get(x, 0.0, z) * 8.25).abs().min(n[p[1]].get(x * 0.2, 0.0, z * 0.2) * 15.0);
        if e <= 0.0 {
            return;
        }
        let f = (n[p[2]].get(x * 0.75, 0.0, z * 0.75) * 1.5).abs();
        let gv = 64.0 + (e * e * 2.5).min((f * 50.0).ceil() + 24.0);
        let i = gv.floor() as i32;
        if height > i {
            return;
        }
        let mut j = i;
        while j >= ch.min_y {
            let s = ch.get(lx, j, lz);
            if s == self.default_block {
                break;
            }
            if s == crate::blocks::WATER {
                return;
            }
            j -= 1;
        }
        let mut j = i;
        while j >= ch.min_y && ch.get(lx, j, lz) == AIR {
            ch.set(lx, j, lz, self.default_block);
            j -= 1;
        }
    }
}


pub fn _unused(_d: &Data) {}
