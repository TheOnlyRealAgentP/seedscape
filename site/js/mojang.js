// Fetches Minecraft's own world-generation data and block textures straight from Mojang's
// servers at runtime (HTTP range requests into the official client .jar), so nothing from
// the game is hosted here. Results are cached in IndexedDB on the user's device.
import { cacheGet, cacheSet } from './voxel.js';

const MANIFEST = 'https://piston-meta.mojang.com/mc/game/version_manifest_v2.json';
const CACHE_VER = 'mcdata-v5';
// jigsaw structures we can build from the game's templates
const STRUCT_DIRS = 'village|pillager_outpost|bastion|ancient_city|trail_ruins|trial_chambers';

async function range(url, a, b) {
  const r = await fetch(url, { headers: { Range: `bytes=${a}-${b}` } });
  if (r.status !== 206 && r.status !== 200) throw new Error('Download failed (' + r.status + ')');
  const buf = new Uint8Array(await r.arrayBuffer());
  return r.status === 200 ? buf.subarray(a, b + 1) : buf;
}
async function inflate(bytes) {
  const ds = new DecompressionStream('deflate-raw');
  return new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(ds)).arrayBuffer());
}

export async function latestRelease() {
  const m = await (await fetch(MANIFEST)).json();
  const v = m.versions.find(x => x.id === m.latest.release);
  return { id: v.id, url: v.url };
}

/**
 * Download what the 3D world needs from the official client jar:
 * worldgen (density functions, noises, noise settings, biomes), block textures, colormaps.
 * onProgress(text) reports status. Returns { version, files: {path: Uint8Array} }.
 */
export async function loadGameData(onProgress = () => {}) {
  const rel = await latestRelease().catch(() => null);
  if (rel) {
    const cached = await cacheGet(CACHE_VER + ':' + rel.id).catch(() => null);
    if (cached) return cached;
  } else {
    // offline: use whatever we cached last
    const last = await cacheGet(CACHE_VER + ':last').catch(() => null);
    if (last) return last;
    throw new Error('Offline and no cached game data');
  }
  onProgress(`Fetching Minecraft ${rel.id} data from Mojang…`);
  const vj = await (await fetch(rel.url)).json();
  const { url, size } = vj.downloads.client;
  // end of central directory
  const tail = await range(url, size - 65536, size - 1);
  let e = -1;
  for (let i = tail.length - 22; i >= 0; i--) if (tail[i] === 0x50 && tail[i + 1] === 0x4b && tail[i + 2] === 5 && tail[i + 3] === 6) { e = i; break; }
  if (e < 0) throw new Error('Unexpected jar layout');
  const tv = new DataView(tail.buffer, tail.byteOffset);
  const cdSize = tv.getUint32(e + 12, true), cdOff = tv.getUint32(e + 16, true);
  onProgress(`Reading the game file index (${(cdSize / 1e6).toFixed(1)} MB)…`);
  const cd = await range(url, cdOff, cdOff + cdSize - 1);
  const dv = new DataView(cd.buffer, cd.byteOffset), dec = new TextDecoder();
  const want = [];
  for (let p = 0; p + 46 <= cd.length && dv.getUint32(p, true) === 0x02014b50;) {
    const method = dv.getUint16(p + 10, true), csize = dv.getUint32(p + 20, true);
    const nl = dv.getUint16(p + 28, true), xl = dv.getUint16(p + 30, true), cl = dv.getUint16(p + 32, true), off = dv.getUint32(p + 42, true);
    const name = dec.decode(cd.subarray(p + 46, p + 46 + nl));
    if (/^data\/minecraft\/worldgen\/(density_function|noise|noise_settings|biome|material_rule|material_condition|template_pool|structure|structure_set|processor_list|placed_feature|feature|block_state_provider)\/.+\.json$/.test(name) ||
        /^data\/minecraft\/tags\/(block|worldgen\/biome)\/.+\.json$/.test(name) ||
        new RegExp('^data/minecraft/structure/(' + STRUCT_DIRS + ')/.+[.]nbt$').test(name) ||
        /^assets\/minecraft\/(blockstates|models\/block)\/[^/]+\.json$/.test(name) ||
        /^assets\/minecraft\/textures\/block\/[^/]+\.png$/.test(name) ||
        /^assets\/minecraft\/textures\/colormap\/(grass|foliage)\.png$/.test(name)) want.push({ name, method, csize, off, nl });
    p += 46 + nl + xl + cl;
  }
  // merge into a few contiguous spans (local header ~30 + name + extra; allow slack)
  want.sort((a, b) => a.off - b.off);
  const spans = [];
  for (const w of want) {
    const a = w.off, b = w.off + 30 + w.nl + 256 + w.csize;
    const last = spans[spans.length - 1];
    if (last && a - last.b < 16000) { last.b = Math.max(last.b, b); last.items.push(w); } else spans.push({ a, b, items: [w] });
  }
  const total = spans.reduce((s, x) => s + (x.b - x.a), 0);
  let got = 0;
  onProgress(`Downloading ${(total / 1e6).toFixed(1)} MB of game data…`);
  const files = {};
  const fetchSpan = async (sp) => {
    const buf = await range(url, sp.a, Math.min(size - 1, sp.b));
    got += sp.b - sp.a;
    onProgress(`Downloading game data… ${Math.round(100 * got / total)}%`);
    const v = new DataView(buf.buffer, buf.byteOffset);
    await Promise.all(sp.items.map(async (w) => {
      const lo = w.off - sp.a;
      const ln = v.getUint16(lo + 26, true), lx = v.getUint16(lo + 28, true), st = lo + 30 + ln + lx;
      const raw = buf.subarray(st, st + w.csize);
      files[w.name] = w.method === 8 ? await inflate(raw) : raw.slice();
    }));
  };
  const queue = spans.slice();
  await Promise.all(Array.from({ length: 4 }, async () => { while (queue.length) await fetchSpan(queue.shift()); }));
  const result = { version: rel.id, files };
  cacheSet(CACHE_VER + ':' + rel.id, result).catch(() => {});
  cacheSet(CACHE_VER + ':last', result).catch(() => {});
  return result;
}

/** Biome climate + colour info from the game's biome definitions. */
export function biomeInfo(data) {
  const dec = new TextDecoder(), biomes = {};
  for (const [path, bytes] of Object.entries(data.files)) {
    const m = path.match(/^data\/minecraft\/worldgen\/biome\/(.+)\.json$/);
    if (!m) continue;
    const json = JSON.parse(dec.decode(bytes));
    biomes['minecraft:' + m[1]] = { temperature: json.temperature, downfall: json.downfall, effects: json.effects || {}, sky: json.attributes?.['minecraft:visual/sky_color'] };
  }
  return { biomes };
}

/**
 * Everything the Rust engine needs, as one JSON text plus the structure template files:
 * worldgen (density functions, noises, settings, material rules), structures (pools,
 * processors, tags), block models, atlas slots and biome tints.
 */
export function engineBundle(data, tints, atlasModels) {
  const dec = new TextDecoder();
  const cats = { density_function: {}, noise: {}, noise_settings: {}, material_rule: {}, material_condition: {}, template_pool: {}, structure: {}, structure_set: {}, processor_list: {}, tags_biome: {}, tags_block: {}, placed_feature: {}, feature: {}, block_state_provider: {}, biome_features: {} };
  const files = {};
  for (const [path, bytes] of Object.entries(data.files)) {
    if (path.endsWith('.nbt')) { files[path] = bytes; continue; }
    let m = path.match(/^data\/minecraft\/worldgen\/(density_function|noise|noise_settings|material_rule|material_condition|template_pool|structure|structure_set|processor_list|placed_feature|feature|block_state_provider)\/(.+)\.json$/);
    let cat, id;
    if (m) { cat = m[1]; id = 'minecraft:' + m[2]; }
    else if ((m = path.match(/^data\/minecraft\/worldgen\/biome\/(.+)\.json$/))) { cats.biome_features['minecraft:' + m[1]] = JSON.parse(dec.decode(bytes)).features || []; continue; }
    else if ((m = path.match(/^data\/minecraft\/tags\/worldgen\/biome\/(.+)\.json$/))) { cat = 'tags_biome'; id = 'minecraft:' + m[1]; }
    else if ((m = path.match(/^data\/minecraft\/tags\/block\/(.+)\.json$/))) { cat = 'tags_block'; id = 'minecraft:' + m[1]; }
    else continue;
    cats[cat][id] = JSON.parse(dec.decode(bytes));
  }
  const { blockstates, models, tex, alpha, cols, rows, cell, pad } = atlasModels;
  const bundle = JSON.stringify({ version: data.version, ...cats, blockstates, models, atlas: { tex, alpha, cols, rows, cell, pad }, tints });
  return { bundle, files };
}

/** Per-biome grass / foliage / water colours using the game's colormaps and modifiers. */
export async function biomeTints(data, payload) {
  const read = async (name) => {
    const bytes = data.files['assets/minecraft/textures/colormap/' + name + '.png']; if (!bytes) return null;
    const bmp = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
    const c = new OffscreenCanvas(bmp.width, bmp.height).getContext('2d'); c.drawImage(bmp, 0, 0);
    return c.getImageData(0, 0, bmp.width, bmp.height);
  };
  const grass = await read('grass'), foliage = await read('foliage');
  const sample = (img, t, d) => {
    if (!img) return 0x7fb238;
    t = Math.min(1, Math.max(0, t)); d = Math.min(1, Math.max(0, d)) * t;
    const x = Math.floor((1 - t) * 255), y = Math.floor((1 - d) * 255), i = (y * img.width + x) * 4;
    return (img.data[i] << 16) | (img.data[i + 1] << 8) | img.data[i + 2];
  };
  const hex = (s) => typeof s === 'string' ? parseInt(s.replace('#', ''), 16) : typeof s === 'number' ? s : null;
  const tints = {};
  for (const [id, b] of Object.entries(payload.biomes)) {
    const e = b.effects;
    let g = hex(e.grass_color) ?? sample(grass, b.temperature ?? 0.5, b.downfall ?? 0.5);
    if (e.grass_color_modifier === 'dark_forest') g = (((g & 0xfefefe) + 0x28340a) >> 1);
    if (e.grass_color_modifier === 'swamp') g = 0x6a7039;
    const f = hex(e.foliage_color) ?? sample(foliage, b.temperature ?? 0.5, b.downfall ?? 0.5);
    tints[id] = { grass: g, foliage: f, water: hex(e.water_color) ?? 0x3f76e4, sky: hex(b.sky) ?? 0x78a7ff, cold: (b.temperature ?? 0.5) < 0.15, temp: b.temperature ?? 0.5 };
  }
  return tints;
}

/** Block texture PNG bytes by short name ("stone", "grass_block_top", …). */
export function blockTexture(data, name) { return data.files['assets/minecraft/textures/block/' + name + '.png'] || null; }

/**
 * Pack every block texture into one atlas (16 px tiles, power-of-two size so mipmaps stay
 * inside tiles). Returns { canvas, models: { blockstates, models, tex, alpha, cols, rows } }.
 * alpha per slot: 0 opaque, 1 cut-out (binary alpha), 2 translucent.
 */
export async function buildAtlas(data) {
  const dec = new TextDecoder(), blockstates = {}, models = {}, pngs = [];
  for (const [path, bytes] of Object.entries(data.files)) {
    let m;
    if ((m = path.match(/^assets\/minecraft\/blockstates\/(.+)\.json$/))) blockstates[m[1]] = JSON.parse(dec.decode(bytes));
    else if ((m = path.match(/^assets\/minecraft\/models\/(block\/.+)\.json$/))) models[m[1]] = JSON.parse(dec.decode(bytes));
    else if ((m = path.match(/^assets\/minecraft\/textures\/block\/([^/]+)\.png$/))) pngs.push([m[1], bytes]);
  }
  pngs.sort((a, b) => a[0] < b[0] ? -1 : 1);
  // each 16px texture sits in a 32px cell with its edge pixels repeated 8px outwards, so the
  // smaller mipmaps used for distant (top-down) views don't blend in the neighbouring texture
  const CELL = 32, PAD = 8;
  const n = pngs.length + 1, cols = 64, rows = 1 << Math.ceil(Math.log2(Math.ceil(n / cols)));
  const cv = document.createElement('canvas'); cv.width = cols * CELL; cv.height = rows * CELL;
  const g = cv.getContext('2d', { willReadFrequently: true });
  // slot 0: neutral speckle for anything without a texture
  for (let i = 0; i < 256; i++) { const v = 110 + ((i * 2654435761) >>> 24) % 40; g.fillStyle = `rgb(${v},${v},${v})`; g.fillRect(PAD + i % 16, PAD + (i >> 4), 1, 1); }
  const gutter = (x, y) => {
    g.drawImage(cv, x, y, 1, 16, x - PAD, y, PAD, 16); g.drawImage(cv, x + 15, y, 1, 16, x + 16, y, PAD, 16);
    g.drawImage(cv, x - PAD, y, 16 + 2 * PAD, 1, x - PAD, y - PAD, 16 + 2 * PAD, PAD);
    g.drawImage(cv, x - PAD, y + 15, 16 + 2 * PAD, 1, x - PAD, y + 16, 16 + 2 * PAD, PAD);
  };
  gutter(PAD, PAD);
  const tex = {}, alpha = new Uint8Array(n);
  const bmps = await Promise.all(pngs.map(([, b]) => createImageBitmap(new Blob([b], { type: 'image/png' })).catch(() => null)));
  pngs.forEach(([name], k) => {
    const bmp = bmps[k], slot = k + 1; if (!bmp) return;
    const x = (slot % cols) * CELL + PAD, y = ((slot / cols) | 0) * CELL + PAD, s = bmp.width; // animated strips: first frame
    g.drawImage(bmp, 0, 0, s, Math.min(s, bmp.height), x, y, 16, 16);
    const px = g.getImageData(x, y, 16, 16).data;
    gutter(x, y);
    let cutout = 0, partial = 0;
    for (let i = 3; i < px.length; i += 4) { const a = px[i]; if (a < 250) { if (a < 8) cutout++; else partial++; } }
    alpha[slot] = partial > 12 ? 2 : (cutout || partial) ? 1 : 0;
    tex[name] = slot; bmp.close?.();
  });
  return { canvas: cv, models: { blockstates, models, tex, alpha: Array.from(alpha), cols, rows, cell: CELL, pad: PAD } };
}
