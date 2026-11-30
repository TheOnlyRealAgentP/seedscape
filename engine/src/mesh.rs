//! Chunk pipeline after terrain: structure buildings, snow/ice, view cuts, then meshing with
//! block models into three atlas layers (opaque, cut-out, translucent), plus a faint "ghost"
//! layer for the X-ray view (natural ground drawn as outlines).
use crate::biome::Kind;
use crate::blocks::{Registry, AIR, LAVA, WATER};
use crate::data::{Data, Tint};
use crate::models::{Models, DV};
use crate::structures::{BlockAccess, Structures};
use crate::world::{Chunk, World, A, W};
use serde_json::Value;

pub struct Layer {
    pub p: Vec<f32>,
    pub uv: Vec<f32>,
    pub c: Vec<f32>,
    pub i: Vec<u32>,
}
pub struct Output {
    pub layers: [Layer; 4],
    pub heights: Vec<i16>,
    pub sky: u32,
}

const AO: [f32; 4] = [0.5, 0.68, 0.84, 1.0];
const CUT_DEPTH: i32 = 40;
#[inline]
fn lin(v: f32) -> f32 {
    v.max(0.0).powf(2.2)
}

/// Kind of a block for meshing: 0 air, 1 opaque cube, 2 water, 3 lava, 4 other model.
pub struct Kinds {
    k: Vec<u8>,
}
impl Kinds {
    pub fn new() -> Self {
        Kinds { k: vec![] }
    }
    pub fn of(&mut self, d: &Data, reg: &Registry, m: &mut Models, id: u16) -> u8 {
        let i = id as usize;
        if i < self.k.len() && self.k[i] != 255 {
            return self.k[i];
        }
        if self.k.len() <= i {
            self.k.resize(i + 1, 255);
        }
        let n = reg.name(id);
        let k = if reg.is_air(id) { 0 } else if n == "minecraft:water" || n == "minecraft:bubble_column" { 2 } else if n == "minecraft:lava" { 3 } else {
            let b = m.get(d, reg, id);
            if b.empty { 0 } else if b.occl { 1 } else { 4 }
        };
        self.k[i] = k;
        k
    }
}

struct Access<'a> {
    ch: &'a mut Chunk,
    col_any: &'a mut Vec<i32>,
    kinds: &'a [u8],
    bx: i32,
    bz: i32,
    world: &'a mut World,
}
impl<'a> Access<'a> {
    fn rescan(&mut self, c: usize) {
        let mut y = self.ch.top() - 1;
        while y >= self.ch.min_y {
            let b = self.ch.blocks[((y - self.ch.min_y) * A) as usize + c];
            if !self.is_air(b) {
                break;
            }
            y -= 1;
        }
        self.col_any[c] = y;
    }
    fn is_air(&self, b: u16) -> bool {
        b == AIR || self.kinds.get(b as usize).map(|k| *k == 0).unwrap_or(false)
    }
}
impl<'a> BlockAccess for Access<'a> {
    fn get(&self, x: i32, y: i32, z: i32) -> u16 {
        self.ch.get(x - self.bx, y, z - self.bz)
    }
    fn set(&mut self, x: i32, y: i32, z: i32, b: u16) {
        let (lx, lz) = (x - self.bx, z - self.bz);
        if lx < -1 || lx > 16 || lz < -1 || lz > 16 || y < self.ch.min_y || y >= self.ch.top() {
            return;
        }
        self.ch.set(lx, y, lz, b);
        let c = ((lz + 1) * W + (lx + 1)) as usize;
        if b != AIR {
            if y > self.col_any[c] {
                self.col_any[c] = y;
            }
        } else if y >= self.col_any[c] {
            self.rescan(c);
        }
    }
    fn height(&mut self, x: i32, z: i32) -> i32 {
        let (lx, lz) = (x - self.bx, z - self.bz);
        if lx < -1 || lx > 16 || lz < -1 || lz > 16 {
            return self.world.base_height(x, z, false);
        }
        self.col_any[((lz + 1) * W + (lx + 1)) as usize] + 1
    }
    fn in_box(&self, x: i32, z: i32) -> bool {
        x >= self.bx - 1 && x <= self.bx + 16 && z >= self.bz - 1 && z <= self.bz + 16
    }
}

#[allow(clippy::too_many_arguments)]
pub fn build(d: &Data, reg: &mut Registry, models: &mut Models, kinds: &mut Kinds, structs: &mut Structures, world: &mut World, cx: i32, cz: i32, cut: Option<i32>, pieces: &[Value], xray_mode: u8) -> Output {
    let xray = xray_mode != 0;
    let mut ch = world.fill(cx, cz);
    crate::features::apply(d, reg, world, &mut ch);
    let (bx, bz) = (cx * 16, cz * 16);
    let (min_y, top) = (ch.min_y, ch.top());
    let top = if world.kind == Kind::Nether { top.min(128) } else { top };

    // ---- structures ----
    let mut col_any = vec![min_y - 1; A as usize];
    let kind_of_all = |kinds: &mut Kinds, reg: &Registry, models: &mut Models| -> Vec<u8> { (0..reg.states.len()).map(|i| kinds.of(d, reg, models, i as u16)).collect() };
    let mut kv = kind_of_all(kinds, reg, models);
    let rescan_all = |ch: &Chunk, kv: &[u8], col_any: &mut Vec<i32>| {
        for c in 0..A as usize {
            let mut y = top - 1;
            while y >= min_y && kv.get(ch.blocks[((y - min_y) * A) as usize + c] as usize).copied().unwrap_or(1) == 0 {
                y -= 1;
            }
            col_any[c] = y;
        }
    };
    rescan_all(&ch, &kv, &mut col_any);
    if !pieces.is_empty() {
        // simplified terrain adaptation: clear ground inside rigid pieces and fill under them
        let dirt = reg.get("minecraft:dirt", &[]);
        let netherrack = reg.get("minecraft:netherrack", &[]);
        for pc in pieces {
            let adapt = pc.get("adapt").and_then(|x| x.as_str()).unwrap_or("none");
            let rigid = pc.get("rigid").and_then(|x| x.as_bool()).unwrap_or(true);
            if !rigid || !(adapt == "beard_thin" || adapt == "beard_box") {
                continue;
            }
            let bb: Vec<i32> = pc.get("bb").and_then(|x| x.as_array()).map(|a| a.iter().map(|v| v.as_i64().unwrap_or(0) as i32).collect()).unwrap_or_default();
            if bb.len() < 6 {
                continue;
            }
            let l = bb[1] + pc.get("gd").and_then(|x| x.as_i64()).unwrap_or(1) as i32;
            for x in (bb[0] - 2).max(bx - 1)..=(bb[3] + 2).min(bx + 16) {
                for z in (bb[2] - 2).max(bz - 1)..=(bb[5] + 2).min(bz + 16) {
                    let dd = 0.max(bb[0] - x).max(x - bb[3]).max(bb[2] - z).max(z - bb[5]);
                    let (lx, lz) = (x - bx, z - bz);
                    let up = if dd == 0 { bb[4].min(l + 11) } else { l + if dd == 1 { 5 } else { 2 } };
                    let down = if dd == 0 { 12 } else if dd == 1 { 5 } else { 2 };
                    let mut top_block = None;
                    let mut y = top - 1;
                    while y >= min_y {
                        let b = ch.get(lx, y, lz);
                        if kv.get(b as usize).copied().unwrap_or(1) == 1 {
                            top_block = Some(b);
                            break;
                        }
                        y -= 1;
                    }
                    for y in l..=up.min(top - 1) {
                        let b = ch.get(lx, y, lz);
                        let k = kv.get(b as usize).copied().unwrap_or(1);
                        if k == 1 || k == 4 {
                            ch.set(lx, y, lz, AIR);
                        }
                    }
                    let fill = if world.kind == Kind::Nether { netherrack } else { dirt };
                    let surf = top_block.filter(|b| { let n = reg.name(*b); !(n.contains("stone") || n.contains("deepslate") || n.contains("tuff")) }).unwrap_or(fill);
                    let surf_soil = { let n = reg.name(surf); n.contains("grass") || n.contains("podzol") || n.contains("mycelium") || n.contains("path") };
                    let mut y = l - 1;
                    while y >= l - down && y >= min_y {
                        let b = ch.get(lx, y, lz);
                        if kv.get(b as usize).copied().unwrap_or(1) == 1 {
                            break;
                        }
                        ch.set(lx, y, lz, if y == l - 1 { surf } else if surf_soil { dirt } else { surf });
                        y -= 1;
                    }
                }
            }
        }
        kv = kind_of_all(kinds, reg, models);
        rescan_all(&ch, &kv, &mut col_any);
        {
            let mut acc = Access { ch: &mut ch, col_any: &mut col_any, kinds: &kv, bx, bz, world: &mut *world };
            structs.place(d, reg, pieces, &mut acc);
        }
        kv = kind_of_all(kinds, reg, models);
        rescan_all(&ch, &kv, &mut col_any);
    }

    // ---- tints per column; snow and ice where it's cold (the game's last decoration step) ----
    let fallback = Tint { grass: 0x91bd59, foliage: 0x77ab2f, water: 0x3f76e4, sky: 0x78a7ff, temp: 0.8 };
    let mut tints = vec![fallback; 256];
    let snow = reg.get("minecraft:snow", &[("layers".into(), "1".into())]);
    let ice = reg.get("minecraft:ice", &[]);
    for lz in 0..16 {
        for lx in 0..16 {
            let c = ((lz + 1) * W + (lx + 1)) as usize;
            let y = col_any[c];
            let b = world.block_biome(bx + lx, y.max(min_y), bz + lz);
            let t = *d.tints.get(crate::biome::name_of(b)).unwrap_or(&fallback);
            tints[(lz * 16 + lx) as usize] = t;
            if world.kind != Kind::Overworld || y < min_y || y >= top - 1 {
                continue;
            }
            let temp = t.temp - (y - 80).max(0) as f32 * 0.00125;
            if temp >= 0.15 {
                continue;
            }
            let blk = ch.get(lx, y, lz);
            let k = kv.get(blk as usize).copied().unwrap_or(1);
            let name = reg.name(blk).to_string();
            if k == 2 {
                if name == "minecraft:water" {
                    ch.set(lx, y, lz, ice);
                }
            } else if k == 1 || name.ends_with("leaves") {
                ch.set(lx, y + 1, lz, snow);
                if name == "minecraft:grass_block" || name == "minecraft:podzol" || name == "minecraft:mycelium" {
                    let nb = reg.get(&name, &[("snowy".into(), "true".into())]);
                    ch.set(lx, y, lz, nb);
                }
            }
        }
    }
    kv = kind_of_all(kinds, reg, models);

    // ---- views: Y cut, or remove the Nether roof ----
    let ch_top = ch.top();
    if let Some(cy) = cut {
        let cy = cy.min(top - 1);
        for y in (cy + 1).max(min_y)..ch_top {
            let s = ((y - min_y) * A) as usize;
            for v in &mut ch.blocks[s..s + A as usize] {
                *v = AIR;
            }
        }
    } else if world.kind == Kind::Nether {
        for c in 0..A as usize {
            let mut cyv = min_y - 1;
            let mut y = (top - 1).min(118);
            while y > min_y {
                if kv[ch.blocks[((y - min_y) * A) as usize + c] as usize] == 0 {
                    cyv = y;
                    break;
                }
                y -= 1;
            }
            if cyv < min_y {
                cyv = 40;
            }
            for y in (cyv + 1)..ch_top {
                ch.blocks[((y - min_y) * A) as usize + c] = AIR;
            }
        }
    } else if top < ch_top {
        for y in top..ch_top {
            let s = ((y - min_y) * A) as usize;
            for v in &mut ch.blocks[s..s + A as usize] {
                *v = AIR;
            }
        }
    }
    rescan_all(&ch, &kv, &mut col_any);

    // ---- heights and the band of layers worth meshing ----
    let mut heights = vec![0i16; 256];
    let (mut lo, mut hi) = (i32::MAX, i32::MIN);
    for lz in -1..=16 {
        for lx in -1..=16 {
            let c = ((lz + 1) * W + (lx + 1)) as usize;
            let y = col_any[c];
            if (0..16).contains(&lx) && (0..16).contains(&lz) {
                heights[(lz * 16 + lx) as usize] = y as i16;
                hi = hi.max(y);
            }
            let mut t = y;
            while t >= min_y && kv[ch.blocks[((t - min_y) * A) as usize + c] as usize] != 1 {
                t -= 1;
            }
            lo = lo.min(t.max(min_y));
        }
    }
    if lo == i32::MAX {
        lo = min_y;
    }
    let y_lo = match cut { Some(c) => (c - CUT_DEPTH).max(min_y), None => if xray { min_y } else { (lo - 3).max(min_y) } };
    let y_hi = (hi + 1).min(ch_top - 1);

    // ---- X-ray: natural ground becomes a faint outline (class 1), water and small plants vanish
    // (class 2), so ores, lava and buried structures show through ----
    let mut class = vec![0u8; kv.len()];
    let mut kv = kv;
    let kv_full = kv.clone();
    if xray {
        for (i, c) in class.iter_mut().enumerate() {
            *c = crate::features::xray_class(d, reg, world, i as u16, kv_full[i], xray_mode == 2);
            if *c != 0 {
                kv[i] = 0;
            }
        }
    }

    // ---- meshing ----
    let kind_at = |ch: &Chunk, x: i32, y: i32, z: i32| -> u8 {
        if y < min_y {
            return 1;
        }
        if y >= ch_top {
            return 0;
        }
        let (x, z) = (x.clamp(-1, 16), z.clamp(-1, 16));
        kv[ch.blocks[ch.idx(x, y, z)] as usize]
    };
    let solid = |ch: &Chunk, x: i32, y: i32, z: i32| -> i32 { if kind_at(ch, x, y, z) == 1 { 1 } else { 0 } };
    let ao_at = |ch: &Chunk, x: i32, y: i32, z: i32, n: [i32; 3], c: [i32; 3]| -> f32 {
        let (ox, oy, oz) = (x + n[0], y + n[1], z + n[2]);
        let (dx, dy, dz) = (c[0] * 2 - 1, c[1] * 2 - 1, c[2] * 2 - 1);
        let (a, b, cc) = if n[1] != 0 {
            (solid(ch, ox + dx, oy, oz), solid(ch, ox, oy, oz + dz), solid(ch, ox + dx, oy, oz + dz))
        } else if n[0] != 0 {
            (solid(ch, ox, oy + dy, oz), solid(ch, ox, oy, oz + dz), solid(ch, ox, oy + dy, oz + dz))
        } else {
            (solid(ch, ox + dx, oy, oz), solid(ch, ox, oy + dy, oz), solid(ch, ox + dx, oy + dy, oz))
        };
        AO[if a == 1 && b == 1 { 0 } else { (3 - (a + b + cc)) as usize }]
    };
    let mut layers: [Layer; 4] = [0, 1, 2, 3].map(|_| Layer { p: vec![], uv: vec![], c: vec![], i: vec![] });
    let slot_uv = |name: &str| -> [f32; 4] {
        let s = *d.tex.get(name).unwrap_or(&0) as u32;
        let (cell, pad) = (d.cell.max(16) as f32, d.pad as f32);
        let (cols, w, h) = (d.cols.max(1), d.cols as f32 * cell, d.rows as f32 * cell);
        let (col, row) = ((s % cols) as f32, (s / cols) as f32);
        let (x0, y0) = (col * cell + pad, row * cell + pad);
        [(x0 + 0.02) / w, (y0 + 0.02) / h, (x0 + 15.98) / w, (y0 + 15.98) / h]
    };
    let (wuv, luv) = (slot_uv("water_still"), slot_uv("lava_still"));
    const FL: [(usize, [[f32; 3]; 4]); 6] = [
        (1, [[0., 1., 0.], [0., 1., 1.], [1., 1., 1.], [1., 1., 0.]]), (0, [[0., 0., 1.], [0., 0., 0.], [1., 0., 0.], [1., 0., 1.]]),
        (2, [[1., 1., 0.], [1., 0., 0.], [0., 0., 0.], [0., 1., 0.]]), (3, [[0., 1., 1.], [0., 0., 1.], [1., 0., 1.], [1., 1., 1.]]),
        (4, [[0., 1., 0.], [0., 0., 0.], [0., 0., 1.], [0., 1., 1.]]), (5, [[1., 1., 1.], [1., 0., 1.], [1., 0., 0.], [1., 1., 0.]]),
    ];
    const FSH: [f32; 6] = [0.5, 1.0, 0.8, 0.8, 0.6, 0.6];
    let push = |layers: &mut [Layer; 4], layer: usize, p: &[f32; 12], uv: &[f32; 8], col: &[f32; 12], flip: bool| {
        let b = &mut layers[layer];
        let base = (b.p.len() / 3) as u32;
        b.p.extend_from_slice(p);
        b.uv.extend_from_slice(uv);
        b.c.extend_from_slice(col);
        if flip {
            b.i.extend_from_slice(&[base + 1, base + 2, base + 3, base + 1, base + 3, base]);
        } else {
            b.i.extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        }
    };
    let rgb = |t: u32| -> [f32; 3] { [((t >> 16) & 255) as f32 / 255.0, ((t >> 8) & 255) as f32 / 255.0, (t & 255) as f32 / 255.0] };
    for y in y_lo..=y_hi {
        for z in 0..16 {
            for x in 0..16 {
                let id = ch.blocks[ch.idx(x, y, z)];
                let k = kv[id as usize];
                if k == 0 {
                    continue;
                }
                let t = tints[(z * 16 + x) as usize];
                if k == 2 || k == 3 {
                    let water = k == 2;
                    let above = kind_at(&ch, x, y + 1, z);
                    let h = if above == k { 1.0 } else { 0.875 };
                    let (uvr, tint, br) = if water { (wuv, t.water, 1.0) } else { (luv, 0xffffff, 1.25) };
                    let uv = [uvr[0], uvr[1], uvr[0], uvr[3], uvr[2], uvr[3], uvr[2], uvr[1]];
                    let tc = rgb(tint);
                    for (dd, q) in FL.iter() {
                        let n = DV[*dd];
                        let nk = kind_at(&ch, x + n[0], y + n[1], z + n[2]);
                        if nk == k || nk == 1 {
                            continue;
                        }
                        if *dd == 1 && nk != 0 && nk != 4 {
                            continue;
                        }
                        if *dd == 0 && y == y_lo {
                            continue;
                        }
                        let s = (if water { FSH[*dd] } else { 1.0 }) * br;
                        let mut p = [0f32; 12];
                        let mut col = [0f32; 12];
                        for v in 0..4 {
                            p[v * 3] = x as f32 + q[v][0];
                            p[v * 3 + 1] = y as f32 + q[v][1] * h;
                            p[v * 3 + 2] = z as f32 + q[v][2];
                            col[v * 3] = lin(tc[0] * s);
                            col[v * 3 + 1] = lin(tc[1] * s);
                            col[v * 3 + 2] = lin(tc[2] * s);
                        }
                        push(&mut layers, if water { 2 } else { 0 }, &p, &uv, &col, false);
                    }
                    continue;
                }
                let b = models.get(d, reg, id).clone();
                let name_self = b.self_cull;
                for q in &b.quads {
                    if q.cull >= 0 {
                        let n = DV[q.cull as usize];
                        let (gx, gy, gz) = (x + n[0], y + n[1], z + n[2]);
                        let nk = kind_at(&ch, gx, gy, gz);
                        if nk == 1 {
                            continue;
                        }
                        if name_self && gy >= min_y && gy < ch_top && ch.blocks[ch.idx(gx.clamp(-1, 16), gy, gz.clamp(-1, 16))] == id {
                            continue;
                        }
                        if q.dir == 0 && y == y_lo && cut.is_none() {
                            continue;
                        }
                    }
                    let tint = match q.tint { 0 => 0xffffff, 1 => t.grass, 2 => t.foliage, 3 => t.water, v => v & 0xffffff };
                    let tc = rgb(tint);
                    let n = DV[q.dir as usize];
                    let mut p = [0f32; 12];
                    let mut col = [0f32; 12];
                    let mut lv = [0f32; 4];
                    for v in 0..4 {
                        let (px, py, pz) = (q.p[v * 3], q.p[v * 3 + 1], q.p[v * 3 + 2]);
                        p[v * 3] = x as f32 + px;
                        p[v * 3 + 1] = y as f32 + py;
                        p[v * 3 + 2] = z as f32 + pz;
                        let mut l = q.shade;
                        if q.ao {
                            l *= ao_at(&ch, x, y, z, n, [(px > 0.5) as i32, (py > 0.5) as i32, (pz > 0.5) as i32]);
                        }
                        lv[v] = l;
                        col[v * 3] = lin(tc[0] * l);
                        col[v * 3 + 1] = lin(tc[1] * l);
                        col[v * 3 + 2] = lin(tc[2] * l);
                    }
                    push(&mut layers, (q.layer as usize).min(2), &p, &q.uv, &col, q.ao && lv[0] + lv[2] < lv[1] + lv[3]);
                }
            }
        }
    }
    if xray {
        // top of the ground per column, ignoring what X-ray hides (trees, plants, water)
        let mut ground = vec![min_y - 1; A as usize];
        for (c, gv) in ground.iter_mut().enumerate() {
            let mut y = ch_top - 1;
            while y >= min_y {
                let b = ch.blocks[((y - min_y) * A) as usize + c] as usize;
                if kv_full[b] != 0 && kv_full[b] != 2 && class[b] != 2 {
                    break;
                }
                y -= 1;
            }
            *gv = y;
        }
        // ghost faces: natural ground facing air, water or a vanished plant (surface and cave walls)
        for y in y_lo..=y_hi {
            for z in 0..16 {
                for x in 0..16 {
                    let id = ch.blocks[ch.idx(x, y, z)];
                    if class[id as usize] != 1 {
                        continue;
                    }
                    let b = models.get(d, reg, id).clone();
                    let t = tints[(z * 16 + x) as usize];
                    for q in &b.quads {
                        if q.cull < 0 {
                            continue;
                        }
                        let n = DV[q.cull as usize];
                        let gy = y + n[1];
                        let (gx, gz) = ((x + n[0]).clamp(-1, 16), (z + n[2]).clamp(-1, 16));
                        let (open, surface) = if gy < min_y {
                            (false, false)
                        } else if gy >= ch_top {
                            (true, true)
                        } else {
                            let nid = ch.blocks[ch.idx(gx, gy, gz)] as usize;
                            let open = kv_full[nid] == 0 || kv_full[nid] == 2 || class[nid] == 2;
                            (open, kv_full[nid] == 2 || gy > ground[((gz + 1) * W + (gx + 1)) as usize])
                        };
                        // structures only: just the ground's surface, not every cave wall
                        if !open || (xray_mode == 2 && !surface) {
                            continue;
                        }
                        let tint = match q.tint { 0 => 0xffffff, 1 => t.grass, 2 => t.foliage, 3 => t.water, v => v & 0xffffff };
                        let tc = rgb(tint);
                        let mut p = [0f32; 12];
                        let mut col = [0f32; 12];
                        for v in 0..4 {
                            p[v * 3] = x as f32 + q.p[v * 3];
                            p[v * 3 + 1] = y as f32 + q.p[v * 3 + 1];
                            p[v * 3 + 2] = z as f32 + q.p[v * 3 + 2];
                            col[v * 3] = lin(tc[0] * q.shade);
                            col[v * 3 + 1] = lin(tc[1] * q.shade);
                            col[v * 3 + 2] = lin(tc[2] * q.shade);
                        }
                        push(&mut layers, 3, &p, &q.uv, &col, false);
                    }
                }
            }
        }
    }
    let _ = (WATER, LAVA);
    Output { layers, heights, sky: tints[136].sky }
}
