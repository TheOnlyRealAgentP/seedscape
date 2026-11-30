//! Generator: one world (version, dimension, seed) across all biome systems
//! (port of cubiomes generator.c).
use crate::biomenoise::*;
use crate::ids::*;
use crate::layers::*;
use crate::noise::sample_octave_amp;

pub const LARGE_BIOMES: u32 = 1;
pub const NO_BETA_OCEAN: u32 = 2;

#[derive(Clone)]
pub struct Generator {
    pub mc: i32,
    pub dim: i32,
    pub flags: u32,
    pub seed: u64,
    pub sha: u64,
    pub ls: LayerStack,
    pub entry: Option<usize>,
    pub bn: BiomeNoise,
    pub bnb: BiomeNoiseBeta,
    pub nn: NetherNoise,
    pub en: EndNoise,
}

fn setup_layer(ls: &mut LayerStack, li: usize, map: MapFn, mc: i32, zoom: i32, edge: i32, saltbase: u64, p: Option<usize>, p2: Option<usize>) -> Option<usize> {
    let l = &mut ls.layers[li];
    l.get_map = map;
    l.mc = mc;
    l.zoom = zoom;
    l.edge = edge;
    l.scale = 0;
    l.layer_salt = if saltbase == 0 || saltbase == LAYER_INIT_SHA { saltbase } else { crate::rng::get_layer_salt(saltbase) };
    l.start_salt = 0;
    l.start_seed = 0;
    l.noise = false;
    l.data = [0, 0];
    l.p = p;
    l.p2 = p2;
    Some(li)
}
fn setup_scale(ls: &mut LayerStack, li: usize, scale: i32) {
    ls.layers[li].scale = scale;
    let (p, p2, zoom) = (ls.layers[li].p, ls.layers[li].p2, ls.layers[li].zoom);
    if let Some(p) = p { setup_scale(ls, p, scale * zoom); }
    if let Some(p2) = p2 { setup_scale(ls, p2, scale * zoom); }
}

#[allow(unused_assignments)]
pub fn setup_layer_stack(mc: i32, large: bool) -> LayerStack {
    let large = large && mc >= MC_1_3;
    let mut g = LayerStack { layers: vec![Layer::default(); L_NUM], entry_1: 0, entry_4: 0, entry_16: 0, entry_64: 0, entry_256: 0, ocean_rnd: Default::default() };
    let s = &mut g;
    use MapFn::{Continent, ZoomFuzzy, Zoom, Land, Land16, LandB18, Island, Snow, Snow16, Cool, Heat, Special, Mushroom, DeepOcean, Biome, Bamboo, Noise, BiomeEdge, Hills, River, Smooth, Sunflower, Shore, SwampRiver, RiverMix, OceanTemp, OceanMix, Voronoi, Voronoi114};
    let mut p;
    let map_land;
    if mc == MC_B1_8 {
        map_land = LandB18;
        p = setup_layer(s, L_CONTINENT_4096, Continent, mc, 1, 0, 1, None, None);
        p = setup_layer(s, L_ZOOM_4096, ZoomFuzzy, mc, 2, 3, 2000, p, None);
        p = setup_layer(s, L_LAND_4096, map_land, mc, 1, 2, 1, p, None);
        p = setup_layer(s, L_ZOOM_2048, Zoom, mc, 2, 3, 2001, p, None);
        p = setup_layer(s, L_LAND_2048, map_land, mc, 1, 2, 2, p, None);
        p = setup_layer(s, L_ZOOM_1024, Zoom, mc, 2, 3, 2002, p, None);
        p = setup_layer(s, L_LAND_1024_A, map_land, mc, 1, 2, 3, p, None);
        p = setup_layer(s, L_ZOOM_512, Zoom, mc, 2, 3, 2003, p, None);
        p = setup_layer(s, L_LAND_512, map_land, mc, 1, 2, 3, p, None);
        p = setup_layer(s, L_ZOOM_256, Zoom, mc, 2, 3, 2004, p, None);
        p = setup_layer(s, L_LAND_256, map_land, mc, 1, 2, 3, p, None);
        p = setup_layer(s, L_BIOME_256, Biome, mc, 1, 0, 200, p, None);
        p = setup_layer(s, L_ZOOM_128, Zoom, mc, 2, 3, 1000, p, None);
        p = setup_layer(s, L_ZOOM_64, Zoom, mc, 2, 3, 1001, p, None);
        p = setup_layer(s, L_NOISE_256, Noise, mc, 1, 0, 100, Some(L_LAND_256), None);
    } else if mc <= MC_1_6 {
        map_land = Land16;
        p = setup_layer(s, L_CONTINENT_4096, Continent, mc, 1, 0, 1, None, None);
        p = setup_layer(s, L_ZOOM_2048, ZoomFuzzy, mc, 2, 3, 2000, p, None);
        p = setup_layer(s, L_LAND_2048, map_land, mc, 1, 2, 1, p, None);
        p = setup_layer(s, L_ZOOM_1024, Zoom, mc, 2, 3, 2001, p, None);
        p = setup_layer(s, L_LAND_1024_A, map_land, mc, 1, 2, 2, p, None);
        p = setup_layer(s, L_SNOW_1024, Snow16, mc, 1, 2, 2, p, None);
        p = setup_layer(s, L_ZOOM_512, Zoom, mc, 2, 3, 2002, p, None);
        p = setup_layer(s, L_LAND_512, map_land, mc, 1, 2, 3, p, None);
        p = setup_layer(s, L_ZOOM_256, Zoom, mc, 2, 3, 2003, p, None);
        p = setup_layer(s, L_LAND_256, map_land, mc, 1, 2, 4, p, None);
        p = setup_layer(s, L_MUSHROOM_256, Mushroom, mc, 1, 2, 5, p, None);
        p = setup_layer(s, L_BIOME_256, Biome, mc, 1, 0, 200, p, None);
        p = setup_layer(s, L_ZOOM_128, Zoom, mc, 2, 3, 1000, p, None);
        p = setup_layer(s, L_ZOOM_64, Zoom, mc, 2, 3, 1001, p, None);
        p = setup_layer(s, L_NOISE_256, Noise, mc, 1, 0, 100, Some(L_MUSHROOM_256), None);
    } else {
        map_land = Land;
        p = setup_layer(s, L_CONTINENT_4096, Continent, mc, 1, 0, 1, None, None);
        p = setup_layer(s, L_ZOOM_2048, ZoomFuzzy, mc, 2, 3, 2000, p, None);
        p = setup_layer(s, L_LAND_2048, map_land, mc, 1, 2, 1, p, None);
        p = setup_layer(s, L_ZOOM_1024, Zoom, mc, 2, 3, 2001, p, None);
        p = setup_layer(s, L_LAND_1024_A, map_land, mc, 1, 2, 2, p, None);
        p = setup_layer(s, L_LAND_1024_B, map_land, mc, 1, 2, 50, p, None);
        p = setup_layer(s, L_LAND_1024_C, map_land, mc, 1, 2, 70, p, None);
        p = setup_layer(s, L_ISLAND_1024, Island, mc, 1, 2, 2, p, None);
        p = setup_layer(s, L_SNOW_1024, Snow, mc, 1, 2, 2, p, None);
        p = setup_layer(s, L_LAND_1024_D, map_land, mc, 1, 2, 3, p, None);
        p = setup_layer(s, L_COOL_1024, Cool, mc, 1, 2, 2, p, None);
        p = setup_layer(s, L_HEAT_1024, Heat, mc, 1, 2, 2, p, None);
        p = setup_layer(s, L_SPECIAL_1024, Special, mc, 1, 2, 3, p, None);
        p = setup_layer(s, L_ZOOM_512, Zoom, mc, 2, 3, 2002, p, None);
        p = setup_layer(s, L_ZOOM_256, Zoom, mc, 2, 3, 2003, p, None);
        p = setup_layer(s, L_LAND_256, map_land, mc, 1, 2, 4, p, None);
        p = setup_layer(s, L_MUSHROOM_256, Mushroom, mc, 1, 2, 5, p, None);
        p = setup_layer(s, L_DEEP_OCEAN_256, DeepOcean, mc, 1, 2, 4, p, None);
        p = setup_layer(s, L_BIOME_256, Biome, mc, 1, 0, 200, p, None);
        if mc >= MC_1_14 { p = setup_layer(s, L_BAMBOO_256, Bamboo, mc, 1, 0, 1001, p, None); }
        p = setup_layer(s, L_ZOOM_128, Zoom, mc, 2, 3, 1000, p, None);
        p = setup_layer(s, L_ZOOM_64, Zoom, mc, 2, 3, 1001, p, None);
        p = setup_layer(s, L_BIOME_EDGE_64, BiomeEdge, mc, 1, 2, 1000, p, None);
        p = setup_layer(s, L_RIVER_INIT_256, Noise, mc, 1, 0, 100, Some(L_DEEP_OCEAN_256), None);
    }
    if mc <= MC_1_0 {
    } else if mc <= MC_1_12 {
        p = setup_layer(s, L_ZOOM_128_HILLS, Zoom, mc, 2, 3, 0, p, None);
        p = setup_layer(s, L_ZOOM_64_HILLS, Zoom, mc, 2, 3, 0, p, None);
    } else {
        p = setup_layer(s, L_ZOOM_128_HILLS, Zoom, mc, 2, 3, 1000, p, None);
        p = setup_layer(s, L_ZOOM_64_HILLS, Zoom, mc, 2, 3, 1001, p, None);
    }
    if mc <= MC_1_0 {
        p = setup_layer(s, L_ZOOM_32, Zoom, mc, 2, 3, 1000, Some(L_ZOOM_64), None);
        p = setup_layer(s, L_LAND_32, map_land, mc, 1, 2, 3, p, None);
        p = setup_layer(s, L_SHORE_16, Shore, mc, 1, 2, 1000, p, None);
        p = setup_layer(s, L_ZOOM_16, Zoom, mc, 2, 3, 1001, p, None);
        p = setup_layer(s, L_ZOOM_8, Zoom, mc, 2, 3, 1002, p, None);
        p = setup_layer(s, L_ZOOM_4, Zoom, mc, 2, 3, 1003, p, None);
        setup_layer(s, L_SMOOTH_4, Smooth, mc, 1, 2, 1000, p, None);
        p = setup_layer(s, L_ZOOM_128_RIVER, Zoom, mc, 2, 3, 1000, Some(L_NOISE_256), None);
        p = setup_layer(s, L_ZOOM_64_RIVER, Zoom, mc, 2, 3, 1001, p, None);
        p = setup_layer(s, L_ZOOM_32_RIVER, Zoom, mc, 2, 3, 1002, p, None);
        p = setup_layer(s, L_ZOOM_16_RIVER, Zoom, mc, 2, 3, 1003, p, None);
        p = setup_layer(s, L_ZOOM_8_RIVER, Zoom, mc, 2, 3, 1004, p, None);
        p = setup_layer(s, L_ZOOM_4_RIVER, Zoom, mc, 2, 3, 1005, p, None);
        p = setup_layer(s, L_RIVER_4, River, mc, 1, 2, 1, p, None);
        setup_layer(s, L_SMOOTH_4_RIVER, Smooth, mc, 1, 2, 1000, p, None);
    } else if mc <= MC_1_6 {
        p = setup_layer(s, L_HILLS_64, Hills, mc, 1, 2, 1000, Some(L_ZOOM_64), Some(L_ZOOM_64_HILLS));
        p = setup_layer(s, L_ZOOM_32, Zoom, mc, 2, 3, 1000, p, None);
        p = setup_layer(s, L_LAND_32, map_land, mc, 1, 2, 3, p, None);
        p = setup_layer(s, L_ZOOM_16, Zoom, mc, 2, 3, 1001, p, None);
        p = setup_layer(s, L_SHORE_16, Shore, mc, 1, 2, 1000, p, None);
        p = setup_layer(s, L_SWAMP_RIVER_16, SwampRiver, mc, 1, 0, 1000, p, None);
        p = setup_layer(s, L_ZOOM_8, Zoom, mc, 2, 3, 1002, p, None);
        p = setup_layer(s, L_ZOOM_4, Zoom, mc, 2, 3, 1003, p, None);
        if large {
            p = setup_layer(s, L_ZOOM_LARGE_A, Zoom, mc, 2, 3, 1004, p, None);
            p = setup_layer(s, L_ZOOM_LARGE_B, Zoom, mc, 2, 3, 1005, p, None);
        }
        setup_layer(s, L_SMOOTH_4, Smooth, mc, 1, 2, 1000, p, None);
        p = setup_layer(s, L_ZOOM_128_RIVER, Zoom, mc, 2, 3, 1000, Some(L_NOISE_256), None);
        p = setup_layer(s, L_ZOOM_64_RIVER, Zoom, mc, 2, 3, 1001, p, None);
        p = setup_layer(s, L_ZOOM_32_RIVER, Zoom, mc, 2, 3, 1002, p, None);
        p = setup_layer(s, L_ZOOM_16_RIVER, Zoom, mc, 2, 3, 1003, p, None);
        p = setup_layer(s, L_ZOOM_8_RIVER, Zoom, mc, 2, 3, 1004, p, None);
        p = setup_layer(s, L_ZOOM_4_RIVER, Zoom, mc, 2, 3, 1005, p, None);
        if large {
            p = setup_layer(s, L_ZOOM_L_RIVER_A, Zoom, mc, 2, 3, 1006, p, None);
            p = setup_layer(s, L_ZOOM_L_RIVER_B, Zoom, mc, 2, 3, 1007, p, None);
        }
        p = setup_layer(s, L_RIVER_4, River, mc, 1, 2, 1, p, None);
        setup_layer(s, L_SMOOTH_4_RIVER, Smooth, mc, 1, 2, 1000, p, None);
    } else {
        p = setup_layer(s, L_HILLS_64, Hills, mc, 1, 2, 1000, Some(L_BIOME_EDGE_64), Some(L_ZOOM_64_HILLS));
        p = setup_layer(s, L_SUNFLOWER_64, Sunflower, mc, 1, 0, 1001, p, None);
        p = setup_layer(s, L_ZOOM_32, Zoom, mc, 2, 3, 1000, p, None);
        p = setup_layer(s, L_LAND_32, map_land, mc, 1, 2, 3, p, None);
        p = setup_layer(s, L_ZOOM_16, Zoom, mc, 2, 3, 1001, p, None);
        p = setup_layer(s, L_SHORE_16, Shore, mc, 1, 2, 1000, p, None);
        p = setup_layer(s, L_ZOOM_8, Zoom, mc, 2, 3, 1002, p, None);
        p = setup_layer(s, L_ZOOM_4, Zoom, mc, 2, 3, 1003, p, None);
        if large {
            p = setup_layer(s, L_ZOOM_LARGE_A, Zoom, mc, 2, 3, 1004, p, None);
            p = setup_layer(s, L_ZOOM_LARGE_B, Zoom, mc, 2, 3, 1005, p, None);
        }
        setup_layer(s, L_SMOOTH_4, Smooth, mc, 1, 2, 1000, p, None);
        p = setup_layer(s, L_ZOOM_128_RIVER, Zoom, mc, 2, 3, 1000, Some(L_RIVER_INIT_256), None);
        p = setup_layer(s, L_ZOOM_64_RIVER, Zoom, mc, 2, 3, 1001, p, None);
        p = setup_layer(s, L_ZOOM_32_RIVER, Zoom, mc, 2, 3, 1000, p, None);
        p = setup_layer(s, L_ZOOM_16_RIVER, Zoom, mc, 2, 3, 1001, p, None);
        p = setup_layer(s, L_ZOOM_8_RIVER, Zoom, mc, 2, 3, 1002, p, None);
        p = setup_layer(s, L_ZOOM_4_RIVER, Zoom, mc, 2, 3, 1003, p, None);
        if large && mc == MC_1_7 {
            p = setup_layer(s, L_ZOOM_L_RIVER_A, Zoom, mc, 2, 3, 1004, p, None);
            p = setup_layer(s, L_ZOOM_L_RIVER_B, Zoom, mc, 2, 3, 1005, p, None);
        }
        p = setup_layer(s, L_RIVER_4, River, mc, 1, 2, 1, p, None);
        setup_layer(s, L_SMOOTH_4_RIVER, Smooth, mc, 1, 2, 1000, p, None);
    }
    p = setup_layer(s, L_RIVER_MIX_4, RiverMix, mc, 1, 0, 100, Some(L_SMOOTH_4), Some(L_SMOOTH_4_RIVER));
    if mc <= MC_1_12 {
        p = setup_layer(s, L_VORONOI_1, Voronoi114, mc, 4, 3, 10, p, None);
    } else {
        p = setup_layer(s, L_OCEAN_TEMP_256, OceanTemp, mc, 1, 0, 2, None, None);
        s.layers[L_OCEAN_TEMP_256].noise = true;
        p = setup_layer(s, L_ZOOM_128_OCEAN, Zoom, mc, 2, 3, 2001, p, None);
        p = setup_layer(s, L_ZOOM_64_OCEAN, Zoom, mc, 2, 3, 2002, p, None);
        p = setup_layer(s, L_ZOOM_32_OCEAN, Zoom, mc, 2, 3, 2003, p, None);
        p = setup_layer(s, L_ZOOM_16_OCEAN, Zoom, mc, 2, 3, 2004, p, None);
        p = setup_layer(s, L_ZOOM_8_OCEAN, Zoom, mc, 2, 3, 2005, p, None);
        let _ = setup_layer(s, L_ZOOM_4_OCEAN, Zoom, mc, 2, 3, 2006, p, None);
        p = setup_layer(s, L_OCEAN_MIX_4, OceanMix, mc, 1, 17, 100, Some(L_RIVER_MIX_4), Some(L_ZOOM_4_OCEAN));
        p = if mc <= MC_1_14 {
            setup_layer(s, L_VORONOI_1, Voronoi114, mc, 4, 3, 10, p, None)
        } else {
            setup_layer(s, L_VORONOI_1, Voronoi, mc, 4, 3, LAYER_INIT_SHA, p, None)
        };
    }
    s.entry_1 = p.unwrap();
    s.entry_4 = if mc <= MC_1_12 { L_RIVER_MIX_4 } else { L_OCEAN_MIX_4 };
    if large {
        s.entry_16 = L_ZOOM_4;
        s.entry_64 = if mc <= MC_1_6 { L_SWAMP_RIVER_16 } else { L_SHORE_16 };
        s.entry_256 = if mc <= MC_1_6 { L_HILLS_64 } else { L_SUNFLOWER_64 };
    } else if mc >= MC_1_1 {
        s.entry_16 = if mc <= MC_1_6 { L_SWAMP_RIVER_16 } else { L_SHORE_16 };
        s.entry_64 = if mc <= MC_1_6 { L_HILLS_64 } else { L_SUNFLOWER_64 };
        s.entry_256 = if mc <= MC_1_14 { L_BIOME_256 } else { L_BAMBOO_256 };
    } else {
        s.entry_16 = L_ZOOM_16;
        s.entry_64 = L_ZOOM_64;
        s.entry_256 = L_BIOME_256;
    }
    let e1 = s.entry_1;
    setup_scale(s, e1, 1);
    g
}

fn get_max_area(ls: &LayerStack, li: Option<usize>, mut ax: i32, mut az: i32, maxx: &mut i32, maxz: &mut i32, siz: &mut usize) {
    let l = match li { Some(i) => &ls.layers[i], None => return };
    ax += l.edge;
    az += l.edge;
    if l.p2.is_some() || l.zoom != 1 { *siz += (ax * az) as usize; }
    if ax > *maxx { *maxx = ax; }
    if az > *maxz { *maxz = az; }
    if l.zoom == 2 { ax >>= 1; az >>= 1; } else if l.zoom == 4 { ax >>= 2; az >>= 2; }
    get_max_area(ls, l.p, ax, az, maxx, maxz, siz);
    if l.p2.is_some() { get_max_area(ls, l.p2, ax, az, maxx, maxz, siz); }
}
pub fn get_min_layer_cache_size(ls: &LayerStack, li: usize, sx: i32, sz: i32) -> usize {
    let (mut mx, mut mz) = (sx, sz);
    let mut buf = 0usize;
    get_max_area(ls, Some(li), sx, sz, &mut mx, &mut mz, &mut buf);
    buf + mx as usize * mz as usize
}

impl Generator {
    pub fn new(mc: i32, flags: u32) -> Generator {
        let ls = if mc >= MC_B1_8 && mc <= MC_1_17 { setup_layer_stack(mc, flags & LARGE_BIOMES != 0) }
            else { LayerStack { layers: vec![], entry_1: 0, entry_4: 0, entry_16: 0, entry_64: 0, entry_256: 0, ocean_rnd: Default::default() } };
        Generator {
            mc, dim: DIM_UNDEF, flags, seed: 0, sha: 0, ls, entry: None,
            bn: BiomeNoise::new(mc), bnb: BiomeNoiseBeta::new(mc), nn: Default::default(), en: Default::default(),
        }
    }
    pub fn apply_seed(&mut self, dim: i32, seed: u64) {
        self.dim = dim;
        self.seed = seed;
        self.sha = 0;
        if dim == DIM_OVERWORLD {
            if self.mc <= MC_B1_7 {
                self.bnb.set_seed(seed);
            } else if self.mc <= MC_1_17 {
                let e = self.entry.unwrap_or(self.ls.entry_1);
                self.ls.set_layer_seed(e, seed);
            } else {
                self.bn.set_seed(seed, self.flags & LARGE_BIOMES != 0);
            }
        } else if dim == DIM_NETHER && self.mc >= MC_1_16_1 {
            self.nn = set_nether_seed(seed);
        } else if dim == DIM_END && self.mc >= MC_1_9 {
            self.en = set_end_seed(self.mc, seed);
        }
        if self.mc >= MC_1_15 {
            if self.mc <= MC_1_17 && dim == DIM_OVERWORLD && self.entry.is_none() {
                self.sha = self.ls.layers[self.ls.entry_1].start_salt;
            } else {
                self.sha = get_voronoi_sha(seed);
            }
        }
    }
    pub fn layer_for_scale(&self, scale: i32) -> Option<usize> {
        if self.mc > MC_1_17 { return None; }
        match scale { 0 => self.entry, 1 => Some(self.ls.entry_1), 4 => Some(self.ls.entry_4), 16 => Some(self.ls.entry_16), 64 => Some(self.ls.entry_64), 256 => Some(self.ls.entry_256), _ => None }
    }
    pub fn min_cache_size(&self, scale: i32, mut sx: i32, mut sy: i32, mut sz: i32) -> usize {
        if sy == 0 { sy = 1; }
        let mut len = sx as usize * sz as usize * sy as usize;
        if self.mc <= MC_B1_7 && scale <= 4 && self.flags & NO_BETA_OCEAN == 0 {
            let cellwidth = scale >> 1;
            let smin = sx.min(sz);
            let slen = ((smin >> (2 >> cellwidth)) + 1) * 2 + 1;
            len += slen as usize * 10; // sizeof(SeaLevelColumnNoiseBeta) in ints (unused: columns live separately)
        } else if self.mc >= MC_B1_8 && self.mc <= MC_1_17 && self.dim == DIM_OVERWORLD {
            let e = match self.layer_for_scale(scale) { Some(e) => e, None => return 0 };
            let len2d = get_min_layer_cache_size(&self.ls, e, sx, sz);
            len += len2d - (sx as usize * sz as usize);
        } else if (self.mc >= MC_1_18 || self.dim != DIM_OVERWORLD) && scale <= 1 {
            sx = ((sx + 3) >> 2) + 2;
            sy = ((sy + 3) >> 2) + 2;
            sz = ((sz + 3) >> 2) + 2;
            len += sx as usize * sy as usize * sz as usize;
        }
        len
    }
    pub fn gen_area(&self, li: usize, out: &mut [i32], x: i32, z: i32, w: i32, h: i32) -> i32 {
        for v in &mut out[..(w as usize * h as usize)] { *v = 0; }
        self.ls.get_map(li, out, x, z, w, h)
    }
    pub fn gen_biomes(&self, cache: &mut [i32], r: Range) -> i32 {
        if self.dim == DIM_OVERWORLD {
            if self.mc >= MC_B1_8 && self.mc <= MC_1_17 {
                let e = match self.layer_for_scale(r.scale) { Some(e) => e, None => return -1 };
                let err = self.gen_area(e, cache, r.x, r.z, r.sx, r.sz);
                if err != 0 { return err; }
                let n = r.sx as usize * r.sz as usize;
                for k in 1..r.sy.max(0) as usize { cache.copy_within(0..n, k * n); }
                return 0;
            } else if self.mc >= MC_1_18 {
                return self.bn.gen_scaled(cache, r, self.sha);
            } else {
                let err = if self.flags & NO_BETA_OCEAN != 0 {
                    gen_biome_noise_beta_scaled(&self.bnb, None, cache, r)
                } else {
                    let snb = init_surface_noise_beta(self.seed);
                    gen_biome_noise_beta_scaled(&self.bnb, Some(&snb), cache, r)
                };
                if err != 0 { return err; }
                let n = r.sx as usize * r.sz as usize;
                for k in 1..r.sy.max(0) as usize { cache.copy_within(0..n, k * n); }
                return 0;
            }
        } else if self.dim == DIM_NETHER {
            return gen_nether_scaled(&self.nn, cache, r, self.mc, self.sha);
        } else if self.dim == DIM_END {
            return gen_end_scaled(&self.en, cache, r, self.mc, self.sha);
        }
        1
    }
    pub fn alloc_cache(&self, r: Range) -> Vec<i32> {
        vec![0; self.min_cache_size(r.scale, r.sx, r.sy, r.sz).max(1)]
    }
    pub fn biome_at(&self, scale: i32, x: i32, y: i32, z: i32) -> i32 {
        let r = Range { scale, x, z, sx: 1, sz: 1, y, sy: 1 };
        let mut ids = self.alloc_cache(r);
        if self.gen_biomes(&mut ids, r) == 0 { ids[0] } else { none }
    }

    pub fn map_approx_height(&self, y: &mut [f32], mut ids: Option<&mut [i32]>, sn: &SurfaceNoise, x: i32, z: i32, w: i32, h: i32) -> i32 {
        if self.dim == DIM_NETHER { return 127; }
        if self.dim == DIM_END {
            if self.mc <= MC_1_8 { return 1; }
            return map_end_surface_height(y, &self.en, sn, x, z, w, h, 4, 0);
        }
        if self.mc >= MC_1_18 {
            if self.bn.nptype != -1 && self.bn.nptype != NP_DEPTH { return 1; }
            for j in 0..h {
                for i in 0..w {
                    let mut np = [0i64; 6];
                    let id = self.bn.sample(Some(&mut np), x + i, 0, z + j, None, 0);
                    if let Some(ids) = ids.as_deref_mut() { ids[(j * w + i) as usize] = id; }
                    y[(j * w + i) as usize] = (np[NP_DEPTH as usize] as f64 / 76.0) as f32;
                }
            }
            return 0;
        } else if self.mc <= MC_B1_7 {
            let snb = init_surface_noise_beta(self.seed);
            for j in 0..h {
                for i in 0..w {
                    let sx = (x + i) * 4 + 2;
                    let sz = (z + j) * 4 + 2;
                    y[(j * w + i) as usize] = approx_surface_beta(&self.bnb, &snb, sx, sz) as f32;
                }
            }
            return 0;
        }
        const K: [f32; 25] = [
            3.302044127, 4.104975761, 4.545454545, 4.104975761, 3.302044127,
            4.104975761, 6.194967155, 8.333333333, 6.194967155, 4.104975761,
            4.545454545, 8.333333333, 50.00000000, 8.333333333, 4.545454545,
            4.104975761, 6.194967155, 8.333333333, 6.194967155, 4.104975761,
            3.302044127, 4.104975761, 4.545454545, 4.104975761, 3.302044127,
        ];
        let n = (w * h) as usize;
        let mut depth = vec![0f64; n];
        let mut scale = vec![0f64; n];
        let r = Range { scale: 4, x: x - 2, z: z - 2, sx: w + 5, sz: h + 5, y: 0, sy: 1 };
        let mut cache = self.alloc_cache(r);
        self.gen_biomes(&mut cache, r);
        for j in 0..h {
            for i in 0..w {
                let (mut wt, mut ws, mut wd) = (0f64, 0f64, 0f64);
                let id0 = cache[((j + 2) * r.sx + (i + 2)) as usize];
                let (d0, _s0) = get_biome_depth_and_scale(id0).map(|(d, s, _)| (d, s)).unwrap_or((0.0, 0.0));
                for jj in 0..5 {
                    for ii in 0..5 {
                        let id = cache[((j + jj) * r.sx + (i + ii)) as usize];
                        let (d, s) = get_biome_depth_and_scale(id).map(|(d, s, _)| (d, s)).unwrap_or((0.0, 0.0));
                        let mut weight = (K[(jj * 5 + ii) as usize] as f64 / (d + 2.0)) as f32;
                        if d > d0 { weight = (weight as f64 * 0.5) as f32; }
                        ws += s * weight as f64;
                        wd += d * weight as f64;
                        wt += weight as f64;
                    }
                }
                ws /= wt;
                wd /= wt;
                ws = ws * 0.9 + 0.1;
                wd = (wd * 4.0 - 1.0) / 8.0;
                ws = 96.0 / ws;
                wd *= 17. / 64.;
                depth[(j * w + i) as usize] = wd;
                scale[(j * w + i) as usize] = ws;
                if let Some(ids) = ids.as_deref_mut() { ids[(j * w + i) as usize] = id0; }
            }
        }
        for j in 0..h {
            for i in 0..w {
                let (px, pz) = (x + i, z + j);
                let mut off = sample_octave_amp(&sn.octdepth, (px * 200) as f64, 10.0, (pz * 200) as f64, 1.0, 0.0, true);
                off *= 65535. / 8000.;
                if off < 0.0 { off = -0.3 * off; }
                off = off * 3.0 - 2.0;
                if off > 1.0 { off = 1.0; }
                off *= 17. / 64.;
                if off < 0.0 { off *= 1. / 28.; } else { off *= 1. / 40.; }
                let (mut vmin, mut vmax) = (0f64, 0f64);
                let (mut ytest, mut ymin, mut ymax) = (8i32, 0i32, 32i32);
                loop {
                    let mut v = [0f64; 2];
                    for k in 0..2 {
                        let py = ytest + k;
                        let mut n0 = sample_surface_noise(sn, px, py, pz);
                        let mut fall = 1.0 - 2.0 * py as f64 / 32.0 + off - 0.46875;
                        fall = scale[(j * w + i) as usize] * (fall + depth[(j * w + i) as usize]);
                        n0 += if fall > 0.0 { 4.0 * fall } else { fall };
                        v[k as usize] = n0;
                        if n0 >= 0.0 && py > ymin { ymin = py; vmin = n0; }
                        if n0 < 0.0 && py < ymax { ymax = py; vmax = n0; }
                    }
                    let mut dy = v[0] / (v[0] - v[1]);
                    dy = if dy <= 0.0 { dy.floor() } else { dy.ceil() };
                    ytest += dy as i32;
                    if ytest <= ymin { ytest = ymin + 1; }
                    if ytest >= ymax { ytest = ymax - 1; }
                    if ymax - ymin <= 1 { break; }
                }
                y[(j * w + i) as usize] = (8.0 * (vmin / (vmin - vmax) + ymin as f64)) as f32;
            }
        }
        0
    }
}
