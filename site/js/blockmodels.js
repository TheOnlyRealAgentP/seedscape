// Minecraft block models, baked from the game's own blockstates + model JSON into quads
// that the chunk mesher can stamp out. Coordinates are 0..1 inside the block; UVs point into
// the shared texture atlas built on the main thread.

export const DIRS = ['down', 'up', 'north', 'south', 'west', 'east'];
export const DV = [[0, -1, 0], [0, 1, 0], [0, 0, -1], [0, 0, 1], [-1, 0, 0], [1, 0, 0]];
const SHADE = [0.5, 1, 0.8, 0.8, 0.6, 0.6];
const dirOf = (v) => { const [x, y, z] = v.map(Math.round); return y < 0 ? 0 : y > 0 ? 1 : z < 0 ? 2 : z > 0 ? 3 : x < 0 ? 4 : 5; };

// Face corners in [TL, BL, BR, TR] order as seen from outside (CCW), pixel units 0..16.
function corners(d, a, b) {
  const [x1, y1, z1] = a, [x2, y2, z2] = b;
  switch (d) {
    case 0: return [[x1, y1, z2], [x1, y1, z1], [x2, y1, z1], [x2, y1, z2]];
    case 1: return [[x1, y2, z1], [x1, y2, z2], [x2, y2, z2], [x2, y2, z1]];
    case 2: return [[x2, y2, z1], [x2, y1, z1], [x1, y1, z1], [x1, y2, z1]];
    case 3: return [[x1, y2, z2], [x1, y1, z2], [x2, y1, z2], [x2, y2, z2]];
    case 4: return [[x1, y2, z1], [x1, y1, z1], [x1, y1, z2], [x1, y2, z2]];
    default: return [[x2, y2, z2], [x2, y1, z2], [x2, y1, z1], [x2, y2, z1]];
  }
}
function defaultUV(d, a, b) {
  const [x1, y1, z1] = a, [x2, y2, z2] = b;
  switch (d) {
    case 0: return [x1, 16 - z2, x2, 16 - z1];
    case 1: return [x1, z1, x2, z2];
    case 2: return [16 - x2, 16 - y2, 16 - x1, 16 - y1];
    case 3: return [x1, 16 - y2, x2, 16 - y1];
    case 4: return [z1, 16 - y2, z2, 16 - y1];
    default: return [16 - z2, 16 - y2, 16 - z1, 16 - y1];
  }
}
// variant rotations (multiples of 90°) about the block centre
const rotX = (p) => [p[0], p[2], 16 - p[1]];
const rotY = (p) => [16 - p[2], p[1], p[0]];
const rotXv = (v) => [v[0], v[2], -v[1]];
const rotYv = (v) => [-v[2], v[1], v[0]];

const FOLIAGE = /^(oak|jungle|acacia|dark_oak|mangrove)_leaves$|^vine$/;
const GRASS = /^(grass_block|short_grass|tall_grass|fern|large_fern|potted_fern|sugar_cane|bush)$/;
function tintFor(name) {
  if (FOLIAGE.test(name)) return 2;
  if (name === 'birch_leaves') return 0x80a755;
  if (name === 'spruce_leaves') return 0x619961;
  if (name === 'lily_pad') return 0x208030;
  if (name === 'water_cauldron' || name === 'water') return 3;
  if (name === 'redstone_wire') return 0xb01010;
  if (/_stem$/.test(name)) return 0x9bb83a;
  if (GRASS.test(name)) return 1;
  return 1;
}

// Blocks drawn by entity renderers in the game (no element model): rough stand-ins.
function entityStandIn(name) {
  const box = (from, to, tex) => ({ elements: [{ from, to, faces: Object.fromEntries(DIRS.map(d => [d, { texture: typeof tex === 'string' ? tex : tex[d] }])) }] });
  if (/^(trapped_)?chest$/.test(name)) return box([1, 0, 1], [15, 14, 15], 'minecraft:block/oak_planks');
  if (name === 'ender_chest') return box([1, 0, 1], [15, 14, 15], 'minecraft:block/obsidian');
  let m = name.match(/^(\w+)_bed$/);
  if (m) return box([0, 0, 0], [16, 9, 16], { down: 'minecraft:block/oak_planks', up: `minecraft:block/${m[1]}_wool`, north: `minecraft:block/${m[1]}_wool`, south: `minecraft:block/${m[1]}_wool`, west: `minecraft:block/${m[1]}_wool`, east: `minecraft:block/${m[1]}_wool` });
  if (name === 'decorated_pot') return box([1, 0, 1], [15, 16, 15], 'minecraft:block/terracotta');
  m = name.match(/^(\w+?)_?shulker_box$/);
  if (m) return box([0, 0, 0], [16, 16, 16], `minecraft:block/${m[1] || 'purple'}_concrete`);
  return null;
}

export class BlockModels {
  /** data: { blockstates: {name: json}, models: {'block/x': json}, tex: {name: slot}, alpha: [0|1|2], cols, rows } */
  constructor(data) {
    Object.assign(this, data);
    this.baked = new Map(); this.resolved = new Map();
    this.W = this.cols * 16; this.H = this.rows * 16;
  }
  slotOf(tex) {
    if (!tex) return 0;
    const n = tex.replace(/^minecraft:/, '').replace(/^block\//, '');
    return this.tex[n] ?? 0;
  }
  /** Model JSON merged with its parents: { elements, textures, ao } */
  model(id) {
    id = id.replace(/^minecraft:/, '');
    let r = this.resolved.get(id);
    if (r) return r;
    const chain = [];
    for (let cur = id, guard = 0; cur && guard < 12; guard++) {
      const m = this.models[cur.replace(/^minecraft:/, '')];
      if (!m) break;
      chain.push(m); cur = m.parent;
    }
    const textures = {}; let elements = null, ao = true;
    for (let i = chain.length - 1; i >= 0; i--) {
      Object.assign(textures, chain[i].textures || {});
      if (chain[i].elements) elements = chain[i].elements;
      if (chain[i].ambientocclusion === false) ao = false;
    }
    r = { elements: elements || [], textures, ao };
    this.resolved.set(id, r);
    return r;
  }
  resolveTex(ref, textures) {
    for (let i = 0; i < 10 && ref && ref.startsWith('#'); i++) ref = textures[ref.slice(1)];
    return ref && !ref.startsWith('#') ? ref : null;
  }
  /** Which models a block state uses: [{model, x, y, uvlock}] */
  variants(name, props) {
    const bs = this.blockstates[name];
    if (!bs) return [];
    const pick = (v) => Array.isArray(v) ? v[0] : v;
    if (bs.variants) {
      const entries = Object.entries(bs.variants);
      for (const [k, v] of entries) {
        if (k === '' || k.split(',').every(kv => { const [a, b] = kv.split('='); return String(props[a]) === b; })) return [pick(v)];
      }
      return entries.length ? [pick(entries[0][1])] : [];
    }
    if (bs.multipart) {
      const when = (w) => {
        if (w.OR) return w.OR.some(when);
        if (w.AND) return w.AND.every(when);
        return Object.entries(w).every(([k, v]) => String(v).split('|').includes(String(props[k] ?? '')));
      };
      const out = [];
      for (const part of bs.multipart) if (!part.when || when(part.when)) out.push(pick(part.apply));
      return out;
    }
    return [];
  }

  /**
   * Bake a block state. Returns { quads, occl, cutout, empty } where each quad is
   * { p: Float32Array(12), uv: Float32Array(8), cull: dir|-1, dir, tint, layer, ao }.
   */
  bake(name, props = {}) {
    const key = name + JSON.stringify(props);
    let b = this.baked.get(key);
    if (b) return b;
    const short = name.replace(/^minecraft:/, '');
    const quads = [];
    let occl = false;
    const stand = entityStandIn(short);
    const parts = stand ? [{ standIn: stand }] : this.variants(short, props);
    const tint = tintFor(short);
    for (const v of parts) {
      const m = v.standIn ? { elements: v.standIn.elements, textures: {}, ao: true } : this.model(v.model || '');
      const rx = ((v.x || 0) / 90) & 3, ry = ((v.y || 0) / 90) & 3, uvlock = !!v.uvlock;
      for (const el of m.elements) {
        const from = el.from, to = el.to;
        const full = from[0] <= 0 && from[1] <= 0 && from[2] <= 0 && to[0] >= 16 && to[1] >= 16 && to[2] >= 16 && !el.rotation;
        let opaqueFaces = 0;
        for (let d = 0; d < 6; d++) {
          const f = el.faces && el.faces[DIRS[d]];
          if (!f) continue;
          const slot = this.slotOf(this.resolveTex(f.texture, m.textures));
          const layer = this.alpha[slot] || 0;
          let pts = corners(d, from, to);
          if (el.rotation) pts = pts.map(p => rotateEl(p, el.rotation));
          let n = DV[d], cull = f.cullface ? DIRS.indexOf(f.cullface === 'bottom' ? 'down' : f.cullface) : -1;
          let cv = cull >= 0 ? DV[cull] : null;
          for (let i = 0; i < rx; i++) { pts = pts.map(rotX); n = rotXv(n); if (cv) cv = rotXv(cv); }
          for (let i = 0; i < ry; i++) { pts = pts.map(rotY); n = rotYv(n); if (cv) cv = rotYv(cv); }
          const dir = dirOf(n);
          if (cv) cull = dirOf(cv);
          let uv = f.uv || defaultUV(d, from, to), frot = ((f.rotation || 0) / 90) & 3;
          if (uvlock && (rx || ry)) {
            const lo = [0, 1, 2].map(k => Math.min(...pts.map(p => p[k]))), hi = [0, 1, 2].map(k => Math.max(...pts.map(p => p[k])));
            uv = defaultUV(dir, lo, hi); frot = 0;
            pts = corners(dir, lo, hi);
          }
          const C = [[uv[0], uv[1]], [uv[0], uv[3]], [uv[2], uv[3]], [uv[2], uv[1]]];
          const P = new Float32Array(12), U = new Float32Array(8);
          const col = slot % this.cols, row = (slot / this.cols) | 0;
          for (let j = 0; j < 4; j++) {
            P[j * 3] = pts[j][0] / 16; P[j * 3 + 1] = pts[j][1] / 16; P[j * 3 + 2] = pts[j][2] / 16;
            const c = C[(j + frot) & 3];
            const u = Math.min(15.98, Math.max(0.02, c[0])), w = Math.min(15.98, Math.max(0.02, c[1]));
            U[j * 2] = (col * 16 + u) / this.W; U[j * 2 + 1] = (row * 16 + w) / this.H;
          }
          // smooth lighting only for faces lying on the block boundary
          const ax = dir >> 1, plane = (dir & 1) ? 1 : 0, coord = ax === 0 ? 1 : ax === 1 ? 2 : 0;
          const onEdge = !el.rotation && pts.every(p => Math.abs(p[coord] / 16 - ((dir === 0 || dir === 2 || dir === 4) ? 0 : 1)) < 1e-4);
          void plane;
          quads.push({ p: P, uv: U, cull, dir, tint: f.tintindex != null ? tint : 0, layer, ao: m.ao && onEdge, shade: el.shade === false ? 1 : SHADE[dir] });
          if (full && layer === 0) opaqueFaces++;
        }
        if (full && opaqueFaces === 6) occl = true;
      }
    }
    b = { quads, occl, empty: quads.length === 0, self: /glass|^ice$|packed_ice|blue_ice|slime_block|honey_block/.test(short) };
    this.baked.set(key, b);
    return b;
  }
}

function rotateEl(p, r) {
  const o = r.origin || [8, 8, 8], a = (r.angle || 0) * Math.PI / 180, c = Math.cos(a), s = Math.sin(a);
  let x = p[0] - o[0], y = p[1] - o[1], z = p[2] - o[2];
  const sc = r.rescale ? 1 / Math.cos(Math.abs(a)) : 1;
  if (r.axis === 'y') { const nx = x * c + z * s, nz = -x * s + z * c; x = nx * sc; z = nz * sc; }
  else if (r.axis === 'x') { const ny = y * c - z * s, nz = y * s + z * c; y = ny * sc; z = nz * sc; }
  else { const nx = x * c - y * s, ny = x * s + y * c; x = nx * sc; y = ny * sc; }
  return [x + o[0], y + o[1], z + o[2]];
}
