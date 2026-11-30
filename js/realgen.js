// Real Minecraft terrain in a worker: Mojang's worldgen data (density functions, noises,
// surface rules) run through deepslate, with cubiomes as the biome source. Structure buildings
// are stamped in from the game's templates. Chunks are meshed with the game's block models into
// three atlas-textured layers (opaque, cut-out, translucent).
import { BlockModels, DV } from './blockmodels.js';
import { initStructures, assemble, placePieces, structuresReady } from './structures.js';

let DS = null, WG = null, BM = null;
const genCache = new Map();

export async function wgInit(ctx, j) {
  DS = DS || await import('../vendor/deepslate-worldgen.mjs');
  if (WG && WG.version === j.payload.version && BM) return { ok: true };
  const { Identifier, WorldgenRegistries: R, DensityFunction, NormalNoise, NoiseGeneratorSettings, MaterialRule, MaterialCondition } = DS;
  R.DENSITY_FUNCTION.clear(); R.NOISE.clear(); R.NOISE_SETTINGS.clear(); R.MATERIAL_RULE.clear(); R.MATERIAL_CONDITION.clear();
  for (const [id, json] of Object.entries(j.payload.materialConditions || {})) R.MATERIAL_CONDITION.register(Identifier.parse(id), () => MaterialCondition.fromJson(json));
  for (const [id, json] of Object.entries(j.payload.materialRules || {})) R.MATERIAL_RULE.register(Identifier.parse(id), () => MaterialRule.fromJson(json));
  for (const [id, json] of Object.entries(j.payload.densityFunctions)) R.DENSITY_FUNCTION.register(Identifier.parse(id), () => DensityFunction.fromJson(json));
  for (const [id, json] of Object.entries(j.payload.noises)) R.NOISE.register(Identifier.parse(id), () => NormalNoise.fromJson(json));
  for (const id of Object.keys(j.payload.biomes)) { const k = Identifier.parse(id); if (!R.BIOME.has(k)) R.BIOME.register(k, {}); }
  const settings = {};
  for (const [id, json] of Object.entries(j.payload.noiseSettings)) {
    try { settings[id] = NoiseGeneratorSettings.fromJson(json); } catch (e) { /* skip presets deepslate can't read */ }
  }
  if (!settings['minecraft:overworld']) throw new Error('Could not read the overworld generator settings');
  WG = { version: j.payload.version, settings, tints: j.tints, idents: new Map() };
  BM = new BlockModels(j.models);
  if (j.structures) initStructures(DS, j.structures);
  genCache.clear();
  return { ok: true };
}

function generator(ctx, j) {
  const key = `${j.seed}|${j.dim}|${j.large ? 1 : 0}|${j.mc}|${j.bedrock ? 1 : 0}`;
  let g = genCache.get(key);
  if (g) return g;
  const { NoiseChunkGenerator, RandomState, Identifier } = DS;
  const sid = j.dim === -1 ? 'minecraft:nether' : j.dim === 1 ? 'minecraft:end' : (j.large ? 'minecraft:large_biomes' : 'minecraft:overworld');
  const settings = WG.settings[sid] || WG.settings['minecraft:overworld'];
  const biomeSource = {
    getBiome(qx, qy, qz) {
      ctx.ensure(j);
      const id = ctx.ex.ss_biome_at(4, qx, qy, qz);
      let ident = WG.idents.get(id);
      if (!ident) { ident = Identifier.parse('minecraft:' + (ctx.biomeName(id) || 'plains')); WG.idents.set(id, ident); }
      return ident;
    },
  };
  let seed = BigInt.asIntN(64, BigInt(j.seed));
  if (j.bedrock && j.dim !== 0) seed = BigInt.asIntN(32, seed); // Bedrock Nether/End: low 32 bits
  g = { gen: new NoiseChunkGenerator(biomeSource, settings), rs: new RandomState(settings, seed), settings, seed };
  if (genCache.size > 6) genCache.clear();
  genCache.set(key, g);
  return g;
}

// ---------- structure layouts (one jigsaw structure start) ----------
const SETS = {
  village: ['village_plains', 'village_desert', 'village_savanna', 'village_snowy', 'village_taiga'],
  outpost: ['pillager_outpost'], ancient_city: ['ancient_city'], trail_ruins: ['trail_ruins'],
  trial_chambers: ['trial_chambers'], bastion: ['bastion_remnant'],
};
export async function layout(ctx, j) {
  ctx.ensure(j);
  if (!structuresReady()) return { pieces: [] };
  const { gen, rs, settings, seed } = generator(ctx, j);
  const cx = Math.floor(j.x / 16), cz = Math.floor(j.z / 16);
  const sctx = {
    gen, rs, seed, minY: settings.noise.minY, height: settings.noise.height,
    biomeAt: (qx, qy, qz) => ctx.biomeName(ctx.ex.ss_biome_at(4, qx, qy, qz)) || 'plains',
  };
  let cands = SETS[j.key] || [];
  if (cands.length > 1) {
    // the game tries a set's structures in a weighted random order and keeps the first that fits
    const rnd = DS.LegacyRandom.fromLargeFeatureSeed(seed, cx, cz), left = cands.slice(), order = [];
    while (left.length) { const k = rnd.nextInt(left.length); order.push(left.splice(k, 1)[0]); }
    cands = order;
  }
  for (const id of cands) {
    const r = await assemble(sctx, id, cx, cz);
    if (r) return r;
  }
  if (j.bedrock || cands.length === 1) { // cubiomes already decided this structure exists; build it even if our biome check disagrees
    sctx.lenient = true;
    for (const id of cands) { const r = await assemble(sctx, id, cx, cz); if (r) return r; }
  }
  return { pieces: [] };
}

// ---------- chunks ----------
const AIRS = new Set(['minecraft:air', 'minecraft:cave_air', 'minecraft:void_air']);
const AO = [0.5, 0.68, 0.84, 1];
const LIN = (v) => Math.pow(v, 2.2);
const W = 18, A = W * W;
const CUT_DEPTH = 40;
const BEARD = new Set(['beard_thin', 'beard_box']);

export async function chunk(ctx, j) {
  ctx.ensure(j);
  const { gen, rs, settings } = generator(ctx, j);
  const { Chunk, ChunkPos } = DS;
  const minY = settings.noise.minY, H = settings.noise.height;
  const T0 = performance.now(), tm = {};
  const ch = new Chunk(minY, H, ChunkPos.create(j.cx, j.cz));
  gen.buildTerrain(rs, ch);
  tm.gen = performance.now() - T0;
  const top = j.dim === -1 ? Math.min(minY + H, 128) : minY + H;
  const SY = top - minY, bx = j.cx * 16, bz = j.cz * 16;

  // ---- palette ----
  const pal = [], palKey = new Map(), dsIdx = new Map();
  let kind = new Uint8Array(64); // 0 air, 1 opaque cube, 2 water, 3 lava, 4 other model
  const add = (name, props) => {
    const key = name + JSON.stringify(props);
    let i = palKey.get(key);
    if (i !== undefined) return i;
    i = pal.length;
    let k;
    if (AIRS.has(name)) k = 0;
    else if (name === 'minecraft:water' || name === 'minecraft:bubble_column') k = 2;
    else if (name === 'minecraft:lava') k = 3;
    let baked = null;
    if (k === undefined) { baked = BM.bake(name, props); k = baked.empty ? 0 : baked.occl ? 1 : 4; }
    pal.push({ name, props, baked });
    if (i >= kind.length) { const n = new Uint8Array(kind.length * 2); n.set(kind); kind = n; }
    kind[i] = k; palKey.set(key, i);
    return i;
  };
  const AIR = add('minecraft:air', {});
  const MARGIN = add('minecraft:stone', {});
  const WATER = add('minecraft:water', {}), LAVA = add('minecraft:lava', {});
  const ofDs = (state) => {
    let i = dsIdx.get(state);
    if (i === undefined) { i = add(state.getName().toString(), state.getProperties?.() || {}); dsIdx.set(state, i); }
    return i;
  };

  // ---- terrain into an 18x18 grid (1-block border) ----
  const grid = new Uint16Array(A * SY);
  const gi = (x, y, z) => (y - minY) * A + (z + 1) * W + (x + 1);
  const pos = [0, 0, 0];
  for (let y = minY; y < top; y++) for (let z = 0; z < 16; z++) for (let x = 0; x < 16; x++) {
    pos[0] = x; pos[1] = y; pos[2] = z;
    grid[gi(x, y, z)] = ofDs(ch.getBlockState(pos));
  }
  // border columns from the generator's heightmap (roofed Nether: mirror our own edges)
  const seaY = (settings.seaLevel ?? 63) - 1;
  const hgt = (x, z) => { try { return gen.getBaseHeight(x, z, 'OCEAN_FLOOR_WG', rs) - 1; } catch { return minY; } };
  const colTopOf = (x, z) => { for (let y = top - 1; y >= minY; y--) if (kind[grid[gi(x, y, z)]] === 1) return y; return minY - 1; };
  for (let t = -1; t <= 16; t++) for (const [x, z] of [[-1, t], [16, t], [t, -1], [t, 16]]) {
    if (x >= 0 && x <= 15 && z >= 0 && z <= 15) continue;
    const h = j.dim === -1 ? colTopOf(Math.min(15, Math.max(0, x)), Math.min(15, Math.max(0, z))) : hgt(bx + x, bz + z);
    for (let y = minY; y < top; y++) grid[gi(x, y, z)] = y <= h ? MARGIN : (j.dim === 0 && y <= seaY) ? WATER : (j.dim === -1 && y < 32) ? LAVA : AIR;
  }
  tm.grid = performance.now() - T0;
  // top non-air block per column (the game's WORLD_SURFACE_WG heightmap), kept up to date while placing
  const colAny = new Int16Array(A);
  const rescan = (c) => { let y = top - 1; for (; y >= minY; y--) if (kind[grid[(y - minY) * A + c]] !== 0) break; colAny[c] = y; };
  for (let c = 0; c < A; c++) rescan(c);

  // ---- structures ----
  if (j.pieces && j.pieces.length && structuresReady()) {
    const inCols = (x, z) => x >= bx - 1 && x <= bx + 16 && z >= bz - 1 && z <= bz + 16;
    // terrain adaptation (a simplified "beard"): clear ground inside rigid pieces and fill under them
    for (const pc of j.pieces) {
      if (!pc.rigid || !BEARD.has(pc.adapt)) continue;
      const l = pc.bb[1] + pc.gd, bb = pc.bb;
      for (let x = Math.max(bb[0] - 2, bx - 1); x <= Math.min(bb[3] + 2, bx + 16); x++) for (let z = Math.max(bb[2] - 2, bz - 1); z <= Math.min(bb[5] + 2, bz + 16); z++) {
        const d = Math.max(0, bb[0] - x, x - bb[3], bb[2] - z, z - bb[5]);
        const lx = x - bx, lz = z - bz, c = (lz + 1) * W + (lx + 1);
        const up = d === 0 ? Math.min(bb[4], l + 11) : l + (d === 1 ? 5 : 2), down = d === 0 ? 12 : d === 1 ? 5 : 2;
        let topName = null;
        for (let y = Math.min(top - 1, colAny[c]); y >= minY; y--) { const k = kind[grid[gi(lx, y, lz)]]; if (k === 1) { topName = pal[grid[gi(lx, y, lz)]].name; break; } }
        for (let y = l; y <= up && y < top; y++) if (y >= minY) { const g = gi(lx, y, lz), k = kind[grid[g]]; if (k === 1 || k === 4) grid[g] = AIR; }
        for (let y = l - 1; y >= l - down && y >= minY; y--) {
          const g = gi(lx, y, lz), k = kind[grid[g]];
          if (k === 1) break;
          if (y >= top) continue;
          const surf = topName && !/stone|deepslate|tuff/.test(topName) ? topName : (j.dim === -1 ? 'minecraft:netherrack' : 'minecraft:dirt');
          grid[g] = add(y === l - 1 ? surf : (/grass|podzol|mycelium|path/.test(surf) ? 'minecraft:dirt' : surf), {});
        }
        rescan(c);
      }
    }
    const world = {
      get(x, y, z) {
        const lx = x - bx, lz = z - bz;
        if (lx < -1 || lx > 16 || lz < -1 || lz > 16 || y < minY || y >= top) return pal[AIR];
        return pal[grid[gi(lx, y, lz)]];
      },
      set(x, y, z, st) {
        const lx = x - bx, lz = z - bz;
        if (lx < -1 || lx > 16 || lz < -1 || lz > 16 || y < minY || y >= top) return;
        const i = add(st.name, st.props), c = (lz + 1) * W + (lx + 1);
        grid[gi(lx, y, lz)] = i;
        if (kind[i] !== 0) { if (y > colAny[c]) colAny[c] = y; } else if (y >= colAny[c]) rescan(c);
      },
      height(x, z) { const lx = x - bx, lz = z - bz; if (lx < -1 || lx > 16 || lz < -1 || lz > 16) return hgt(x, z) + 1; return colAny[(lz + 1) * W + (lx + 1)] + 1; },
      inBox: inCols,
    };
    try { await placePieces(j.pieces, world); } catch (e) { console.warn('structure placement', e); }
  }

  tm.struct = performance.now() - T0;
  // ---- biome tints per column; snow and ice in cold places (the game's last decoration step) ----
  const tints = new Array(256);
  const fallbackTint = { grass: 0x91bd59, foliage: 0x77ab2f, water: 0x3f76e4, sky: 0x78a7ff, cold: false, temp: 0.8 };
  for (let z = 0; z < 16; z++) for (let x = 0; x < 16; x++) {
    const c = (z + 1) * W + (x + 1), y = colAny[c];
    const bid = ctx.ex.ss_biome_at(4, (bx + x) >> 2, Math.max(-16, y >> 2), (bz + z) >> 2);
    const t = tints[(z << 4) | x] = WG.tints['minecraft:' + ctx.biomeName(bid)] || fallbackTint;
    if (j.dim !== 0 || y < minY || y >= top - 1) continue;
    const temp = (t.temp ?? 0.8) - Math.max(0, y - 80) * 0.00125;
    if (temp >= 0.15) continue;
    const g = gi(x, y, z), k = kind[grid[g]], nm = pal[grid[g]].name;
    if (k === 2) { if (nm === 'minecraft:water') grid[g] = add('minecraft:ice', {}); }
    else if (k === 1 || /leaves$/.test(nm)) {
      grid[gi(x, y + 1, z)] = add('minecraft:snow', { layers: '1' });
      if (nm === 'minecraft:grass_block' || nm === 'minecraft:podzol' || nm === 'minecraft:mycelium') grid[g] = add(nm, { snowy: 'true' });
      colAny[c] = y + 1;
    }
  }

  // ---- views: Nether roof removal and the Y cut ----
  const cut = j.cutY != null ? Math.min(top - 1, j.cutY) : null;
  if (cut != null) {
    for (let y = cut + 1; y < top; y++) grid.fill(AIR, (y - minY) * A, (y - minY + 1) * A);
  } else if (j.dim === -1) {
    for (let c = 0; c < A; c++) {
      let cy = minY - 1;
      for (let y = Math.min(top - 1, 118); y > minY; y--) if (kind[grid[(y - minY) * A + c]] === 0) { cy = y; break; }
      if (cy < minY) cy = 40; // solid column: show it as a pillar top
      for (let y = cy + 1; y < top; y++) grid[(y - minY) * A + c] = AIR;
    }
  }

  // heights for the camera and markers; range of layers worth meshing
  const hm = new Int16Array(256);
  let lo = 1e9, hi = -1e9;
  for (let c = 0; c < A; c++) rescan(c);
  for (let z = -1; z <= 16; z++) for (let x = -1; x <= 16; x++) {
    const c = (z + 1) * W + (x + 1), y = colAny[c];
    if (x >= 0 && x <= 15 && z >= 0 && z <= 15) { hm[(z << 4) | x] = y; hi = Math.max(hi, y); }
    // lowest exposed column top (solid only), including neighbours so cliff sides get faces
    let t = y; while (t >= minY && kind[grid[(t - minY) * A + c]] !== 1) t--;
    lo = Math.min(lo, Math.max(minY, t));
  }
  if (lo === 1e9) lo = minY;
  const yLo = cut != null ? Math.max(minY, cut - CUT_DEPTH) : Math.max(minY, lo - 3 - (j.depth || 0));
  const yHi = Math.min(top - 1, hi + 1);

  const kindAt = (x, y, z) => {
    if (y < minY) return 1;
    if (y >= top) return 0;
    if (x < -1) x = -1; else if (x > 16) x = 16;
    if (z < -1) z = -1; else if (z > 16) z = 16;
    return kind[grid[gi(x, y, z)]];
  };
  const solid = (x, y, z) => (kindAt(x, y, z) === 1 ? 1 : 0);

  tm.prep = performance.now() - T0;
  // ---- meshing ----
  const L = [0, 1, 2].map(() => ({ p: [], uv: [], c: [], i: [] }));
  const aoAt = (x, y, z, n, c) => {
    const ox = x + n[0], oy = y + n[1], oz = z + n[2];
    const dx = c[0] * 2 - 1, dy = c[1] * 2 - 1, dz = c[2] * 2 - 1;
    let a, b, cc;
    if (n[1] !== 0) { a = solid(ox + dx, oy, oz); b = solid(ox, oy, oz + dz); cc = solid(ox + dx, oy, oz + dz); }
    else if (n[0] !== 0) { a = solid(ox, oy + dy, oz); b = solid(ox, oy, oz + dz); cc = solid(ox, oy + dy, oz + dz); }
    else { a = solid(ox + dx, oy, oz); b = solid(ox, oy + dy, oz); cc = solid(ox + dx, oy + dy, oz); }
    return AO[a && b ? 0 : 3 - (a + b + cc)];
  };
  const T = BM.tex, cols = BM.cols, AW = BM.W, AH = BM.H;
  const slotUV = (name) => { const s = T[name] ?? 0, col = s % cols, row = (s / cols) | 0; return [(col * 16 + 0.02) / AW, (row * 16 + 0.02) / AH, (col * 16 + 15.98) / AW, (row * 16 + 15.98) / AH]; };
  const WUV = slotUV('water_still'), LUV = slotUV('lava_still');
  const quadOut = (layer, P, U, cols3, flip) => {
    const b = L[layer], base = b.p.length / 3;
    for (let k = 0; k < 4; k++) { b.p.push(P[k * 3], P[k * 3 + 1], P[k * 3 + 2]); b.uv.push(U[k * 2], U[k * 2 + 1]); b.c.push(cols3[k * 3], cols3[k * 3 + 1], cols3[k * 3 + 2]); }
    if (flip) b.i.push(base + 1, base + 2, base + 3, base + 1, base + 3, base);
    else b.i.push(base, base + 1, base + 2, base, base + 2, base + 3);
  };
  const P = new Float32Array(12), C3 = new Float32Array(12), lv = [0, 0, 0, 0], cc = [0, 0, 0];
  const FL = [ // fluid faces: dir, corners (unit cube, TL BL BR TR)
    [1, [[0, 1, 0], [0, 1, 1], [1, 1, 1], [1, 1, 0]]], [0, [[0, 0, 1], [0, 0, 0], [1, 0, 0], [1, 0, 1]]],
    [2, [[1, 1, 0], [1, 0, 0], [0, 0, 0], [0, 1, 0]]], [3, [[0, 1, 1], [0, 0, 1], [1, 0, 1], [1, 1, 1]]],
    [4, [[0, 1, 0], [0, 0, 0], [0, 0, 1], [0, 1, 1]]], [5, [[1, 1, 1], [1, 0, 1], [1, 0, 0], [1, 1, 0]]],
  ];
  const FSH = [0.5, 1, 0.8, 0.8, 0.6, 0.6];
  for (let y = yLo; y <= yHi; y++) for (let z = 0; z < 16; z++) for (let x = 0; x < 16; x++) {
    const pi = grid[gi(x, y, z)], k = kind[pi];
    if (k === 0) continue;
    const t = tints[(z << 4) | x];
    if (k === 2 || k === 3) {
      const water = k === 2, above = kindAt(x, y + 1, z), h = above === k ? 1 : 0.875;
      const uvr = water ? WUV : LUV, tint = water ? t.water : 0xffffff, br = water ? 1 : 1.25;
      for (const [d, q] of FL) {
        const n = DV[d], nk = kindAt(x + n[0], y + n[1], z + n[2]);
        if (nk === k || nk === 1) continue;
        if (d === 1 && nk !== 0 && nk !== 4) continue;
        if (d === 0 && y === yLo) continue;
        const s = (water ? FSH[d] : 1) * br;
        for (let v = 0; v < 4; v++) {
          P[v * 3] = x + q[v][0]; P[v * 3 + 1] = y + q[v][1] * h; P[v * 3 + 2] = z + q[v][2];
          C3[v * 3] = LIN(((tint >> 16) & 255) / 255 * s); C3[v * 3 + 1] = LIN(((tint >> 8) & 255) / 255 * s); C3[v * 3 + 2] = LIN((tint & 255) / 255 * s);
        }
        quadOut(water ? 2 : 0, P, [uvr[0], uvr[1], uvr[0], uvr[3], uvr[2], uvr[3], uvr[2], uvr[1]], C3, false);
      }
      continue;
    }
    const e = pal[pi], b = e.baked;
    for (const q of b.quads) {
      if (q.cull >= 0) {
        const n = DV[q.cull], gx = x + n[0], gy = y + n[1], gz = z + n[2], nk = kindAt(gx, gy, gz);
        if (nk === 1) continue;
        if (b.self && gy >= minY && gy < top && pal[grid[gi(Math.max(-1, Math.min(16, gx)), gy, Math.max(-1, Math.min(16, gz)))]].name === e.name) continue;
        if (q.dir === 0 && y === yLo && cut == null) continue;
      }
      const tint = q.tint === 0 ? 0xffffff : q.tint === 1 ? t.grass : q.tint === 2 ? t.foliage : q.tint === 3 ? t.water : q.tint;
      const tr = ((tint >> 16) & 255) / 255, tg = ((tint >> 8) & 255) / 255, tb = (tint & 255) / 255;
      const n = DV[q.dir];
      for (let v = 0; v < 4; v++) {
        const px = q.p[v * 3], py = q.p[v * 3 + 1], pz = q.p[v * 3 + 2];
        P[v * 3] = x + px; P[v * 3 + 1] = y + py; P[v * 3 + 2] = z + pz;
        let l = q.shade;
        if (q.ao) { cc[0] = px > 0.5 ? 1 : 0; cc[1] = py > 0.5 ? 1 : 0; cc[2] = pz > 0.5 ? 1 : 0; l *= aoAt(x, y, z, n, cc); }
        lv[v] = l;
        C3[v * 3] = LIN(tr * l); C3[v * 3 + 1] = LIN(tg * l); C3[v * 3 + 2] = LIN(tb * l);
      }
      quadOut(q.layer, P, q.uv, C3, q.ao && lv[0] + lv[2] < lv[1] + lv[3]);
    }
  }
  tm.mesh = performance.now() - T0;
  const meshes = [], transfer = [];
  for (const b of L) {
    if (!b.i.length) { meshes.push(null); continue; }
    const p = new Float32Array(b.p), uv = new Float32Array(b.uv), c = new Float32Array(b.c);
    const i = b.p.length / 3 < 65536 ? new Uint16Array(b.i) : new Uint32Array(b.i);
    meshes.push({ p: p.buffer, uv: uv.buffer, c: c.buffer, i: i.buffer, i32: i instanceof Uint32Array });
    transfer.push(p.buffer, uv.buffer, c.buffer, i.buffer);
  }
  transfer.push(hm.buffer);
  return { __transfer: transfer, meshes, heights: hm.buffer, sky: tints[136].sky, cx: j.cx, cz: j.cz, cut: j.cutY ?? null, rev: j.rev, tm };
}
