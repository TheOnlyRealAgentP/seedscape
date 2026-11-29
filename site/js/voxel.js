// Blocky (voxel) terrain: procedural pixel textures, optional user-supplied textures,
// chunked meshing of a 1-block heightfield with layered cliffs, trees, water and lava.
import * as THREE from 'three';

// ---------------------------------------------------------------------------
// Texture keys. `paths` are tried (in order) inside a resource pack / game .jar.
// `tint` = texture is grayscale and gets the biome colour from vertex colours.
// ---------------------------------------------------------------------------
const B = 'assets/minecraft/textures/block/', OLD = 'assets/minecraft/textures/blocks/';
const P = (...names) => names.flatMap(n => [B + n + '.png', OLD + n + '.png']);
export const BE_NAMES = {"grass_top": ["grass_top.png"], "grass_side": ["grass_side_carried.png"], "dirt": ["dirt.png"], "stone": ["stone.png"], "deepslate": ["deepslate.png", "deepslate/deepslate.png", "stone.png"], "sand": ["sand.png"], "red_sand": ["red_sand.png"], "sandstone": ["sandstone_normal.png"], "gravel": ["gravel.png"], "clay": ["clay.png"], "snow": ["snow.png"], "snow_side": ["grass_side_snowed.png"], "ice": ["ice_packed.png", "ice.png"], "terracotta": ["hardened_clay_stained_white.png", "hardened_clay.png"], "mycelium_top": ["mycelium_top.png"], "mycelium_side": ["mycelium_side.png"], "mud": ["mud.png", "dirt.png"], "podzol_top": ["dirt_podzol_top.png"], "netherrack": ["netherrack.png"], "crimson_top": ["crimson_nylium_top.png", "netherrack.png"], "warped_top": ["warped_nylium_top.png", "netherrack.png"], "soul_sand": ["soul_sand.png"], "basalt": ["basalt_side.png", "netherrack.png"], "end_stone": ["end_stone.png"], "water": ["water_still_grey.png", "water_still.png"], "lava": ["lava_still.png"], "log": ["log_oak.png"], "birch_log": ["log_birch.png"], "spruce_log": ["log_spruce.png"], "jungle_log": ["log_jungle.png"], "dark_log": ["log_big_oak.png"], "acacia_log": ["log_acacia.png"], "leaves": ["leaves_oak_opaque.png"], "spruce_leaves": ["leaves_spruce_opaque.png"], "cherry_leaves": ["cherry_leaves.png", "cherry_leaves_opaque.png", "leaves_oak_opaque.png"], "pale_leaves": ["pale_oak_leaves.png", "leaves_oak_opaque.png"]};
export const TEX = {
  grass_top: { tint: true, paths: P('grass_block_top', 'grass_top') },
  grass_side: { paths: P('grass_block_side', 'grass_side'), overlay: P('grass_block_side_overlay', 'grass_side_overlay') },
  dirt: { paths: P('dirt') },
  stone: { paths: P('stone') },
  deepslate: { paths: P('deepslate', 'stone') },
  sand: { paths: P('sand') },
  red_sand: { paths: P('red_sand', 'sand') },
  sandstone: { paths: P('sandstone', 'sandstone_normal') },
  gravel: { paths: P('gravel') },
  clay: { paths: P('clay') },
  snow: { paths: P('snow') },
  snow_side: { paths: P('grass_block_snow', 'grass_side_snowed') },
  ice: { paths: P('packed_ice', 'ice_packed', 'ice') },
  terracotta: { tint: true, paths: P('white_terracotta', 'hardened_clay_stained_white', 'terracotta', 'hardened_clay') },
  mycelium_top: { paths: P('mycelium_top') },
  mycelium_side: { paths: P('mycelium_side') },
  mud: { paths: P('mud', 'dirt') },
  podzol_top: { paths: P('podzol_top', 'dirt_podzol_top') },
  netherrack: { paths: P('netherrack') },
  crimson_top: { paths: P('crimson_nylium', 'netherrack') },
  warped_top: { paths: P('warped_nylium', 'netherrack') },
  soul_sand: { paths: P('soul_sand') },
  basalt: { paths: P('basalt_side', 'netherrack') },
  end_stone: { paths: P('end_stone') },
  water: { tint: true, paths: P('water_still', 'water_flow'), anim: true },
  lava: { paths: P('lava_still', 'lava_flow'), anim: true },
  log: { paths: P('oak_log', 'log_oak') },
  birch_log: { paths: P('birch_log', 'log_birch') },
  spruce_log: { paths: P('spruce_log', 'log_spruce') },
  jungle_log: { paths: P('jungle_log', 'log_jungle') },
  dark_log: { paths: P('dark_oak_log', 'log_big_oak') },
  acacia_log: { paths: P('acacia_log', 'log_acacia') },
  leaves: { tint: true, paths: P('oak_leaves', 'leaves_oak') },
  spruce_leaves: { tint: true, paths: P('spruce_leaves', 'leaves_spruce') },
  cherry_leaves: { paths: P('cherry_leaves', 'oak_leaves') },
  pale_leaves: { paths: P('pale_oak_leaves', 'oak_leaves') },
};

// ---------- procedural pixel textures (original art, generated at runtime) ----------
function rng(seed) { let s = seed >>> 0 || 1; return () => (s = Math.imul(s ^ (s >>> 15), 0x2c1b3c6d) ^ Math.imul(s ^ (s >>> 13), 0x297a2d39), ((s >>> 0) % 10000) / 10000); }
function px(ctx, x, y, c) { ctx.fillStyle = `rgb(${c[0] | 0},${c[1] | 0},${c[2] | 0})`; ctx.fillRect(x, y, 1, 1); }
function speckle(ctx, base, vary, seed, x0 = 0, y0 = 0, w = 16, h = 16) {
  const r = rng(seed);
  for (let y = y0; y < y0 + h; y++) for (let x = x0; x < x0 + w; x++) {
    const k = (r() - 0.5) * vary; px(ctx, x, y, [base[0] + k, base[1] + k, base[2] + k]);
  }
}
const PAINT = {
  grass_top: c => speckle(c, [150, 150, 150], 60, 11),
  dirt: c => { speckle(c, [134, 96, 67], 40, 12); const r = rng(5); for (let i = 0; i < 14; i++) px(c, r() * 16 | 0, r() * 16 | 0, [96, 68, 46]); },
  grass_side: c => { PAINT.dirt(c); const r = rng(13); for (let x = 0; x < 16; x++) { const d = 3 + (r() * 3 | 0); for (let y = 0; y < d; y++) px(c, x, y, [96 + r() * 30, 150 + r() * 30, 60 + r() * 20]); } },
  stone: c => { speckle(c, [125, 125, 125], 30, 14); const r = rng(9); for (let i = 0; i < 10; i++) { const x = r() * 15 | 0, y = r() * 15 | 0; px(c, x, y, [100, 100, 100]); px(c, x + 1, y, [100, 100, 100]); } },
  deepslate: c => { speckle(c, [78, 78, 84], 22, 15); for (let y = 2; y < 16; y += 4) for (let x = 0; x < 16; x++) if ((x + y) % 5) px(c, x, y, [62, 62, 68]); },
  sand: c => speckle(c, [219, 207, 163], 26, 16),
  red_sand: c => speckle(c, [190, 102, 33], 26, 17),
  sandstone: c => { speckle(c, [216, 203, 155], 18, 18); for (let x = 0; x < 16; x++) { px(c, x, 4, [196, 182, 134]); px(c, x, 11, [196, 182, 134]); } },
  gravel: c => { speckle(c, [131, 127, 126], 50, 19); const r = rng(3); for (let i = 0; i < 20; i++) px(c, r() * 16 | 0, r() * 16 | 0, [90, 85, 84]); },
  clay: c => speckle(c, [160, 166, 179], 18, 20),
  snow: c => speckle(c, [242, 248, 252], 10, 21),
  snow_side: c => { PAINT.dirt(c); const r = rng(22); for (let x = 0; x < 16; x++) { const d = 3 + (r() * 3 | 0); for (let y = 0; y < d; y++) px(c, x, y, [236 + r() * 12, 244, 250]); } },
  ice: c => { speckle(c, [160, 190, 245], 14, 23); for (let i = 0; i < 16; i++) px(c, i, (i * 7) % 16, [200, 220, 255]); },
  terracotta: c => speckle(c, [220, 220, 220], 18, 24),
  mycelium_top: c => speckle(c, [111, 99, 107], 40, 25),
  mycelium_side: c => { PAINT.dirt(c); const r = rng(26); for (let x = 0; x < 16; x++) { const d = 2 + (r() * 3 | 0); for (let y = 0; y < d; y++) px(c, x, y, [111, 99, 107]); } },
  mud: c => speckle(c, [60, 57, 60], 18, 27),
  podzol_top: c => speckle(c, [92, 63, 24], 40, 28),
  netherrack: c => { speckle(c, [111, 54, 53], 40, 29); const r = rng(4); for (let i = 0; i < 14; i++) px(c, r() * 16 | 0, r() * 16 | 0, [80, 30, 30]); },
  crimson_top: c => speckle(c, [130, 31, 31], 40, 30),
  warped_top: c => speckle(c, [43, 114, 101], 40, 31),
  soul_sand: c => { speckle(c, [81, 62, 50], 30, 32); const r = rng(7); for (let i = 0; i < 6; i++) { const x = r() * 13 | 0, y = r() * 13 | 0; px(c, x, y, [50, 38, 30]); px(c, x + 2, y, [50, 38, 30]); px(c, x + 1, y + 2, [50, 38, 30]); } },
  basalt: c => { speckle(c, [80, 81, 86], 20, 33); for (let x = 1; x < 16; x += 3) for (let y = 0; y < 16; y++) if (y % 6) px(c, x, y, [64, 64, 70]); },
  end_stone: c => { speckle(c, [219, 222, 158], 22, 34); const r = rng(8); for (let i = 0; i < 12; i++) px(c, r() * 16 | 0, r() * 16 | 0, [196, 198, 132]); },
  water: c => { speckle(c, [200, 200, 200], 20, 35); for (let y = 0; y < 16; y += 4) for (let x = 0; x < 16; x++) if ((x + y) % 7 < 3) px(c, x, y, [235, 235, 235]); },
  lava: c => { speckle(c, [214, 90, 20], 50, 36); const r = rng(2); for (let i = 0; i < 18; i++) px(c, r() * 16 | 0, r() * 16 | 0, [252, 190, 60]); },
  log: c => { speckle(c, [109, 85, 50], 20, 37); for (let x = 0; x < 16; x += 3) for (let y = 0; y < 16; y++) px(c, x, y, [86, 66, 38]); },
  birch_log: c => { speckle(c, [216, 215, 210], 12, 38); const r = rng(6); for (let i = 0; i < 10; i++) { const x = r() * 14 | 0, y = r() * 16 | 0; px(c, x, y, [50, 50, 46]); px(c, x + 1, y, [50, 50, 46]); } },
  spruce_log: c => { speckle(c, [58, 37, 16], 16, 39); for (let x = 1; x < 16; x += 3) for (let y = 0; y < 16; y++) px(c, x, y, [44, 28, 12]); },
  jungle_log: c => { speckle(c, [85, 67, 25], 20, 40); for (let y = 0; y < 16; y += 3) for (let x = 0; x < 16; x++) if (x % 4) px(c, x, y, [70, 54, 18]); },
  dark_log: c => { speckle(c, [60, 46, 26], 16, 41); for (let x = 0; x < 16; x += 4) for (let y = 0; y < 16; y++) px(c, x, y, [44, 33, 18]); },
  acacia_log: c => { speckle(c, [103, 96, 86], 18, 42); for (let x = 2; x < 16; x += 4) for (let y = 0; y < 16; y++) px(c, x, y, [82, 76, 66]); },
  leaves: c => { const r = rng(43); for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const v = r(); px(c, x, y, v < 0.18 ? [60, 60, 60] : [140 + v * 60, 140 + v * 60, 140 + v * 60]); } },
  spruce_leaves: c => { const r = rng(44); for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const v = r(); px(c, x, y, v < 0.22 ? [50, 50, 50] : [120 + v * 50, 120 + v * 50, 120 + v * 50]); } },
  cherry_leaves: c => { const r = rng(45); for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const v = r(); px(c, x, y, v < 0.15 ? [200, 120, 150] : [240, 170 + v * 40, 200]); } },
  pale_leaves: c => { const r = rng(46); for (let y = 0; y < 16; y++) for (let x = 0; x < 16; x++) { const v = r(); px(c, x, y, v < 0.18 ? [110, 115, 105] : [160 + v * 30, 168 + v * 30, 155 + v * 30]); } },
};

function canvasTex(cv) {
  const t = new THREE.CanvasTexture(cv);
  t.magFilter = THREE.NearestFilter; t.minFilter = THREE.NearestMipmapLinearFilter; t.generateMipmaps = true;
  t.wrapS = t.wrapT = THREE.RepeatWrapping; t.colorSpace = THREE.SRGBColorSpace; t.anisotropy = 4;
  return t;
}
export function proceduralTextures() {
  const out = {};
  for (const k of Object.keys(TEX)) {
    const cv = document.createElement('canvas'); cv.width = cv.height = 16;
    PAINT[k](cv.getContext('2d')); out[k] = canvasTex(cv);
  }
  return out;
}

// ---------- reading textures from the user's own .jar / resource pack .zip (local only) ----------
async function inflateRaw(bytes) {
  const ds = new DecompressionStream('deflate-raw');
  const buf = await new Response(new Blob([bytes]).stream().pipeThrough(ds)).arrayBuffer();
  return new Uint8Array(buf);
}
async function readZipEntries(file, wanted) {
  const buf = new Uint8Array(await file.arrayBuffer()), dv = new DataView(buf.buffer);
  let eocd = -1;
  for (let i = buf.length - 22; i >= Math.max(0, buf.length - 70000); i--) if (dv.getUint32(i, true) === 0x06054b50) { eocd = i; break; }
  if (eocd < 0) throw new Error('Not a zip/jar file');
  const count = dv.getUint16(eocd + 10, true); let p = dv.getUint32(eocd + 16, true);
  const dec = new TextDecoder(), found = new Map();
  for (let i = 0; i < count; i++) {
    if (dv.getUint32(p, true) !== 0x02014b50) break;
    const method = dv.getUint16(p + 10, true), csize = dv.getUint32(p + 20, true);
    const nlen = dv.getUint16(p + 28, true), xlen = dv.getUint16(p + 30, true), clen = dv.getUint16(p + 32, true), off = dv.getUint32(p + 42, true);
    const name = dec.decode(buf.subarray(p + 46, p + 46 + nlen));
    if (!wanted || wanted.has(name)) {
      if (name.endsWith('/')) { p += 46 + nlen + xlen + clen; continue; }
      const ln = dv.getUint16(off + 26, true), lx = dv.getUint16(off + 28, true), start = off + 30 + ln + lx;
      const data = buf.subarray(start, start + csize);
      found.set(name, method === 0 ? data : await inflateRaw(data));
    }
    p += 46 + nlen + xlen + clen;
  }
  return found;
}
async function pngToCanvas(bytes, overlayBytes) {
  const bmp = await createImageBitmap(new Blob([bytes], { type: 'image/png' }));
  const s = bmp.width; // animated textures are vertical strips: keep the first frame
  const cv = document.createElement('canvas'); cv.width = cv.height = s;
  const c = cv.getContext('2d'); c.imageSmoothingEnabled = false; c.drawImage(bmp, 0, 0, s, s, 0, 0, s, s);
  if (overlayBytes) {
    // grass side overlay is grayscale: tint it a neutral grass green and draw on top
    const ob = await createImageBitmap(new Blob([overlayBytes], { type: 'image/png' }));
    const oc = document.createElement('canvas'); oc.width = oc.height = s; const o = oc.getContext('2d');
    o.drawImage(ob, 0, 0, s, s, 0, 0, s, s); o.globalCompositeOperation = 'multiply'; o.fillStyle = '#7fb24c'; o.fillRect(0, 0, s, s);
    o.globalCompositeOperation = 'destination-in'; o.drawImage(ob, 0, 0, s, s, 0, 0, s, s);
    c.drawImage(oc, 0, 0);
  }
  return cv;
}
// Bedrock .brarchive: 8-byte magic, u32 count, u32 version, then count x 256-byte entries
// (u8 nameLen, name[247], u32 offset, u32 size), then the data block.
function parseBrarchive(buf) {
  const dv = new DataView(buf.buffer, buf.byteOffset, buf.byteLength), count = dv.getUint32(8, true);
  if (count > 100000 || 16 + count * 256 > buf.length) throw new Error('Not a texture archive');
  const base = 16 + count * 256, dec = new TextDecoder(), out = new Map();
  for (let i = 0; i < count; i++) {
    const o = 16 + i * 256, n = buf[o], name = dec.decode(buf.subarray(o + 1, o + 1 + n));
    const off = dv.getUint32(o + 248, true), size = dv.getUint32(o + 252, true);
    out.set(name, buf.subarray(base + off, base + off + size));
  }
  return out;
}

/** Load textures from the user's own files: Bedrock .brarchive(s), or a Java .jar / resource pack .zip / .mcpack.
 *  Returns { textures, matched, total, raw } (raw = key -> PNG bytes, for caching). */
export async function texturesFromFiles(fileList, fallback) {
  const byName = new Map(); // bare file name -> bytes (Bedrock), full path -> bytes (Java)
  const wanted = new Set();
  for (const t of Object.values(TEX)) { t.paths.forEach(p => wanted.add(p)); (t.overlay || []).forEach(p => wanted.add(p)); }
  for (const f of fileList) {
    const head = new Uint8Array(await f.slice(0, 8).arrayBuffer());
    if (head[0] === 0x50 && head[1] === 0x4b) {
      // zip: Java paths, or Bedrock pack with textures/blocks/*.png
      const beWanted = new Set();
      for (const list of Object.values(BE_NAMES)) for (const n of list) { beWanted.add('textures/blocks/' + n); }
      const all = new Set([...wanted, ...beWanted]);
      const found = await readZipEntriesLoose(f, all);
      for (const [k, v] of found) byName.set(k.startsWith('textures/blocks/') ? k.slice(16) : k, v);
      for (const [k, v] of found) byName.set(k, v);
    } else {
      const m = parseBrarchive(new Uint8Array(await f.arrayBuffer()));
      const prefix = /deepslate/i.test(f.name) ? 'deepslate/' : '';
      for (const [k, v] of m) { if (!byName.has(prefix + k)) byName.set(prefix + k, v); if (!byName.has(k)) byName.set(k, v); }
    }
  }
  const raw = {};
  for (const [k, t] of Object.entries(TEX)) {
    const jp = t.paths.find(p => byName.has(p));
    if (jp) { raw[k] = { png: byName.get(jp), ov: (t.overlay || []).map(p => byName.get(p)).find(Boolean) || null }; continue; }
    const bn = (BE_NAMES[k] || []).find(n => byName.has(n));
    if (bn) raw[k] = { png: byName.get(bn), ov: null };
  }
  return { ...(await texturesFromRaw(raw, fallback)), raw };
}
export async function texturesFromRaw(raw, fallback) {
  const out = { ...fallback }; let matched = 0;
  for (const [k, r] of Object.entries(raw)) {
    try { out[k] = canvasTex(await pngToCanvas(r.png, r.ov)); matched++; } catch { /* keep fallback */ }
  }
  return { textures: out, matched, total: Object.keys(TEX).length };
}
async function readZipEntriesLoose(file, wanted) {
  // like readZipEntries but also matches entries nested under a top-level folder (common in .mcpack/.zip packs)
  const all = await readZipEntries(file, null);
  const out = new Map();
  for (const [name, data] of all) {
    if (wanted.has(name)) { out.set(name, data); continue; }
    const i = name.indexOf('/'); const rest = i >= 0 ? name.slice(i + 1) : null;
    if (rest && wanted.has(rest)) out.set(rest, data);
  }
  return out;
}

// ---------- local cache (IndexedDB) so the user's textures load automatically next time ----------
function idb() { return new Promise((res, rej) => { const r = indexedDB.open('seedscape', 1); r.onupgradeneeded = () => r.result.createObjectStore('kv'); r.onsuccess = () => res(r.result); r.onerror = () => rej(r.error); }); }
export async function cacheSet(key, val) { const db = await idb(); return new Promise((res, rej) => { const tx = db.transaction('kv', 'readwrite'); tx.objectStore('kv').put(val, key); tx.oncomplete = res; tx.onerror = () => rej(tx.error); }); }
export async function cacheGet(key) { const db = await idb(); return new Promise((res, rej) => { const tx = db.transaction('kv', 'readonly'); const q = tx.objectStore('kv').get(key); q.onsuccess = () => res(q.result); q.onerror = () => rej(q.error); }); }

/** Load textures from a user-chosen file. Returns { textures, matched, total }. Missing ones fall back to procedural. */
export async function texturesFromFile(file, fallback) {
  const wanted = new Set();
  for (const t of Object.values(TEX)) { t.paths.forEach(p => wanted.add(p)); (t.overlay || []).forEach(p => wanted.add(p)); }
  const files = await readZipEntries(file, wanted);
  const out = { ...fallback }; let matched = 0;
  for (const [k, t] of Object.entries(TEX)) {
    const path = t.paths.find(p => files.has(p)); if (!path) continue;
    const ov = t.overlay && t.overlay.find(p => files.has(p));
    try { out[k] = canvasTex(await pngToCanvas(files.get(path), ov ? files.get(ov) : null)); matched++; } catch { /* keep fallback */ }
  }
  return { textures: out, matched, total: Object.keys(TEX).length };
}

// ---------------------------------------------------------------------------
// Biome → surface rules
// ---------------------------------------------------------------------------
const GRASS = { plains: 0x91bd59, forest: 0x79c05a, dark: 0x507a32, jungle: 0x59c93c, swamp: 0x6a7039, savanna: 0xbfb755, taiga: 0x86b783, snowy: 0x80b497, badlands: 0x90814d, birch: 0x88bb67, cherry: 0xb6db61, meadow: 0x83bb6d, mushroom: 0x55c93f, pale: 0x778272 };
const FOLIAGE = { plains: 0x77ab2f, forest: 0x59ae30, dark: 0x3c6b20, jungle: 0x30bb0b, swamp: 0x6a7039, savanna: 0xaea42a, taiga: 0x68a464, snowy: 0x60a17b, birch: 0x80a755, spruce: 0x619961, mangrove: 0x8db127, pale: 0x878d76 };
const WATER = { default: 0x3f76e4, swamp: 0x617b64, warm: 0x43d5ee, lukewarm: 0x45adf2, cold: 0x3d57d6, frozen: 0x3938c9, mangrove: 0x3a7a6a };

function surfaceRule(name, dim) {
  const n = name || '';
  if (dim === -1) {
    if (/crimson/.test(n)) return { top: 'crimson_top', side: 'netherrack', under: 'netherrack', deep: 'netherrack' };
    if (/warped/.test(n)) return { top: 'warped_top', side: 'netherrack', under: 'netherrack', deep: 'netherrack' };
    if (/soul/.test(n)) return { top: 'soul_sand', side: 'soul_sand', under: 'soul_sand', deep: 'netherrack' };
    if (/basalt/.test(n)) return { top: 'basalt', side: 'basalt', under: 'basalt', deep: 'basalt' };
    return { top: 'netherrack', side: 'netherrack', under: 'netherrack', deep: 'netherrack' };
  }
  if (dim === 1) return { top: 'end_stone', side: 'end_stone', under: 'end_stone', deep: 'end_stone' };
  const r = { top: 'grass_top', side: 'grass_side', under: 'dirt', deep: 'stone', grass: GRASS.plains, foliage: FOLIAGE.plains, water: WATER.default, trees: 0, tree: 'oak' };
  const set = (o) => Object.assign(r, o);
  if (/ocean/.test(n)) set({ top: /deep/.test(n) ? 'gravel' : 'sand', side: 'sand', under: 'sand', water: /warm/.test(n) && !/luke/.test(n) ? WATER.warm : /lukewarm/.test(n) ? WATER.lukewarm : /frozen/.test(n) ? WATER.frozen : /cold/.test(n) ? WATER.cold : WATER.default, ice: /frozen/.test(n) });
  else if (/river/.test(n)) set({ top: 'sand', side: 'sand', under: 'clay', ice: /frozen/.test(n) });
  else if (/snowy_beach/.test(n)) set({ top: 'snow', side: 'snow_side', under: 'sand' });
  else if (/beach|shore/.test(n)) set(/stony/.test(n) ? { top: 'stone', side: 'stone', under: 'stone' } : { top: 'sand', side: 'sand', under: 'sandstone' });
  else if (/desert/.test(n)) set({ top: 'sand', side: 'sand', under: 'sandstone', deep: 'sandstone', grass: GRASS.savanna });
  else if (/badlands|mesa/.test(n)) set({ top: 'red_sand', side: 'terracotta', under: 'terracotta', deep: 'terracotta', bands: true, trees: /wooded/.test(n) ? 0.01 : 0, tree: 'oak', grass: GRASS.badlands });
  else if (/mushroom/.test(n)) set({ top: 'mycelium_top', side: 'mycelium_side', grass: GRASS.mushroom });
  else if (/stony_peaks|gravelly/.test(n)) set({ top: /gravelly/.test(n) ? 'gravel' : 'stone', side: 'stone', under: 'stone' });
  else if (/jagged|frozen_peaks/.test(n)) set({ top: 'snow', side: 'stone', under: 'stone', peak: true });
  else if (/ice_spikes/.test(n)) set({ top: 'snow', side: 'snow_side', under: 'ice' });
  else if (/snow|frozen|grove/.test(n)) set({ top: 'snow', side: 'snow_side', grass: GRASS.snowy, foliage: FOLIAGE.spruce, trees: /taiga|grove/.test(n) ? 0.04 : 0.002, tree: 'spruce' });
  else if (/mangrove/.test(n)) set({ top: 'mud', side: 'mud', under: 'mud', grass: GRASS.swamp, foliage: FOLIAGE.mangrove, water: WATER.mangrove, trees: 0.03, tree: 'mangrove' });
  else if (/swamp/.test(n)) set({ grass: GRASS.swamp, foliage: FOLIAGE.swamp, water: WATER.swamp, trees: 0.012, tree: 'swamp' });
  else if (/bamboo|jungle/.test(n)) set({ grass: GRASS.jungle, foliage: FOLIAGE.jungle, trees: /sparse/.test(n) ? 0.012 : 0.05, tree: 'jungle' });
  else if (/cherry/.test(n)) set({ grass: GRASS.cherry, trees: 0.02, tree: 'cherry' });
  else if (/pale_garden/.test(n)) set({ grass: GRASS.pale, foliage: FOLIAGE.pale, trees: 0.07, tree: 'pale' });
  else if (/dark_forest/.test(n)) set({ grass: GRASS.dark, foliage: FOLIAGE.dark, trees: 0.09, tree: 'dark' });
  else if (/birch/.test(n)) set({ grass: GRASS.birch, foliage: FOLIAGE.birch, trees: 0.035, tree: 'birch' });
  else if (/old_growth.*(spruce|pine)|giant/.test(n)) set({ top: 'podzol_top', side: 'dirt', grass: GRASS.taiga, foliage: FOLIAGE.spruce, trees: 0.06, tree: 'tallspruce' });
  else if (/taiga/.test(n)) set({ grass: GRASS.taiga, foliage: FOLIAGE.spruce, trees: 0.04, tree: 'spruce' });
  else if (/windswept_savanna|savanna/.test(n)) set({ grass: GRASS.savanna, foliage: FOLIAGE.savanna, trees: 0.006, tree: 'acacia' });
  else if (/windswept|hills|mountain|extreme/.test(n)) set({ grass: GRASS.taiga, foliage: FOLIAGE.spruce, trees: /forest/.test(n) ? 0.02 : 0.003, tree: 'spruce', rocky: true });
  else if (/meadow/.test(n)) set({ grass: GRASS.meadow, trees: 0.001 });
  else if (/flower_forest|forest/.test(n)) set({ grass: GRASS.forest, foliage: FOLIAGE.forest, trees: 0.03, tree: 'oakbirch' });
  else if (/plains|sunflower/.test(n)) set({ trees: 0.0025 });
  return r;
}

// badlands terracotta colour bands (original palette)
const BANDS = [0xd8a27f, 0xa35130, 0xe3c7a8, 0xb46a3e, 0xc79766, 0x9a4f35, 0xe0b080, 0x8f5a44, 0xd9b48f, 0xa76b4a];

// ---------------------------------------------------------------------------
// Mesh building
// ---------------------------------------------------------------------------
class Buckets {
  constructor() { this.m = new Map(); }
  get(k) { let b = this.m.get(k); if (!b) { b = { p: [], n: [], uv: [], c: [], i: [] }; this.m.set(k, b); } return b; }
  quad(k, a, b, c, d, nrm, uw, vh, col) {
    const bk = this.get(k), base = bk.p.length / 3;
    bk.p.push(...a, ...b, ...c, ...d);
    for (let i = 0; i < 4; i++) bk.n.push(...nrm);
    bk.uv.push(0, 0, uw, 0, uw, vh, 0, vh);
    for (let i = 0; i < 4; i++) bk.c.push(col[0], col[1], col[2]);
    bk.i.push(base, base + 1, base + 2, base, base + 2, base + 3);
  }
}
const SHADE = { top: 1, bottom: 0.5, x: 0.82, z: 0.68 };
function rgb(hex, f = 1) { return [((hex >> 16) & 255) / 255 * f, ((hex >> 8) & 255) / 255 * f, (hex & 255) / 255 * f]; }
const WHITE = [1, 1, 1];
const mul = (c, f) => [c[0] * f, c[1] * f, c[2] * f];

/** Vertical wall on column side. dir: 0=+x,1=-x,2=+z,3=-z. Spans y0..y1 (block bottoms; top at y1+1). */
function wall(bk, key, x, z, dir, y0, y1, col) {
  if (y1 < y0) return;
  const t = y1 + 1, h = t - y0, f = dir < 2 ? SHADE.x : SHADE.z, c = mul(col, f);
  if (dir === 0) bk.quad(key, [x + 1, y0, z + 1], [x + 1, y0, z], [x + 1, t, z], [x + 1, t, z + 1], [1, 0, 0], 1, h, c);
  else if (dir === 1) bk.quad(key, [x, y0, z], [x, y0, z + 1], [x, t, z + 1], [x, t, z], [-1, 0, 0], 1, h, c);
  else if (dir === 2) bk.quad(key, [x, y0, z + 1], [x + 1, y0, z + 1], [x + 1, t, z + 1], [x, t, z + 1], [0, 0, 1], 1, h, c);
  else bk.quad(key, [x + 1, y0, z], [x, y0, z], [x, t, z], [x + 1, t, z], [0, 0, -1], 1, h, c);
}
function topFace(bk, key, x, z, y, col, w = 1, d = 1) {
  bk.quad(key, [x, y, z + d], [x + w, y, z + d], [x + w, y, z], [x, y, z], [0, 1, 0], w, d, col);
}
function box(bk, key, x0, y0, z0, x1, y1, z1, col, topKey) {
  const w = x1 - x0, h = y1 - y0, d = z1 - z0;
  bk.quad(topKey || key, [x0, y1, z1], [x1, y1, z1], [x1, y1, z0], [x0, y1, z0], [0, 1, 0], w, d, col);
  bk.quad(key, [x0, y0, z0], [x1, y0, z0], [x1, y0, z1], [x0, y0, z1], [0, -1, 0], w, d, mul(col, SHADE.bottom));
  bk.quad(key, [x1, y0, z1], [x1, y0, z0], [x1, y1, z0], [x1, y1, z1], [1, 0, 0], d, h, mul(col, SHADE.x));
  bk.quad(key, [x0, y0, z0], [x0, y0, z1], [x0, y1, z1], [x0, y1, z0], [-1, 0, 0], d, h, mul(col, SHADE.x));
  bk.quad(key, [x0, y0, z1], [x1, y0, z1], [x1, y1, z1], [x0, y1, z1], [0, 0, 1], w, h, mul(col, SHADE.z));
  bk.quad(key, [x1, y0, z0], [x0, y0, z0], [x0, y1, z0], [x1, y1, z0], [0, 0, -1], w, h, mul(col, SHADE.z));
}

function hash2(x, z, s) { let h = Math.imul(x, 374761393) ^ Math.imul(z, 668265263) ^ s; h = Math.imul(h ^ (h >>> 13), 1274126177); return ((h ^ (h >>> 16)) >>> 0) / 4294967296; }

/**
 * World grid: { x0, z0, size, H: Int16Array(size*size) top block y (or -999 void), R: rules per column, seaLevel, fluid }
 * Builds chunk meshes (CH x CH columns). Returns array of THREE.Mesh via callback, chunk by chunk.
 */
export function buildChunk(grid, cx0, cz0, CH, opts, materials) {
  const { size, H, R, x0, z0, dim, base, seed } = grid;
  const bk = new Buckets();
  const at = (i, j) => (i < 0 || j < 0 || i >= size || j >= size) ? null : H[j * size + i];
  const sea = dim === -1 ? 31 : 62;
  for (let j = cz0; j < Math.min(size, cz0 + CH); j++) for (let i = cx0; i < Math.min(size, cx0 + CH); i++) {
    const h = H[j * size + i]; const x = x0 + i, z = z0 + j;
    if (h <= -999) continue;
    const r = R[j * size + i];
    const steep = Math.max(...[[1, 0], [-1, 0], [0, 1], [0, -1]].map(([a, b]) => { const n = at(i + a, j + b); return n == null || n <= -999 ? 0 : h - n; }));
    // surface choice with height overrides
    let top = r.top, side = r.side, under = r.under, deep = r.deep;
    const underwater = dim !== 1 && h < sea;
    if (dim === 0) {
      if (underwater && top !== 'sand' && top !== 'gravel' && top !== 'mud') { top = h < 45 ? 'gravel' : 'sand'; side = top; under = top === 'gravel' ? 'gravel' : 'sand'; }
      else if (!underwater && h >= 200 && !r.bands && top !== 'sand') { top = 'snow'; side = steep > 3 ? 'stone' : 'snow_side'; }
      else if (!underwater && (r.rocky || h > 150) && steep >= 4 && top !== 'snow') { top = 'stone'; side = 'stone'; under = 'stone'; }
      else if (r.peak && steep >= 5) { side = 'stone'; }
    }
    const topCol = top === 'grass_top' ? rgb(r.grass) : top === 'terracotta' ? rgb(BANDS[((h % 10) + 10) % 10]) : WHITE;
    const y = h + 1;
    topFace(bk, top, x, z, y, topCol);
    // walls toward lower neighbours (area edge → down to diorama base)
    for (let dir = 0; dir < 4; dir++) {
      const [a, b] = [[1, 0], [-1, 0], [0, 1], [0, -1]][dir];
      let n = at(i + a, j + b);
      const edge = n == null;
      if (n == null || n <= -999) n = dim === 1 ? Math.max(h - 10 - ((hash2(x, z, 7) * 6) | 0), 0) - 1 : base - 1;
      if (n >= h) continue;
      // top block side
      const sideCol = side === 'terracotta' ? rgb(BANDS[((h % 10) + 10) % 10]) : WHITE;
      wall(bk, side, x, z, dir, h, h, sideCol);
      // under layers (3 blocks)
      const uTop = h - 1, uBot = Math.max(n + 1, h - 3);
      if (r.bands) for (let yy = uTop; yy >= Math.max(n + 1, h - 12); yy--) wall(bk, 'terracotta', x, z, dir, yy, yy, rgb(BANDS[((yy % 10) + 10) % 10]));
      else wall(bk, under, x, z, dir, uBot, uTop, WHITE);
      const dTop = r.bands ? h - 13 : h - 4;
      if (dTop >= n + 1) {
        if (dim === 0 && deep === 'stone') {
          wall(bk, 'stone', x, z, dir, Math.max(n + 1, 0), dTop, WHITE);
          if (n + 1 < 0) wall(bk, 'deepslate', x, z, dir, n + 1, Math.min(-1, dTop), WHITE);
        } else wall(bk, deep, x, z, dir, n + 1, dTop, WHITE);
      }
      // fluid wall on the diorama edge
      if (edge && opts.water && dim !== 1 && h < sea) wall(bk, dim === -1 ? 'lava' : 'water', x, z, dir, h + 1, sea, dim === -1 ? WHITE : rgb(r.water));
    }
    if (dim === 1 && h > -999) {
      // underside of floating islands
      const bot = Math.max(h - 10 - ((hash2(x, z, 7) * 6) | 0), 0);
      bk.quad('end_stone', [x, bot, z], [x + 1, bot, z], [x + 1, bot, z + 1], [x, bot, z + 1], [0, -1, 0], 1, 1, mul(WHITE, SHADE.bottom));
    }
    // fluid surface
    if (opts.water && dim !== 1 && h < sea) {
      if (dim === 0 && r.ice) topFace(bk, 'ice', x, z, sea + 1, WHITE);
      else topFace(bk, dim === -1 ? 'lava' : 'water', x, z, sea + 0.88, dim === -1 ? WHITE : rgb(r.water));
    }
    // trees (cosmetic, deterministic)
    if (opts.trees && dim === 0 && r.trees && !underwater && steep < 3 && (top === 'grass_top' || top === 'snow' || top === 'podzol_top' || top === 'mud') && i > 2 && j > 2 && i < size - 3 && j < size - 3) {
      if (hash2(x, z, seed) < r.trees) addTree(bk, r, x, y, z, hash2(x, z, seed ^ 0x55));
    }
  }
  const meshes = [];
  for (const [key, b] of bk.m) {
    if (!b.i.length) continue;
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(b.p, 3));
    g.setAttribute('normal', new THREE.Float32BufferAttribute(b.n, 3));
    g.setAttribute('uv', new THREE.Float32BufferAttribute(b.uv, 2));
    g.setAttribute('color', new THREE.Float32BufferAttribute(b.c, 3));
    g.setIndex(b.p.length / 3 > 65535 ? new THREE.Uint32BufferAttribute(b.i, 1) : new THREE.Uint16BufferAttribute(b.i, 1));
    g.computeBoundingSphere();
    const mesh = new THREE.Mesh(g, materials[key]); mesh.userData.key = key;
    mesh.castShadow = key !== 'water' && key !== 'lava'; mesh.receiveShadow = true;
    if (key === 'water') mesh.renderOrder = 2;
    meshes.push(mesh);
  }
  return meshes;
}

function addTree(bk, r, x, y, z, rnd) {
  const fol = rgb(r.foliage || FOLIAGE.plains);
  const kind = r.tree === 'oakbirch' ? (rnd < 0.3 ? 'birch' : 'oak') : r.tree;
  const H = (a, b) => a + ((rnd * 997) % 1) * (b - a) | 0;
  if (kind === 'spruce' || kind === 'tallspruce') {
    const h = kind === 'tallspruce' ? H(12, 18) : H(6, 9);
    box(bk, 'spruce_log', x, y, z, x + 1, y + h, z + 1, WHITE);
    const fc = rgb(FOLIAGE.spruce);
    let rad = kind === 'tallspruce' ? 3 : 2;
    for (let yy = y + Math.floor(h * 0.35); yy < y + h; yy += 2) {
      const rr = Math.max(1, Math.round(rad * (1 - (yy - y) / (h + 1)) + 0.4));
      box(bk, 'spruce_leaves', x - rr, yy, z - rr, x + 1 + rr, yy + 1, z + 1 + rr, fc);
    }
    box(bk, 'spruce_leaves', x, y + h, z, x + 1, y + h + 1, z + 1, fc);
    return;
  }
  if (kind === 'acacia') {
    const h = H(5, 7);
    box(bk, 'acacia_log', x, y, z, x + 1, y + h, z + 1, WHITE);
    box(bk, 'leaves', x - 3, y + h, z - 3, x + 4, y + h + 1, z + 4, fol);
    box(bk, 'leaves', x - 1, y + h + 1, z - 1, x + 2, y + h + 2, z + 2, fol);
    return;
  }
  if (kind === 'dark' || kind === 'pale') {
    const h = H(6, 8), log = 'dark_log';
    box(bk, log, x, y, z, x + 2, y + h, z + 2, WHITE);
    const lk = kind === 'pale' ? 'pale_leaves' : 'leaves', lc = kind === 'pale' ? WHITE : fol;
    box(bk, lk, x - 2, y + h - 2, z - 2, x + 4, y + h, z + 4, lc);
    box(bk, lk, x - 1, y + h, z - 1, x + 3, y + h + 1, z + 3, lc);
    return;
  }
  if (kind === 'jungle') {
    const big = rnd > 0.75, h = big ? H(14, 22) : H(5, 9), w = big ? 2 : 1;
    box(bk, 'jungle_log', x, y, z, x + w, y + h, z + w, WHITE);
    const rr = big ? 4 : 2;
    box(bk, 'leaves', x - rr, y + h - 2, z - rr, x + w + rr, y + h, z + w + rr, fol);
    box(bk, 'leaves', x - rr + 1, y + h, z - rr + 1, x + w + rr - 1, y + h + 1, z + w + rr - 1, fol);
    return;
  }
  if (kind === 'cherry') {
    const h = H(5, 7);
    box(bk, 'log', x, y, z, x + 1, y + h, z + 1, WHITE);
    box(bk, 'cherry_leaves', x - 3, y + h - 2, z - 3, x + 4, y + h, z + 4, WHITE);
    box(bk, 'cherry_leaves', x - 2, y + h, z - 2, x + 3, y + h + 1, z + 3, WHITE);
    return;
  }
  // oak / birch / swamp / mangrove
  const h = kind === 'birch' ? H(5, 7) : kind === 'mangrove' ? H(6, 9) : H(4, 6);
  const log = kind === 'birch' ? 'birch_log' : 'log';
  box(bk, log, x, y, z, x + 1, y + h, z + 1, WHITE);
  const rr = kind === 'swamp' ? 3 : 2;
  box(bk, 'leaves', x - rr, y + h - 3, z - rr, x + 1 + rr, y + h - 1, z + 1 + rr, kind === 'birch' ? rgb(FOLIAGE.birch) : fol);
  box(bk, 'leaves', x - 1, y + h - 1, z - 1, x + 2, y + h + 1, z + 2, kind === 'birch' ? rgb(FOLIAGE.birch) : fol);
}

export function makeMaterials(textures) {
  const mats = {};
  for (const k of Object.keys(TEX)) {
    const transparent = k === 'water';
    mats[k] = new THREE.MeshLambertMaterial({
      map: textures[k], vertexColors: true, transparent, opacity: transparent ? 0.78 : 1, depthWrite: !transparent,
      emissive: k === 'lava' ? new THREE.Color(0xff5a00) : new THREE.Color(0), emissiveIntensity: k === 'lava' ? 0.75 : 0,
      emissiveMap: k === 'lava' ? textures[k] : null,
    });
  }
  return mats;
}

/** Turn 1:4 heights into a 1-block grid. */
export function makeGrid({ x0, z0, size, H4, ids4, w4, x4, z4, dim, ruleFor, detail, noise, seed, mc118 }) {
  const H = new Int16Array(size * size), R = new Array(size * size);
  let minH = 9999;
  const sample = (fx, fz) => { // bilinear on 1:4 cell centres
    const gx = Math.max(0, Math.min(w4 - 1.001, fx)), gz = Math.max(0, Math.min(w4 - 1.001, fz));
    const ix = Math.floor(gx), iz = Math.floor(gz), u = gx - ix, v = gz - iz;
    const a = H4[iz * w4 + ix], b = H4[iz * w4 + ix + 1], c = H4[(iz + 1) * w4 + ix], d = H4[(iz + 1) * w4 + ix + 1];
    return (a * (1 - u) + b * u) * (1 - v) + (c * (1 - u) + d * u) * v;
  };
  for (let j = 0; j < size; j++) for (let i = 0; i < size; i++) {
    const x = x0 + i, z = z0 + j;
    const fx = (x - 2) / 4 - x4, fz = (z - 2) / 4 - z4;
    const id = ids4[Math.max(0, Math.min(w4 - 1, Math.round(fz))) * w4 + Math.max(0, Math.min(w4 - 1, Math.round(fx)))];
    const r = ruleFor(id);
    let h;
    if (dim === -1) {
      const n1 = noise(x / 70, z / 70, 4), n2 = noise(x / 18 + 99, z / 18, 3);
      h = 31 + Math.max(0, n1 - 0.38) * 150 + n2 * 14 - 6;
    } else {
      const raw = sample(fx, fz);
      if (dim === 1 && raw <= 0.5) { H[j * size + i] = -999; R[j * size + i] = r; continue; }
      h = raw;
      if (detail) {
        const above = Math.max(0, h - 62);
        const amp = dim === 1 ? 2 : 0.8 + Math.min(1, above / 50) * (mc118 ? 5 : 3);
        h += (noise(x / 26, z / 26, 3) - 0.5) * 2 * amp + (noise(x / 7 + 31, z / 7, 2) - 0.5) * 0.9;
      }
    }
    const hi = Math.round(h);
    H[j * size + i] = hi; R[j * size + i] = r; if (hi < minH) minH = hi;
  }
  return { x0, z0, size, H, R, dim, seed, base: Math.max(dim === 0 ? -64 : 0, minH - 8) };
}

export { surfaceRule };
