// Real Minecraft terrain in a worker: Mojang's worldgen data (density functions, noises,
// surface rules) run through deepslate, with cubiomes as the biome source. Produces
// face-culled, ambient-occluded chunk meshes grouped by block texture.
let DS = null, WG = null;
const genCache = new Map();

export async function wgInit(ctx, j) {
  DS = DS || await import('../vendor/deepslate-worldgen.mjs');
  if (WG && WG.version === j.payload.version) return { ok: true };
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
  g = { gen: new NoiseChunkGenerator(biomeSource, settings), rs: new RandomState(settings, seed), settings };
  if (genCache.size > 6) genCache.clear();
  genCache.set(key, g);
  return g;
}

const AIRS = new Set(['minecraft:air', 'minecraft:cave_air', 'minecraft:void_air']);
export function texFor(n, face, snowy) { // face: 0 top, 1 bottom, 2 side
  switch (n) {
    case 'grass_block': return snowy ? (face === 0 ? 'snow' : face === 1 ? 'dirt' : 'grass_block_snow') : (face === 0 ? 'grass_block_top' : face === 1 ? 'dirt' : 'grass_block_side');
    case 'podzol': case 'mycelium': return face === 0 ? n + '_top' : face === 1 ? 'dirt' : n + '_side';
    case 'dirt_path': return face === 0 ? 'dirt_path_top' : face === 1 ? 'dirt' : 'dirt_path_side';
    case 'sandstone': case 'red_sandstone': return face === 0 ? n + '_top' : face === 1 ? n + '_bottom' : n;
    case 'basalt': case 'polished_basalt': return face === 2 ? n + '_side' : n + '_top';
    case 'crimson_nylium': case 'warped_nylium': return face === 0 ? n : face === 1 ? 'netherrack' : n + '_side';
    case 'deepslate': return face === 2 ? 'deepslate' : 'deepslate_top';
    case 'blackstone': return face === 2 ? 'blackstone' : 'blackstone_top';
    case 'muddy_mangrove_roots': case 'bone_block': return face === 2 ? n + '_side' : n + '_top';
    case 'snow_block': case 'snow': return 'snow';
    case 'water': case 'bubble_column': return 'water_still';
    case 'lava': return 'lava_still';
    case 'magma_block': return 'magma';
    default: return n;
  }
}

const FACES = [
  { n: [0, 1, 0], s: 1.0, f: 0, q: [[0, 1, 1], [1, 1, 1], [1, 1, 0], [0, 1, 0]] },
  { n: [0, -1, 0], s: 0.5, f: 1, q: [[0, 0, 0], [1, 0, 0], [1, 0, 1], [0, 0, 1]] },
  { n: [1, 0, 0], s: 0.8, f: 2, q: [[1, 0, 1], [1, 0, 0], [1, 1, 0], [1, 1, 1]] },
  { n: [-1, 0, 0], s: 0.8, f: 2, q: [[0, 0, 0], [0, 0, 1], [0, 1, 1], [0, 1, 0]] },
  { n: [0, 0, 1], s: 0.6, f: 2, q: [[0, 0, 1], [1, 0, 1], [1, 1, 1], [0, 1, 1]] },
  { n: [0, 0, -1], s: 0.6, f: 2, q: [[1, 0, 0], [0, 0, 0], [0, 1, 0], [1, 1, 0]] },
];
const UV = [[0, 0], [1, 0], [1, 1], [0, 1]];
const AO = [0.5, 0.68, 0.84, 1];
const LIN = (v) => Math.pow(v, 2.2);

export function chunk(ctx, j) {
  ctx.ensure(j);
  const { gen, rs, settings } = generator(ctx, j);
  const { Chunk, ChunkPos } = DS;
  const minY = settings.noise.minY, H = settings.noise.height;
  const ch = new Chunk(minY, H, ChunkPos.create(j.cx, j.cz));
  gen.buildTerrain(rs, ch);
  const top = j.dim === -1 ? Math.min(minY + H, 128) : minY + H;

  // ---- read blocks into a palette grid ----
  const pal = [], palIdx = new Map(), kind = []; // 0 air, 1 solid, 2 water, 3 lava
  const idxOf = (state) => {
    let i = palIdx.get(state);
    if (i === undefined) {
      const nm = state.getName().toString();
      i = pal.length; pal.push(nm); palIdx.set(state, i);
      kind.push(AIRS.has(nm) ? 0 : (nm === 'minecraft:water' || nm === 'minecraft:bubble_column') ? 2 : nm === 'minecraft:lava' ? 3 : 1);
    }
    return i;
  };
  const SY = top - minY;
  const grid = new Uint16Array(256 * SY);
  const colTop = new Int16Array(256).fill(minY - 1), colFluid = new Int16Array(256).fill(minY - 1);
  const pos = [0, 0, 0];
  for (let y = minY; y < top; y++) for (let z = 0; z < 16; z++) for (let x = 0; x < 16; x++) {
    pos[0] = x; pos[1] = y; pos[2] = z;
    const i = idxOf(ch.getBlockState(pos));
    grid[((y - minY) << 8) | (z << 4) | x] = i;
    const k = kind[i];
    if (k === 1) colTop[(z << 4) | x] = y; else if (k >= 2) colFluid[(z << 4) | x] = y;
  }
  if (j.dim === -1) {
    // Remove the Nether roof: per column, cut everything above the highest open cavern
    const AIR = pal.length; pal.push('minecraft:air'); kind.push(0);
    for (let c = 0; c < 256; c++) {
      let cut = minY - 1;
      for (let y = Math.min(top - 1, 118); y > minY; y--) if (kind[grid[((y - minY) << 8) | c]] === 0) { cut = y; break; }
      if (cut < minY) cut = 40; // solid column: show it as a pillar top
      colTop[c] = minY - 1; colFluid[c] = minY - 1;
      for (let y = minY; y < top; y++) {
        const gi = ((y - minY) << 8) | c;
        if (y > cut) grid[gi] = AIR;
        else { const k = kind[grid[gi]]; if (k === 1) colTop[c] = y; else if (k >= 2) colFluid[c] = y; }
      }
    }
  }
  let lo = 1e9, hi = -1e9;
  for (let c = 0; c < 256; c++) { if (colTop[c] >= minY) lo = Math.min(lo, colTop[c]); hi = Math.max(hi, colTop[c], colFluid[c]); }
  if (lo === 1e9) lo = minY;
  // neighbour column heights for border faces (generator heightmap, no full neighbour chunk needed)
  const bx = j.cx * 16, bz = j.cz * 16, nb = new Int16Array(64);
  const hgt = (x, z) => { try { return gen.getBaseHeight(x, z, 'OCEAN_FLOOR_WG', rs) - 1; } catch { return minY; } };
  for (let t = 0; t < 16; t++) {
    if (j.dim === -1) { // roofed dimension: heightmaps see the roof, so mirror our own edge columns
      nb[t] = colTop[(t << 4) | 0]; nb[16 + t] = colTop[(t << 4) | 15]; nb[32 + t] = colTop[t]; nb[48 + t] = colTop[(15 << 4) | t];
      continue;
    }
    nb[t] = hgt(bx - 1, bz + t); nb[16 + t] = hgt(bx + 16, bz + t);
    nb[32 + t] = hgt(bx + t, bz - 1); nb[48 + t] = hgt(bx + t, bz + 16);
  }
  for (let t = 0; t < 64; t++) lo = Math.min(lo, Math.min(nb[t], top - 1));
  const yLo = Math.max(minY, lo - 3 - (j.depth || 0)), yHi = Math.min(top - 1, hi + 1);
  const seaY = (settings.seaLevel ?? 63) - 1;
  const dim = j.dim;
  const kindAt = (x, y, z) => {
    if (y < minY) return 1;
    if (y >= top) return 0;
    if (x < 0 || x > 15 || z < 0 || z > 15) {
      let h;
      if (x < 0) h = nb[Math.min(15, Math.max(0, z))]; else if (x > 15) h = nb[16 + Math.min(15, Math.max(0, z))];
      else if (z < 0) h = nb[32 + x]; else h = nb[48 + x];
      if (y <= h) return 1;
      return (dim === 0 && y <= seaY) ? 2 : (dim === -1 && y < 32) ? 3 : 0;
    }
    return kind[grid[((y - minY) << 8) | (z << 4) | x]];
  };
  const solid = (x, y, z) => (kindAt(x, y, z) === 1 ? 1 : 0);

  // biome tints per column
  const tints = new Array(256);
  const fallbackTint = { grass: 0x91bd59, foliage: 0x77ab2f, water: 0x3f76e4, sky: 0x78a7ff, cold: false };
  for (let z = 0; z < 16; z++) for (let x = 0; x < 16; x++) {
    const c = (z << 4) | x, y = Math.max(colTop[c], colFluid[c]);
    const bid = ctx.ex.ss_biome_at(4, (bx + x) >> 2, Math.max(-16, y >> 2), (bz + z) >> 2);
    tints[c] = WG.tints['minecraft:' + ctx.biomeName(bid)] || fallbackTint;
  }

  // ---- meshing ----
  const B = new Map();
  const bucket = (k) => { let b = B.get(k); if (!b) { b = { p: [], uv: [], c: [], i: [] }; B.set(k, b); } return b; };
  const ao = (x, y, z, n, c) => {
    const ox = x + n[0], oy = y + n[1], oz = z + n[2];
    const dx = c[0] * 2 - 1, dy = c[1] * 2 - 1, dz = c[2] * 2 - 1;
    let a, b, cc;
    if (n[1] !== 0) { a = solid(ox + dx, oy, oz); b = solid(ox, oy, oz + dz); cc = solid(ox + dx, oy, oz + dz); }
    else if (n[0] !== 0) { a = solid(ox, oy + dy, oz); b = solid(ox, oy, oz + dz); cc = solid(ox, oy + dy, oz + dz); }
    else { a = solid(ox + dx, oy, oz); b = solid(ox, oy + dy, oz); cc = solid(ox + dx, oy + dy, oz); }
    return AO[a && b ? 0 : 3 - (a + b + cc)];
  };
  for (let y = yLo; y <= yHi; y++) for (let z = 0; z < 16; z++) for (let x = 0; x < 16; x++) {
    const k = kindAt(x, y, z);
    if (k === 0) continue;
    const short = pal[grid[((y - minY) << 8) | (z << 4) | x]].slice(10);
    const t = tints[(z << 4) | x];
    const snowy = short === 'grass_block' && t.cold && kindAt(x, y + 1, z) === 0;
    for (const F of FACES) {
      const nk = kindAt(x + F.n[0], y + F.n[1], z + F.n[2]);
      if (k === 1) { if (nk === 1) continue; if (F.f === 1 && y === yLo) continue; }
      else if (F.f !== 0 || nk !== 0) continue; // fluids: only the surface
      const key = texFor(short, F.f, snowy);
      const b = bucket(key), base = b.p.length / 3;
      const tint = key === 'grass_block_top' ? t.grass : key === 'water_still' ? t.water : 0xffffff;
      const tr = ((tint >> 16) & 255) / 255, tg = ((tint >> 8) & 255) / 255, tb = (tint & 255) / 255;
      const lv = [0, 0, 0, 0];
      for (let ci = 0; ci < 4; ci++) {
        const c = F.q[ci];
        b.p.push(x + c[0], k >= 2 ? y + 0.88 : y + c[1], z + c[2]);
        b.uv.push(UV[ci][0], UV[ci][1]);
        const l = (k === 1 ? ao(x, y, z, F.n, c) : 1) * F.s;
        lv[ci] = l;
        b.c.push(LIN(tr * l), LIN(tg * l), LIN(tb * l)); // vertex colours are linear in three.js
      }
      if (lv[0] + lv[2] < lv[1] + lv[3]) b.i.push(base + 1, base + 2, base + 3, base + 1, base + 3, base);
      else b.i.push(base, base + 1, base + 2, base, base + 2, base + 3);
    }
  }
  const meshes = {}, transfer = [];
  for (const [k, b] of B) {
    const p = new Float32Array(b.p), uv = new Float32Array(b.uv), c = new Float32Array(b.c), i = new Uint32Array(b.i);
    meshes[k] = { p: p.buffer, uv: uv.buffer, c: c.buffer, i: i.buffer };
    transfer.push(p.buffer, uv.buffer, c.buffer, i.buffer);
  }
  const hm = new Int16Array(256);
  for (let c = 0; c < 256; c++) hm[c] = Math.max(colTop[c], colFluid[c]);
  transfer.push(hm.buffer);
  return { __transfer: transfer, meshes, heights: hm.buffer, sky: tints[136].sky, cx: j.cx, cz: j.cz };
}
