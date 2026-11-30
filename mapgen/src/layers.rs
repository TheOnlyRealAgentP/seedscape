//! Layered biome generation for MC 1.0 - 1.17 (port of cubiomes layers.c).
//! Every map function works in place on one buffer, exactly like the C version.
#![allow(clippy::too_many_arguments)]
use crate::biomes::*;
use crate::ids::*;
use crate::noise::{perlin_init, sample_perlin, PerlinNoise};
use crate::rng::*;

pub const LAYER_INIT_SHA: u64 = !0u64;
// temperature categories
pub const OCEANIC: i32 = 0;
pub const WARM: i32 = 1;
pub const LUSH: i32 = 2;
pub const COLD: i32 = 3;
pub const FREEZING: i32 = 4;

// layer ids
pub const L_CONTINENT_4096: usize = 0; pub const L_ZOOM_4096: usize = 1; pub const L_LAND_4096: usize = 2; pub const L_ZOOM_2048: usize = 3;
pub const L_LAND_2048: usize = 4; pub const L_ZOOM_1024: usize = 5; pub const L_LAND_1024_A: usize = 6; pub const L_LAND_1024_B: usize = 7;
pub const L_LAND_1024_C: usize = 8; pub const L_ISLAND_1024: usize = 9; pub const L_SNOW_1024: usize = 10; pub const L_LAND_1024_D: usize = 11;
pub const L_COOL_1024: usize = 12; pub const L_HEAT_1024: usize = 13; pub const L_SPECIAL_1024: usize = 14; pub const L_ZOOM_512: usize = 15;
pub const L_LAND_512: usize = 16; pub const L_ZOOM_256: usize = 17; pub const L_LAND_256: usize = 18; pub const L_MUSHROOM_256: usize = 19;
pub const L_DEEP_OCEAN_256: usize = 20; pub const L_BIOME_256: usize = 21; pub const L_BAMBOO_256: usize = 22; pub const L_ZOOM_128: usize = 23;
pub const L_ZOOM_64: usize = 24; pub const L_BIOME_EDGE_64: usize = 25; pub const L_NOISE_256: usize = 26; pub const L_ZOOM_128_HILLS: usize = 27;
pub const L_ZOOM_64_HILLS: usize = 28; pub const L_HILLS_64: usize = 29; pub const L_SUNFLOWER_64: usize = 30; pub const L_ZOOM_32: usize = 31;
pub const L_LAND_32: usize = 32; pub const L_ZOOM_16: usize = 33; pub const L_SHORE_16: usize = 34; pub const L_SWAMP_RIVER_16: usize = 35;
pub const L_ZOOM_8: usize = 36; pub const L_ZOOM_4: usize = 37; pub const L_SMOOTH_4: usize = 38; pub const L_ZOOM_128_RIVER: usize = 39;
pub const L_ZOOM_64_RIVER: usize = 40; pub const L_ZOOM_32_RIVER: usize = 41; pub const L_ZOOM_16_RIVER: usize = 42; pub const L_ZOOM_8_RIVER: usize = 43;
pub const L_ZOOM_4_RIVER: usize = 44; pub const L_RIVER_4: usize = 45; pub const L_SMOOTH_4_RIVER: usize = 46; pub const L_RIVER_MIX_4: usize = 47;
pub const L_OCEAN_TEMP_256: usize = 48; pub const L_ZOOM_128_OCEAN: usize = 49; pub const L_ZOOM_64_OCEAN: usize = 50; pub const L_ZOOM_32_OCEAN: usize = 51;
pub const L_ZOOM_16_OCEAN: usize = 52; pub const L_ZOOM_8_OCEAN: usize = 53; pub const L_ZOOM_4_OCEAN: usize = 54; pub const L_OCEAN_MIX_4: usize = 55;
pub const L_VORONOI_1: usize = 56; pub const L_ZOOM_LARGE_A: usize = 57; pub const L_ZOOM_LARGE_B: usize = 58; pub const L_ZOOM_L_RIVER_A: usize = 59;
pub const L_ZOOM_L_RIVER_B: usize = 60; pub const L_NUM: usize = 61;
pub const L_RIVER_INIT_256: usize = L_NOISE_256;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum MapFn {
    None, Continent, ZoomFuzzy, Zoom, Land, Land16, LandB18, Island, Snow, Snow16, Cool, Heat, Special, Mushroom, DeepOcean,
    Biome, Bamboo, Noise, BiomeEdge, Hills, River, Smooth, Sunflower, Shore, SwampRiver, RiverMix, OceanTemp, OceanMix,
    Voronoi, Voronoi114, OceanMixMod, ViableBiome, ViableShore,
}

#[derive(Clone, Copy, Debug)]
pub struct Layer {
    pub get_map: MapFn,
    pub mc: i32,
    pub zoom: i32,
    pub edge: i32,
    pub scale: i32,
    pub layer_salt: u64,
    pub start_salt: u64,
    pub start_seed: u64,
    pub noise: bool,
    pub data: [i32; 2],
    pub p: Option<usize>,
    pub p2: Option<usize>,
}
impl Default for Layer {
    fn default() -> Self { Layer { get_map: MapFn::None, mc: 0, zoom: 0, edge: 0, scale: 0, layer_salt: 0, start_salt: 0, start_seed: 0, noise: false, data: [0, 0], p: None, p2: None } }
}

/// The layer stack. Extra (custom entry) layers are appended after L_NUM.
#[derive(Clone)]
pub struct LayerStack {
    pub layers: Vec<Layer>,
    pub entry_1: usize,
    pub entry_4: usize,
    pub entry_16: usize,
    pub entry_64: usize,
    pub entry_256: usize,
    pub ocean_rnd: PerlinNoise,
}

impl LayerStack {
    pub fn set_layer_seed(&mut self, li: usize, world_seed: u64) {
        let l = self.layers[li];
        if let Some(p2) = l.p2 { self.set_layer_seed(p2, world_seed); }
        if let Some(p) = l.p { self.set_layer_seed(p, world_seed); }
        if l.noise {
            let mut s = 0u64;
            set_seed(&mut s, world_seed);
            self.ocean_rnd = perlin_init(&mut s);
        }
        let ls = l.layer_salt;
        let layer = &mut self.layers[li];
        if ls == 0 {
            layer.start_salt = 0;
            layer.start_seed = 0;
        } else if ls == LAYER_INIT_SHA {
            layer.start_salt = get_voronoi_sha(world_seed);
            layer.start_seed = 0;
        } else {
            let mut st = world_seed;
            st = mc_step_seed(st, ls);
            st = mc_step_seed(st, ls);
            st = mc_step_seed(st, ls);
            layer.start_salt = st;
            layer.start_seed = mc_step_seed(st, 0);
        }
    }

    pub fn get_map(&self, li: usize, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let l = &self.layers[li];
        match l.get_map {
            MapFn::Continent => map_continent(l, out, x, z, w, h),
            MapFn::ZoomFuzzy => self.map_zoom(l, out, x, z, w, h, true),
            MapFn::Zoom => self.map_zoom(l, out, x, z, w, h, false),
            MapFn::Land => self.map_land(l, out, x, z, w, h),
            MapFn::Land16 => self.map_land16(l, out, x, z, w, h),
            MapFn::LandB18 => self.map_land_b18(l, out, x, z, w, h),
            MapFn::Island => self.map_island(l, out, x, z, w, h),
            MapFn::Snow => self.map_snow(l, out, x, z, w, h),
            MapFn::Snow16 => self.map_snow16(l, out, x, z, w, h),
            MapFn::Cool => self.map_cool_heat(l, out, x, z, w, h, true),
            MapFn::Heat => self.map_cool_heat(l, out, x, z, w, h, false),
            MapFn::Special => self.map_special(l, out, x, z, w, h),
            MapFn::Mushroom => self.map_mushroom(l, out, x, z, w, h),
            MapFn::DeepOcean => self.map_deep_ocean(l, out, x, z, w, h),
            MapFn::Biome => self.map_biome(l, out, x, z, w, h),
            MapFn::Bamboo => self.map_bamboo(l, out, x, z, w, h),
            MapFn::Noise => self.map_noise(l, out, x, z, w, h),
            MapFn::BiomeEdge => self.map_biome_edge(l, out, x, z, w, h),
            MapFn::Hills => self.map_hills(l, out, x, z, w, h),
            MapFn::River => self.map_river(l, out, x, z, w, h),
            MapFn::Smooth => self.map_smooth(l, out, x, z, w, h),
            MapFn::Sunflower => self.map_sunflower(l, out, x, z, w, h),
            MapFn::Shore => self.map_shore(l, out, x, z, w, h),
            MapFn::SwampRiver => self.map_swamp_river(l, out, x, z, w, h),
            MapFn::RiverMix => self.map_river_mix(l, out, x, z, w, h),
            MapFn::OceanTemp => self.map_ocean_temp(out, x, z, w, h),
            MapFn::OceanMix => self.map_ocean_mix(l, out, x, z, w, h),
            MapFn::Voronoi => self.map_voronoi(l, out, x, z, w, h),
            MapFn::Voronoi114 => self.map_voronoi114(l, out, x, z, w, h),
            MapFn::OceanMixMod => self.map_ocean_mix_mod(l, out, x, z, w, h),
            MapFn::ViableBiome => {
                let err = self.map_biome(l, out, x, z, w, h);
                if err != 0 { return err; }
                crate::finders::viable_biome_check(l.data[0], &out[..(w * h) as usize])
            }
            MapFn::ViableShore => {
                let err = self.map_shore(l, out, x, z, w, h);
                if err != 0 { return err; }
                crate::finders::viable_shore_check(l.data[0], l.data[1], &out[..(w * h) as usize])
            }
            MapFn::None => 1,
        }
    }
    #[inline]
    fn parent(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        match l.p { Some(p) => self.get_map(p, out, x, z, w, h), None => 0 }
    }

    fn map_zoom(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32, fuzzy: bool) -> i32 {
        let px = x >> 1;
        let pz = z >> 1;
        let pw = (((x + w) >> 1) - px + 1) as i64;
        let ph = (((z + h) >> 1) - pz + 1) as i64;
        let err = self.parent(l, out, px, pz, pw as i32, ph as i32);
        if err != 0 { return err; }
        let new_w = pw * 2;
        let bo = (pw * ph) as usize; // buf = out + pW*pH
        let st = l.start_salt as u32;
        let ss = l.start_seed as u32;
        for j in 0..ph {
            let mut idx = (j * 2) * new_w;
            let mut v00 = out[((j) * pw) as usize];
            let mut v01 = out[((j + 1) * pw) as usize];
            let mut i = 0;
            while i < pw {
                let v10 = out[(i + 1 + j * pw) as usize];
                let v11 = out[(i + 1 + (j + 1) * pw) as usize];
                if v00 == v01 && v00 == v10 && v00 == v11 {
                    out[bo + idx as usize] = v00;
                    out[bo + idx as usize + 1] = v00;
                    out[bo + (idx + new_w) as usize] = v00;
                    out[bo + (idx + new_w) as usize + 1] = v00;
                    idx += 2;
                } else {
                    let chunk_x = ((i as i32) + px).wrapping_mul(2);
                    let chunk_z = ((j as i32) + pz).wrapping_mul(2);
                    let mut cs = ss;
                    cs = cs.wrapping_add(chunk_x as u32);
                    cs = cs.wrapping_mul(cs.wrapping_mul(1284865837).wrapping_add(4150755663));
                    cs = cs.wrapping_add(chunk_z as u32);
                    cs = cs.wrapping_mul(cs.wrapping_mul(1284865837).wrapping_add(4150755663));
                    cs = cs.wrapping_add(chunk_x as u32);
                    cs = cs.wrapping_mul(cs.wrapping_mul(1284865837).wrapping_add(4150755663));
                    cs = cs.wrapping_add(chunk_z as u32);
                    out[bo + idx as usize] = v00;
                    out[bo + (idx + new_w) as usize] = if (cs >> 24) & 1 != 0 { v01 } else { v00 };
                    idx += 1;
                    cs = cs.wrapping_mul(cs.wrapping_mul(1284865837).wrapping_add(4150755663));
                    cs = cs.wrapping_add(st);
                    out[bo + idx as usize] = if (cs >> 24) & 1 != 0 { v10 } else { v00 };
                    if fuzzy {
                        cs = cs.wrapping_mul(cs.wrapping_mul(1284865837).wrapping_add(4150755663));
                        cs = cs.wrapping_add(st);
                        let r = (cs >> 24) & 3;
                        out[bo + (idx + new_w) as usize] = match r { 0 => v00, 1 => v10, 2 => v01, _ => v11 };
                    } else {
                        out[bo + (idx + new_w) as usize] = select4(cs, st, v00, v01, v10, v11);
                    }
                    idx += 1;
                }
                i += 1;
                v00 = v10;
                v01 = v11;
            }
        }
        for j in 0..h as i64 {
            let src = bo + ((j + (z & 1) as i64) * new_w + (x & 1) as i64) as usize;
            out.copy_within(src..src + w as usize, (j * w as i64) as usize);
        }
        0
    }

    fn map_land(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        let st = l.start_salt;
        let ss = l.start_seed;
        for j in 0..h as usize {
            let (z0, z1, z2) = (j * pw, (j + 1) * pw, (j + 2) * pw);
            let mut v00 = out[z0];
            let mut vt0 = out[z0 + 1];
            let mut v02 = out[z2];
            let mut vt2 = out[z2 + 1];
            for i in 0..w as usize {
                let v11 = out[z1 + i + 1];
                let v20 = out[z0 + i + 2];
                let v22 = out[z2 + i + 2];
                let mut v = v11;
                match v11 {
                    ocean => {
                        if v00 != 0 || v20 != 0 || v02 != 0 || v22 != 0 {
                            let mut cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                            let mut inc = 0;
                            v = 1;
                            if v00 != ocean { inc += 1; v = v00; cs = mc_step_seed(cs, st); }
                            if v20 != ocean {
                                inc += 1;
                                if inc == 1 || mc_first_is_zero(cs, 2) { v = v20; }
                                cs = mc_step_seed(cs, st);
                            }
                            if v02 != ocean {
                                inc += 1;
                                match inc { 1 => v = v02, 2 => { if mc_first_is_zero(cs, 2) { v = v02; } } _ => { if mc_first_is_zero(cs, 3) { v = v02; } } }
                                cs = mc_step_seed(cs, st);
                            }
                            if v22 != ocean {
                                inc += 1;
                                match inc { 1 => v = v22, 2 => { if mc_first_is_zero(cs, 2) { v = v22; } } 3 => { if mc_first_is_zero(cs, 3) { v = v22; } } _ => { if mc_first_is_zero(cs, 4) { v = v22; } } }
                                cs = mc_step_seed(cs, st);
                            }
                            if v != forest && !mc_first_is_zero(cs, 3) { v = ocean; }
                        }
                    }
                    forest => {}
                    _ => {
                        if v00 == 0 || v20 == 0 || v02 == 0 || v22 == 0 {
                            let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                            if mc_first_is_zero(cs, 5) { v = 0; }
                        }
                    }
                }
                out[i + j * w as usize] = v;
                v00 = vt0; vt0 = v20;
                v02 = vt2; vt2 = v22;
            }
        }
        0
    }

    fn map_land16(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        let st = l.start_salt;
        let ss = l.start_seed;
        for j in 0..h as usize {
            let (z0, z1, z2) = (j * pw, (j + 1) * pw, (j + 2) * pw);
            let mut v00 = out[z0];
            let mut vt0 = out[z0 + 1];
            let mut v02 = out[z2];
            let mut vt2 = out[z2 + 1];
            for i in 0..w as usize {
                let v11 = out[z1 + i + 1];
                let v20 = out[z0 + i + 2];
                let v22 = out[z2 + i + 2];
                let mut v = v11;
                if v11 != 0 || (v00 == 0 && v20 == 0 && v02 == 0 && v22 == 0) {
                    if v11 != 0 && (v00 == 0 || v20 == 0 || v02 == 0 || v22 == 0) {
                        let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                        if mc_first_is_zero(cs, 5) { v = if v == snowy_tundra { frozen_ocean } else { ocean }; }
                    }
                } else {
                    let mut cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    let mut inc = 0;
                    v = 1;
                    if v00 != ocean { inc += 1; v = v00; cs = mc_step_seed(cs, st); }
                    if v20 != ocean {
                        inc += 1;
                        if inc == 1 || mc_first_is_zero(cs, 2) { v = v20; }
                        cs = mc_step_seed(cs, st);
                    }
                    if v02 != ocean {
                        inc += 1;
                        match inc { 1 => v = v02, 2 => { if mc_first_is_zero(cs, 2) { v = v02; } } _ => { if mc_first_is_zero(cs, 3) { v = v02; } } }
                        cs = mc_step_seed(cs, st);
                    }
                    if v22 != ocean {
                        inc += 1;
                        match inc { 1 => v = v22, 2 => { if mc_first_is_zero(cs, 2) { v = v22; } } 3 => { if mc_first_is_zero(cs, 3) { v = v22; } } _ => { if mc_first_is_zero(cs, 4) { v = v22; } } }
                        cs = mc_step_seed(cs, st);
                    }
                    if !mc_first_is_zero(cs, 3) { v = if v == snowy_tundra { frozen_ocean } else { ocean }; }
                }
                out[i + j * w as usize] = v;
                v00 = vt0; vt0 = v20;
                v02 = vt2; vt2 = v22;
            }
        }
        0
    }

    fn map_land_b18(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        let ss = l.start_seed;
        for j in 0..h as usize {
            let (z0, z1, z2) = (j * pw, (j + 1) * pw, (j + 2) * pw);
            let mut v00 = out[z0];
            let mut vt0 = out[z0 + 1];
            let mut v02 = out[z2];
            let mut vt2 = out[z2 + 1];
            for i in 0..w as usize {
                let v11 = out[z1 + i + 1];
                let v20 = out[z0 + i + 2];
                let v22 = out[z2 + i + 2];
                let mut v = v11;
                if v11 == 0 && (v00 != 0 || v02 != 0 || v20 != 0 || v22 != 0) {
                    let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    v = mc_first_int(cs, 3) / 2;
                } else if v11 == 1 && (v00 != 1 || v02 != 1 || v20 != 1 || v22 != 1) {
                    let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    v = 1 - mc_first_int(cs, 5) / 4;
                }
                out[i + j * w as usize] = v;
                v00 = vt0; vt0 = v20;
                v02 = vt2; vt2 = v22;
            }
        }
        0
    }

    fn map_island(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        let ss = l.start_seed;
        for j in 0..h as usize {
            for i in 0..w as usize {
                let v11 = out[i + 1 + (j + 1) * pw];
                out[i + j * w as usize] = v11;
                if v11 == OCEANIC {
                    if out[i + 1 + j * pw] != OCEANIC { continue; }
                    if out[i + 2 + (j + 1) * pw] != OCEANIC { continue; }
                    if out[i + (j + 1) * pw] != OCEANIC { continue; }
                    if out[i + 1 + (j + 2) * pw] != OCEANIC { continue; }
                    let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    if mc_first_is_zero(cs, 2) { out[i + j * w as usize] = 1; }
                }
            }
        }
        0
    }

    fn map_snow16(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        let ss = l.start_seed;
        for j in 0..h as usize {
            for i in 0..w as usize {
                let mut v11 = out[i + 1 + (j + 1) * pw];
                if v11 != ocean {
                    let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    v11 = if mc_first_is_zero(cs, 5) { snowy_tundra } else { plains };
                }
                out[i + j * w as usize] = v11;
            }
        }
        0
    }

    fn map_snow(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        let ss = l.start_seed;
        for j in 0..h as usize {
            for i in 0..w as usize {
                let mut v11 = out[i + 1 + (j + 1) * pw];
                if !is_shallow_ocean(v11) {
                    let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    let r = mc_first_int(cs, 6);
                    v11 = if r == 0 { FREEZING } else if r <= 1 { COLD } else { WARM };
                }
                out[i + j * w as usize] = v11;
            }
        }
        0
    }

    fn map_cool_heat(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32, cool: bool) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        for j in 0..h as usize {
            for i in 0..w as usize {
                let mut v11 = out[i + 1 + (j + 1) * pw];
                let (tgt, a, b, res) = if cool { (WARM, COLD, FREEZING, LUSH) } else { (FREEZING, WARM, LUSH, COLD) };
                if v11 == tgt {
                    let v10 = out[i + 1 + j * pw];
                    let v21 = out[i + 2 + (j + 1) * pw];
                    let v01 = out[i + (j + 1) * pw];
                    let v12 = out[i + 1 + (j + 2) * pw];
                    if is_any4(a, v10, v21, v01, v12) || is_any4(b, v10, v21, v01, v12) { v11 = res; }
                }
                out[i + j * w as usize] = v11;
            }
        }
        0
    }

    fn map_special(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let err = self.parent(l, out, x, z, w, h);
        if err != 0 { return err; }
        let st = l.start_salt;
        let ss = l.start_seed;
        for j in 0..h as usize {
            for i in 0..w as usize {
                let mut v = out[i + j * w as usize];
                if v == OCEANIC { continue; }
                let mut cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                if mc_first_is_zero(cs, 13) {
                    cs = mc_step_seed(cs, st);
                    v |= (((1 + mc_first_int(cs, 15)) as u32) << 8 & 0xf00) as i32;
                    out[i + j * w as usize] = v;
                }
            }
        }
        0
    }

    fn map_mushroom(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        let ss = l.start_seed;
        for j in 0..h as usize {
            for i in 0..w as usize {
                let mut v11 = out[i + 1 + (j + 1) * pw];
                if v11 == 0 && out[i + j * pw] == 0 && out[i + 2 + j * pw] == 0 && out[i + (j + 2) * pw] == 0 && out[i + 2 + (j + 2) * pw] == 0 {
                    let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    if mc_first_is_zero(cs, 100) { v11 = mushroom_fields; }
                }
                out[i + j * w as usize] = v11;
            }
        }
        0
    }

    fn map_deep_ocean(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        for j in 0..h as usize {
            for i in 0..w as usize {
                let mut v11 = out[(i + 1) + (j + 1) * pw];
                if is_shallow_ocean(v11) {
                    let mut oceans = 0;
                    if is_shallow_ocean(out[(i + 1) + j * pw]) { oceans += 1; }
                    if is_shallow_ocean(out[(i + 2) + (j + 1) * pw]) { oceans += 1; }
                    if is_shallow_ocean(out[i + (j + 1) * pw]) { oceans += 1; }
                    if is_shallow_ocean(out[(i + 1) + (j + 2) * pw]) { oceans += 1; }
                    if oceans >= 4 {
                        v11 = match v11 {
                            warm_ocean => deep_warm_ocean, lukewarm_ocean => deep_lukewarm_ocean, ocean => deep_ocean,
                            cold_ocean => deep_cold_ocean, frozen_ocean => deep_frozen_ocean, _ => deep_ocean,
                        };
                    }
                }
                out[i + j * w as usize] = v11;
            }
        }
        0
    }

    fn map_biome(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        const WARM_B: [i32; 6] = [desert, desert, desert, savanna, savanna, plains];
        const LUSH_B: [i32; 6] = [forest, dark_forest, mountains, plains, birch_forest, swamp];
        const COLD_B: [i32; 4] = [forest, mountains, taiga, plains];
        const SNOW_B: [i32; 4] = [snowy_tundra, snowy_tundra, snowy_tundra, snowy_taiga];
        const OLD_B: [i32; 7] = [desert, forest, mountains, swamp, plains, taiga, jungle];
        const OLD_B11: [i32; 6] = [desert, forest, mountains, swamp, plains, taiga];
        let err = self.parent(l, out, x, z, w, h);
        if err != 0 { return err; }
        let mc = l.mc;
        let ss = l.start_seed;
        for j in 0..h as usize {
            for i in 0..w as usize {
                let idx = i + j * w as usize;
                let mut id = out[idx];
                let has_high = id & 0xf00;
                id &= !0xf00;
                let mut v;
                if mc <= MC_1_6 {
                    if id == ocean || id == mushroom_fields { out[idx] = id; continue; }
                    let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    v = if mc <= MC_1_1 { OLD_B11[mc_first_int(cs, 6) as usize] } else { OLD_B[mc_first_int(cs, 7) as usize] };
                    if id != plains && (v != taiga || mc <= MC_1_2) { v = snowy_tundra; }
                } else {
                    if is_oceanic(id) || id == mushroom_fields { out[idx] = id; continue; }
                    let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    v = match id {
                        WARM => if has_high != 0 { if mc_first_is_zero(cs, 3) { badlands_plateau } else { wooded_badlands_plateau } } else { WARM_B[mc_first_int(cs, 6) as usize] },
                        LUSH => if has_high != 0 { jungle } else { LUSH_B[mc_first_int(cs, 6) as usize] },
                        COLD => if has_high != 0 { giant_tree_taiga } else { COLD_B[mc_first_int(cs, 4) as usize] },
                        FREEZING => SNOW_B[mc_first_int(cs, 4) as usize],
                        _ => mushroom_fields,
                    };
                }
                out[idx] = v;
            }
        }
        0
    }

    fn map_noise(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let err = self.parent(l, out, x, z, w, h);
        if err != 0 { return err; }
        let ss = l.start_seed;
        let m = if l.mc <= MC_1_6 { 2 } else { 299999 };
        for j in 0..h as usize {
            for i in 0..w as usize {
                let k = i + j * w as usize;
                if out[k] > 0 {
                    let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    out[k] = mc_first_int(cs, m) + 2;
                } else {
                    out[k] = 0;
                }
            }
        }
        0
    }

    fn map_bamboo(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let err = self.parent(l, out, x, z, w, h);
        if err != 0 { return err; }
        let ss = l.start_seed;
        for j in 0..h as usize {
            for i in 0..w as usize {
                let idx = i + j * w as usize;
                if out[idx] != jungle { continue; }
                let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                if mc_first_is_zero(cs, 10) { out[idx] = bamboo_jungle; }
            }
        }
        0
    }

    fn map_biome_edge(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let mc = l.mc;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        for j in 0..h as usize {
            let (z0, z1, z2) = (j * pw, (j + 1) * pw, (j + 2) * pw);
            for i in 0..w as usize {
                let v11 = out[z1 + i + 1];
                let v10 = out[z0 + i + 1];
                let v21 = out[z1 + i + 2];
                let v01 = out[z1 + i];
                let v12 = out[z2 + i + 1];
                let idx = i + j * w as usize;
                if !replace_edge(out, idx, mc, v10, v21, v01, v12, v11, wooded_badlands_plateau, badlands)
                    && !replace_edge(out, idx, mc, v10, v21, v01, v12, v11, badlands_plateau, badlands)
                    && !replace_edge(out, idx, mc, v10, v21, v01, v12, v11, giant_tree_taiga, taiga)
                {
                    if v11 == desert {
                        out[idx] = if !is_any4(snowy_tundra, v10, v21, v01, v12) { v11 } else { wooded_mountains };
                    } else if v11 == swamp {
                        if !is_any4(desert, v10, v21, v01, v12) && !is_any4(snowy_taiga, v10, v21, v01, v12) && !is_any4(snowy_tundra, v10, v21, v01, v12) {
                            out[idx] = if !is_any4(jungle, v10, v21, v01, v12) && !is_any4(bamboo_jungle, v10, v21, v01, v12) { v11 } else { jungle_edge };
                        } else {
                            out[idx] = plains;
                        }
                    } else {
                        out[idx] = v11;
                    }
                }
            }
        }
        0
    }

    fn map_hills(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let ph = (h + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        let ro = pw * ph; // riv = out + pW*pH
        let err = {
            let (_, riv) = out.split_at_mut(ro);
            self.get_map(l.p2.unwrap(), riv, x - 1, z - 1, w + 2, h + 2)
        };
        if err != 0 { return err; }
        let mc = l.mc;
        let st = l.start_salt;
        let ss = l.start_seed;
        for j in 0..h as usize {
            for i in 0..w as usize {
                let a11 = out[i + 1 + (j + 1) * pw];
                let b11 = out[ro + i + 1 + (j + 1) * pw];
                let idx = i + j * w as usize;
                let mut bn = -1;
                if mc >= MC_1_7 { bn = (b11 - 2) % 29; }
                if bn == 1 && b11 >= 2 && !is_shallow_ocean(a11) {
                    let m = get_mutated(mc, a11);
                    out[idx] = if m > 0 { m } else { a11 };
                } else {
                    let mut cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    if bn == 0 || mc_first_is_zero(cs, 3) {
                        let mut hill = a11;
                        match a11 {
                            desert => hill = desert_hills,
                            forest => hill = wooded_hills,
                            birch_forest => hill = birch_forest_hills,
                            dark_forest => hill = plains,
                            taiga => hill = taiga_hills,
                            giant_tree_taiga => hill = giant_tree_taiga_hills,
                            snowy_taiga => hill = snowy_taiga_hills,
                            plains => {
                                if mc <= MC_1_6 { hill = forest; } else {
                                    cs = mc_step_seed(cs, st);
                                    hill = if mc_first_is_zero(cs, 3) { wooded_hills } else { forest };
                                }
                            }
                            snowy_tundra => hill = snowy_mountains,
                            jungle => hill = jungle_hills,
                            bamboo_jungle => hill = bamboo_jungle_hills,
                            ocean => { if mc >= MC_1_7 { hill = deep_ocean; } }
                            mountains => { if mc >= MC_1_7 { hill = wooded_mountains; } }
                            savanna => hill = savanna_plateau,
                            _ => {
                                if are_similar(mc, a11, wooded_badlands_plateau) {
                                    hill = badlands;
                                } else if is_deep_ocean(a11) {
                                    cs = mc_step_seed(cs, st);
                                    if mc_first_is_zero(cs, 3) {
                                        cs = mc_step_seed(cs, st);
                                        hill = if mc_first_is_zero(cs, 2) { plains } else { forest };
                                    }
                                }
                            }
                        }
                        if bn == 0 && hill != a11 {
                            hill = get_mutated(mc, hill);
                            if hill < 0 { hill = a11; }
                        }
                        if hill != a11 {
                            let a10 = out[i + 1 + j * pw];
                            let a21 = out[i + 2 + (j + 1) * pw];
                            let a01 = out[i + (j + 1) * pw];
                            let a12 = out[i + 1 + (j + 2) * pw];
                            let mut eq = 0;
                            if are_similar(mc, a10, a11) { eq += 1; }
                            if are_similar(mc, a21, a11) { eq += 1; }
                            if are_similar(mc, a01, a11) { eq += 1; }
                            if are_similar(mc, a12, a11) { eq += 1; }
                            out[idx] = if eq >= 3 + (mc <= MC_1_6) as i32 { hill } else { a11 };
                        } else {
                            out[idx] = a11;
                        }
                    } else {
                        out[idx] = a11;
                    }
                }
            }
        }
        0
    }

    fn map_river(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        let mc = l.mc;
        let reduce = |id: i32| if id >= 2 { 2 + (id & 1) } else { id };
        for j in 0..h as usize {
            let (z0, z1, z2) = (j * pw, (j + 1) * pw, (j + 2) * pw);
            for i in 0..w as usize {
                let mut v01 = out[z1 + i];
                let mut v11 = out[z1 + i + 1];
                let mut v21 = out[z1 + i + 2];
                let mut v10 = out[z0 + i + 1];
                let mut v12 = out[z2 + i + 1];
                if mc >= MC_1_7 {
                    v01 = reduce(v01); v11 = reduce(v11); v21 = reduce(v21); v10 = reduce(v10); v12 = reduce(v12);
                } else if v11 == 0 {
                    out[i + j * w as usize] = river;
                    continue;
                }
                out[i + j * w as usize] = if v11 == v01 && v11 == v10 && v11 == v12 && v11 == v21 { -1 } else { river };
            }
        }
        0
    }

    fn map_smooth(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        let ss = l.start_seed;
        for j in 0..h as usize {
            let (z0, z1, z2) = (j * pw, (j + 1) * pw, (j + 2) * pw);
            for i in 0..w as usize {
                let mut v11 = out[z1 + i + 1];
                let v01 = out[z1 + i];
                let v10 = out[z0 + i + 1];
                if v11 != v01 || v11 != v10 {
                    let v21 = out[z1 + i + 2];
                    let v12 = out[z2 + i + 1];
                    if v01 == v21 && v10 == v12 {
                        let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                        v11 = if cs & (1u64 << 24) != 0 { v10 } else { v01 };
                    } else {
                        if v01 == v21 { v11 = v01; }
                        if v10 == v12 { v11 = v10; }
                    }
                }
                out[i + j * w as usize] = v11;
            }
        }
        0
    }

    fn map_sunflower(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let err = self.parent(l, out, x, z, w, h);
        if err != 0 { return err; }
        let ss = l.start_seed;
        for j in 0..h as usize {
            for i in 0..w as usize {
                let k = i + j * w as usize;
                if out[k] == plains {
                    let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                    if mc_first_is_zero(cs, 57) { out[k] = sunflower_plains; }
                }
            }
        }
        0
    }

    fn map_shore(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let pw = (w + 2) as usize;
        let err = self.parent(l, out, x - 1, z - 1, w + 2, h + 2);
        if err != 0 { return err; }
        let mc = l.mc;
        for j in 0..h as usize {
            let (z0, z1, z2) = (j * pw, (j + 1) * pw, (j + 2) * pw);
            for i in 0..w as usize {
                let mut v11 = out[z1 + i + 1];
                let v10 = out[z0 + i + 1];
                let v21 = out[z1 + i + 2];
                let v01 = out[z1 + i];
                let v12 = out[z2 + i + 1];
                let idx = i + j * w as usize;
                if v11 == mushroom_fields {
                    out[idx] = if is_any4(ocean, v10, v21, v01, v12) { mushroom_field_shore } else { v11 };
                    continue;
                }
                if mc <= MC_1_0 { out[idx] = v11; continue; }
                if mc <= MC_1_6 {
                    if v11 == mountains {
                        if v10 != mountains || v21 != mountains || v01 != mountains || v12 != mountains { v11 = mountain_edge; }
                    } else if v11 != ocean && v11 != river && v11 != swamp && is_any4(ocean, v10, v21, v01, v12) {
                        v11 = beach;
                    }
                    out[idx] = v11;
                } else if get_category(mc, v11) == jungle {
                    if is_all4_jfto(mc, v10, v21, v01, v12) {
                        out[idx] = if is_any4_oceanic(v10, v21, v01, v12) { beach } else { v11 };
                    } else {
                        out[idx] = jungle_edge;
                    }
                } else if v11 == mountains || v11 == wooded_mountains {
                    replace_ocean(out, idx, v10, v21, v01, v12, v11, stone_shore);
                } else if is_snowy(v11) {
                    replace_ocean(out, idx, v10, v21, v01, v12, v11, snowy_beach);
                } else if v11 == badlands || v11 == wooded_badlands_plateau {
                    if !is_any4_oceanic(v10, v21, v01, v12) {
                        out[idx] = if is_mesa(v10) && is_mesa(v21) && is_mesa(v01) && is_mesa(v12) { v11 } else { desert };
                    } else {
                        out[idx] = v11;
                    }
                } else if v11 != ocean && v11 != deep_ocean && v11 != river && v11 != swamp {
                    out[idx] = if is_any4_oceanic(v10, v21, v01, v12) { beach } else { v11 };
                } else {
                    out[idx] = v11;
                }
            }
        }
        0
    }

    fn map_swamp_river(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let err = self.parent(l, out, x, z, w, h);
        if err != 0 { return err; }
        let ss = l.start_seed;
        for j in 0..h as usize {
            for i in 0..w as usize {
                let k = i + j * w as usize;
                let mut v = out[k];
                if v != swamp && v != jungle && v != jungle_hills { continue; }
                let cs = get_chunk_seed(ss, i as i32 + x, j as i32 + z);
                if mc_first_is_zero(cs, if v == swamp { 6 } else { 8 }) { v = river; }
                out[k] = v;
            }
        }
        0
    }

    fn map_river_mix(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let err = self.parent(l, out, x, z, w, h);
        if err != 0 { return err; }
        let len = (w as i64 * h as i64) as usize;
        let mc = l.mc;
        let err = {
            let (_, buf) = out.split_at_mut(len);
            self.get_map(l.p2.unwrap(), buf, x, z, w, h)
        };
        if err != 0 { return err; }
        for idx in 0..len {
            let mut v = out[idx];
            if out[len + idx] == river && v != ocean && (mc <= MC_1_6 || !is_oceanic(v)) {
                v = if v == snowy_tundra { frozen_river } else if v == mushroom_fields || v == mushroom_field_shore { mushroom_field_shore } else { river };
            }
            out[idx] = v;
        }
        0
    }

    fn map_ocean_temp(&self, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let rnd = &self.ocean_rnd;
        for j in 0..h as i64 {
            for i in 0..w as i64 {
                let tmp = sample_perlin(rnd, (i + x as i64) as f64 / 8.0, (j + z as i64) as f64 / 8.0, 0.0, 0.0, 0.0);
                out[(i + j * w as i64) as usize] = if tmp > 0.4 { warm_ocean } else if tmp > 0.2 { lukewarm_ocean } else if tmp < -0.4 { frozen_ocean } else if tmp < -0.2 { cold_ocean } else { ocean };
            }
        }
        0
    }

    fn map_ocean_mix(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let err = self.get_map(l.p2.unwrap(), out, x, z, w, h);
        if err != 0 { return err; }
        let (mut lx0, mut lx1, mut lz0, mut lz1) = (0i32, w, 0i32, h);
        for j in 0..h {
            let jcentre = j - 8 > 0 && j + 9 < h;
            for i in 0..w {
                if jcentre && i - 8 > 0 && i + 9 < w { continue; }
                let oid = out[(i + j * w) as usize];
                if oid == warm_ocean || oid == frozen_ocean {
                    if i - 8 < lx0 { lx0 = i - 8; }
                    if i + 9 > lx1 { lx1 = i + 9; }
                    if j - 8 < lz0 { lz0 = j - 8; }
                    if j + 9 > lz1 { lz1 = j + 9; }
                }
            }
        }
        let lo = (w * h) as usize; // land = out + w*h
        let lw = lx1 - lx0;
        let lh = lz1 - lz0;
        let err = {
            let (_, land) = out.split_at_mut(lo);
            self.parent(l, land, x + lx0, z + lz0, lw, lh)
        };
        if err != 0 { return err; }
        let land = |out: &[i32], a: i32, b: i32| out[lo + ((a - lx0) + (b - lz0) * lw) as usize];
        for j in 0..h {
            for i in 0..w {
                let land_id = land(out, i, j);
                let mut ocean_id = out[(i + j * w) as usize];
                if !is_oceanic(land_id) { out[(i + j * w) as usize] = land_id; continue; }
                let mut replace = 0;
                if ocean_id == warm_ocean { replace = lukewarm_ocean; }
                if ocean_id == frozen_ocean { replace = cold_ocean; }
                if replace != 0 {
                    let mut done = false;
                    let mut ii = -8;
                    'outer: while ii <= 8 {
                        let mut jj = -8;
                        while jj <= 8 {
                            if !is_oceanic(land(out, i + ii, j + jj)) {
                                out[(i + j * w) as usize] = replace;
                                done = true;
                                break 'outer;
                            }
                            jj += 4;
                        }
                        ii += 4;
                    }
                    if done { continue; }
                }
                if land_id == deep_ocean {
                    ocean_id = match ocean_id { lukewarm_ocean => deep_lukewarm_ocean, ocean => deep_ocean, cold_ocean => deep_cold_ocean, frozen_ocean => deep_frozen_ocean, o => o };
                }
                out[(i + j * w) as usize] = ocean_id;
            }
        }
        0
    }

    fn map_ocean_mix_mod(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        self.get_map(l.p2.unwrap(), out, x, z, w, h);
        let n = (w * h) as usize;
        let otyp: Vec<i32> = out[..n].to_vec();
        self.parent(l, out, x, z, w, h);
        for k in 0..n {
            let land_id = out[k];
            if !is_oceanic(land_id) { continue; }
            let mut oid = otyp[k];
            if land_id == deep_ocean {
                oid = match oid { lukewarm_ocean => deep_lukewarm_ocean, ocean => deep_ocean, cold_ocean => deep_cold_ocean, frozen_ocean => deep_frozen_ocean, o => o };
            }
            out[k] = oid;
        }
        0
    }

    fn map_voronoi(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let x = x - 2;
        let z = z - 2;
        let px = x >> 2;
        let pz = z >> 2;
        let pw = ((x + w) >> 2) - px + 2;
        let ph = ((z + h) >> 2) - pz + 2;
        if l.p.is_some() {
            let err = self.parent(l, out, px, pz, pw, ph);
            if err != 0 { return err; }
        }
        let so = (w as i64 * h as i64) as usize;
        let n = (pw * ph) as usize;
        out.copy_within(0..n, so);
        let (o, src) = out.split_at_mut(so);
        map_voronoi_plane(l.start_salt, o, src, x, z, w, h, 0, px, pz, pw, ph);
        0
    }

    fn map_voronoi114(&self, l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let (xx, zz) = (x - 2, z - 2);
        let px = xx >> 2;
        let pz = zz >> 2;
        let pw = ((xx + w) >> 2) - px + 2;
        let ph = ((zz + h) >> 2) - pz + 2;
        if l.p.is_some() {
            let err = self.parent(l, out, px, pz, pw, ph);
            if err != 0 { return err; }
        }
        voronoi114(l.start_salt, l.start_seed, out, x, z, w, h)
    }
}

/// 1.14-style voronoi zoom on a buffer already holding the 1:4 parent area.
pub fn voronoi114(st: u64, ss: u64, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        let x = x - 2;
        let z = z - 2;
        let px = x >> 2;
        let pz = z >> 2;
        let pw = (((x + w) >> 2) - px + 2) as i64;
        let ph = (((z + h) >> 2) - pz + 2) as i64;
        let bo = (pw * ph) as usize;
        for pj in 0..ph - 1 {
            let mut v00 = out[(pj * pw) as usize];
            let mut v01 = out[((pj + 1) * pw) as usize];
            let pjz = pz + pj as i32;
            let j4 = pjz * 4 - z;
            let mut pi = 0;
            while pi < pw - 1 {
                let pix = px + pi as i32;
                let i4 = pix * 4 - x;
                let v10 = out[(pi + 1 + pj * pw) as usize];
                let v11 = out[(pi + 1 + (pj + 1) * pw) as usize];
                if v00 == v01 && v00 == v10 && v00 == v11 {
                    for jj in 0..4 {
                        let j = j4 + jj;
                        if j < 0 || j >= h { continue; }
                        for ii in 0..4 {
                            let i = i4 + ii;
                            if i < 0 || i >= w { continue; }
                            out[bo + (j as i64 * w as i64 + i as i64) as usize] = v00;
                        }
                    }
                } else {
                    let f = |cs: u64| ((mc_first_int(cs, 1024) - 512) * 36) as i64;
                    let mut cs = get_chunk_seed(ss, (pi as i32 + px) * 4, (pj as i32 + pz) * 4);
                    let da1 = f(cs); cs = mc_step_seed(cs, st); let da2 = f(cs);
                    cs = get_chunk_seed(ss, (pi as i32 + px + 1) * 4, (pj as i32 + pz) * 4);
                    let db1 = f(cs) + 40 * 1024; cs = mc_step_seed(cs, st); let db2 = f(cs);
                    cs = get_chunk_seed(ss, (pi as i32 + px) * 4, (pj as i32 + pz + 1) * 4);
                    let dc1 = f(cs); cs = mc_step_seed(cs, st); let dc2 = f(cs) + 40 * 1024;
                    cs = get_chunk_seed(ss, (pi as i32 + px + 1) * 4, (pj as i32 + pz + 1) * 4);
                    let dd1 = f(cs) + 40 * 1024; cs = mc_step_seed(cs, st); let dd2 = f(cs) + 40 * 1024;
                    for jj in 0..4 {
                        let j = j4 + jj;
                        if j < 0 || j >= h { continue; }
                        let mj = (10240 * jj) as i64;
                        let sja = (mj - da2) * (mj - da2);
                        let sjb = (mj - db2) * (mj - db2);
                        let sjc = (mj - dc2) * (mj - dc2);
                        let sjd = (mj - dd2) * (mj - dd2);
                        for ii in 0..4 {
                            let i = i4 + ii;
                            if i < 0 || i >= w { continue; }
                            let mi = (10240 * ii) as i64;
                            let da = (mi - da1) * (mi - da1) + sja;
                            let db = (mi - db1) * (mi - db1) + sjb;
                            let dc = (mi - dc1) * (mi - dc1) + sjc;
                            let dd = (mi - dd1) * (mi - dd1) + sjd;
                            let v = if da < db && da < dc && da < dd { v00 } else if db < da && db < dc && db < dd { v10 } else if dc < da && dc < db && dc < dd { v01 } else { v11 };
                            out[bo + (j as i64 * w as i64 + i as i64) as usize] = v;
                        }
                    }
                }
                pi += 1;
                v00 = v10;
                v01 = v11;
            }
        }
        let n = (w as i64 * h as i64) as usize;
        out.copy_within(bo..bo + n, 0);
        0
    }

#[inline] fn is_any4(id: i32, a: i32, b: i32, c: i32, d: i32) -> bool { id == a || id == b || id == c || id == d }
#[inline] fn select4(mut cs: u32, st: u32, v00: i32, v01: i32, v10: i32, v11: i32) -> i32 {
    let cv00 = (v00 == v10) as i32 + (v00 == v01) as i32 + (v00 == v11) as i32;
    let cv10 = (v10 == v01) as i32 + (v10 == v11) as i32;
    let cv01 = (v01 == v11) as i32;
    if cv00 > cv10 && cv00 > cv01 { v00 }
    else if cv10 > cv00 { v10 }
    else if cv01 > cv00 { v01 }
    else {
        cs = cs.wrapping_mul(cs.wrapping_mul(1284865837).wrapping_add(4150755663));
        cs = cs.wrapping_add(st);
        match (cs >> 24) & 3 { 0 => v00, 1 => v10, 2 => v01, _ => v11 }
    }
}
fn replace_edge(out: &mut [i32], idx: usize, mc: i32, v10: i32, v21: i32, v01: i32, v12: i32, id: i32, base: i32, edge: i32) -> bool {
    if id != base { return false; }
    out[idx] = if are_similar(mc, v10, base) && are_similar(mc, v21, base) && are_similar(mc, v01, base) && are_similar(mc, v12, base) { id } else { edge };
    true
}
fn replace_ocean(out: &mut [i32], idx: usize, v10: i32, v21: i32, v01: i32, v12: i32, id: i32, rep: i32) -> bool {
    if is_oceanic(id) { return false; }
    out[idx] = if is_oceanic(v10) || is_oceanic(v21) || is_oceanic(v01) || is_oceanic(v12) { rep } else { id };
    true
}
fn is_all4_jfto(mc: i32, a: i32, b: i32, c: i32, d: i32) -> bool {
    let f = |v: i32| get_category(mc, v) == jungle || v == forest || v == taiga || is_oceanic(v);
    f(a) && f(b) && f(c) && f(d)
}
fn is_any4_oceanic(a: i32, b: i32, c: i32, d: i32) -> bool { is_oceanic(a) || is_oceanic(b) || is_oceanic(c) || is_oceanic(d) }

fn map_continent(l: &Layer, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
    let ss = l.start_seed;
    for j in 0..h as i64 {
        for i in 0..w as i64 {
            let cs = get_chunk_seed(ss, (i as i32).wrapping_add(x), (j as i32).wrapping_add(z));
            out[(j * w as i64 + i) as usize] = mc_first_is_zero(cs, 10) as i32;
        }
    }
    if x > -w && x <= 0 && z > -h && z <= 0 {
        out[(-(z as i64) * w as i64 - x as i64) as usize] = 1;
    }
    0
}

#[inline]
fn get_voronoi_cell(sha: u64, a: i32, b: i32, c: i32) -> (i32, i32, i32) {
    let mut s = sha;
    s = mc_step_seed(s, a as i64 as u64);
    s = mc_step_seed(s, b as i64 as u64);
    s = mc_step_seed(s, c as i64 as u64);
    s = mc_step_seed(s, a as i64 as u64);
    s = mc_step_seed(s, b as i64 as u64);
    s = mc_step_seed(s, c as i64 as u64);
    let x = ((((s >> 24) & 1023) as i64 - 512) * 36) as i32;
    s = mc_step_seed(s, sha);
    let y = ((((s >> 24) & 1023) as i64 - 512) * 36) as i32;
    s = mc_step_seed(s, sha);
    let z = ((((s >> 24) & 1023) as i64 - 512) * 36) as i32;
    (x, y, z)
}

pub fn map_voronoi_plane(sha: u64, out: &mut [i32], src: &[i32], x: i32, z: i32, w: i32, h: i32, y: i32, px: i32, pz: i32, pw: i32, ph: i32) {
    let x = x - 2;
    let y = y - 2;
    let z = z - 2;
    let (mut c000, mut c001, mut c100, mut c101) = ((0, 0, 0), (0, 0, 0), (0, 0, 0), (0, 0, 0));
    for pj in 0..ph - 1 {
        let mut v00 = src[(pj as i64 * pw as i64) as usize];
        let mut v10 = src[((pj + 1) as i64 * pw as i64) as usize];
        let pjz = pz + pj;
        let j4 = pjz * 4 - z;
        let mut prev_skip = true;
        for pi in 0..pw - 1 {
            let v01 = src[(pj as i64 * pw as i64 + (pi + 1) as i64) as usize];
            let v11 = src[((pj + 1) as i64 * pw as i64 + (pi + 1) as i64) as usize];
            let pix = px + pi;
            let i4 = pix * 4 - x;
            if v00 == v01 && v00 == v10 && v00 == v11 {
                for jj in 0..4 {
                    let j = j4 + jj;
                    if j < 0 || j >= h { continue; }
                    for ii in 0..4 {
                        let i = i4 + ii;
                        if i < 0 || i >= w { continue; }
                        out[(j as i64 * w as i64 + i as i64) as usize] = v00;
                    }
                }
                prev_skip = true;
                continue;
            }
            if prev_skip {
                c000 = get_voronoi_cell(sha, pix, y - 1, pjz);
                c001 = get_voronoi_cell(sha, pix, y, pjz);
                c100 = get_voronoi_cell(sha, pix, y - 1, pjz + 1);
                c101 = get_voronoi_cell(sha, pix, y, pjz + 1);
                prev_skip = false;
            }
            let c010 = get_voronoi_cell(sha, pix + 1, y - 1, pjz);
            let c011 = get_voronoi_cell(sha, pix + 1, y, pjz);
            let c110 = get_voronoi_cell(sha, pix + 1, y - 1, pjz + 1);
            let c111 = get_voronoi_cell(sha, pix + 1, y, pjz + 1);
            for jj in 0..4 {
                let j = j4 + jj;
                if j < 0 || j >= h { continue; }
                for ii in 0..4 {
                    let i = i4 + ii;
                    if i < 0 || i >= w { continue; }
                    const A: i64 = 40 * 1024;
                    const B: i64 = 20 * 1024;
                    let dx = (ii * 10 * 1024) as i64;
                    let dz = (jj * 10 * 1024) as i64;
                    let mut dmin = u64::MAX;
                    let mut v = v00;
                    let dist = |c: (i32, i32, i32), ax: i64, by: i64, az: i64| -> u64 {
                        let r1 = c.0 as i64 - ax + dx;
                        let r2 = c.1 as i64 + by;
                        let r3 = c.2 as i64 - az + dz;
                        (r1.wrapping_mul(r1) as u64).wrapping_add(r2.wrapping_mul(r2) as u64).wrapping_add(r3.wrapping_mul(r3) as u64)
                    };
                    let d = dist(c000, 0, B, 0); if d < dmin { dmin = d; }
                    let d = dist(c001, 0, -B, 0); if d < dmin { dmin = d; }
                    let d = dist(c010, A, B, 0); if d < dmin { dmin = d; v = v01; }
                    let d = dist(c011, A, -B, 0); if d < dmin { dmin = d; v = v01; }
                    let d = dist(c100, 0, B, A); if d < dmin { dmin = d; v = v10; }
                    let d = dist(c101, 0, -B, A); if d < dmin { dmin = d; v = v10; }
                    let d = dist(c110, A, B, A); if d < dmin { dmin = d; v = v11; }
                    let d = dist(c111, A, -B, A); if d < dmin { v = v11; }
                    out[(j as i64 * w as i64 + i as i64) as usize] = v;
                }
            }
            c000 = c010; c100 = c110; c001 = c011; c101 = c111;
            v00 = v01;
            v10 = v11;
        }
    }
}

pub fn get_voronoi_sha(seed: u64) -> u64 {
    const K: [u32; 64] = [
        0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
        0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
        0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
        0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
        0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
        0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
        0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
        0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
    ];
    const B: [u32; 8] = [0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19];
    let mut m = [0u32; 64];
    m[0] = (seed as u32).swap_bytes();
    m[1] = ((seed >> 32) as u32).swap_bytes();
    m[2] = 0x80000000;
    m[15] = 0x40;
    for i in 16..64 {
        m[i] = m[i - 7].wrapping_add(m[i - 16]);
        let x = m[i - 15];
        m[i] = m[i].wrapping_add(rotr32(x, 7) ^ rotr32(x, 18) ^ (x >> 3));
        let x = m[i - 2];
        m[i] = m[i].wrapping_add(rotr32(x, 17) ^ rotr32(x, 19) ^ (x >> 10));
    }
    let mut a = B;
    for i in 0..64 {
        let mut x = a[7].wrapping_add(K[i]).wrapping_add(m[i]);
        x = x.wrapping_add(rotr32(a[4], 6) ^ rotr32(a[4], 11) ^ rotr32(a[4], 25));
        x = x.wrapping_add((a[4] & a[5]) ^ (!a[4] & a[6]));
        let mut y = rotr32(a[0], 2) ^ rotr32(a[0], 13) ^ rotr32(a[0], 22);
        y = y.wrapping_add((a[0] & a[1]) ^ (a[0] & a[2]) ^ (a[1] & a[2]));
        a[7] = a[6]; a[6] = a[5]; a[5] = a[4];
        a[4] = a[3].wrapping_add(x);
        a[3] = a[2]; a[2] = a[1]; a[1] = a[0];
        a[0] = x.wrapping_add(y);
    }
    let a0 = a[0].wrapping_add(B[0]);
    let a1 = a[1].wrapping_add(B[1]);
    (a0.swap_bytes() as u64) | ((a1.swap_bytes() as u64) << 32)
}

pub fn voronoi_access_3d(sha: u64, x: i32, y: i32, z: i32) -> (i32, i32, i32) {
    let (x, y, z) = (x - 2, y - 2, z - 2);
    let (px, py, pz) = (x >> 2, y >> 2, z >> 2);
    let (dx, dy, dz) = ((x & 3) * 10240, (y & 3) * 10240, (z & 3) * 10240);
    let (mut ax, mut ay, mut az) = (0, 0, 0);
    let mut dmin = u64::MAX;
    for i in 0..8 {
        let (bx, by, bz) = (((i & 4) != 0) as i32, ((i & 2) != 0) as i32, ((i & 1) != 0) as i32);
        let (cx, cy, cz) = (px + bx, py + by, pz + bz);
        let (mut rx, mut ry, mut rz) = get_voronoi_cell(sha, cx, cy, cz);
        rx += dx - 40 * 1024 * bx;
        ry += dy - 40 * 1024 * by;
        rz += dz - 40 * 1024 * bz;
        let sq = |r: i32| (r as i64 as u64).wrapping_mul(r as i64 as u64);
        let d = sq(rx).wrapping_add(sq(ry)).wrapping_add(sq(rz));
        if d < dmin { dmin = d; ax = cx; ay = cy; az = cz; }
    }
    (ax, ay, az)
}
