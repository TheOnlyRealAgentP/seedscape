// Structure buildings from the game's own templates: an independent port of how Minecraft
// assembles jigsaw structures (villages, outposts, bastions, ancient cities, trail ruins,
// trial chambers) plus template placement with the game's processors.
// Runs inside the worldgen workers; templates come from the Mojang jar (data/minecraft/structure).

let DS = null, S = null;          // deepslate module, structure data payload
const tplCache = new Map(), poolCache = new Map(), tagCache = new Map(), maxSizeCache = new Map();

export function initStructures(ds, payload) {
  DS = ds; S = payload;
  tplCache.clear(); poolCache.clear(); tagCache.clear(); maxSizeCache.clear();
}
export const structuresReady = () => !!S;

const ns = (s) => !s ? s : s.includes(':') ? s : 'minecraft:' + s;
const strip = (s) => s.replace(/^minecraft:/, '');

// ---------------- NBT ----------------
function readNbt(buf) {
  const dv = new DataView(buf.buffer, buf.byteOffset, buf.byteLength), dec = new TextDecoder();
  let p = 0;
  const str = () => { const n = dv.getUint16(p); p += 2; const s = dec.decode(buf.subarray(p, p + n)); p += n; return s; };
  const val = (t) => {
    switch (t) {
      case 1: return dv.getInt8(p++);
      case 2: { const v = dv.getInt16(p); p += 2; return v; }
      case 3: { const v = dv.getInt32(p); p += 4; return v; }
      case 4: { const v = dv.getInt32(p) * 4294967296 + dv.getUint32(p + 4); p += 8; return v; }
      case 5: { const v = dv.getFloat32(p); p += 4; return v; }
      case 6: { const v = dv.getFloat64(p); p += 8; return v; }
      case 7: { const n = dv.getInt32(p); p += 4; const v = buf.slice(p, p + n); p += n; return v; }
      case 8: return str();
      case 9: { const et = dv.getUint8(p++), n = dv.getInt32(p); p += 4; const a = new Array(Math.max(0, n)); for (let i = 0; i < n; i++) a[i] = val(et); return a; }
      case 10: { const o = {}; for (;;) { const ct = dv.getUint8(p++); if (ct === 0) break; const k = str(); o[k] = val(ct); } return o; }
      case 11: { const n = dv.getInt32(p); p += 4; const a = new Int32Array(n); for (let i = 0; i < n; i++, p += 4) a[i] = dv.getInt32(p); return a; }
      case 12: { const n = dv.getInt32(p); p += 4; const a = []; for (let i = 0; i < n; i++, p += 8) a.push(dv.getInt32(p) * 4294967296 + dv.getUint32(p + 4)); return a; }
      default: throw new Error('bad nbt tag ' + t);
    }
  };
  const t = dv.getUint8(p++); str();
  return val(t);
}
async function gunzip(bytes) {
  if (bytes[0] !== 0x1f || bytes[1] !== 0x8b) return bytes;
  const ds = new DecompressionStream('gzip');
  return new Uint8Array(await new Response(new Blob([bytes]).stream().pipeThrough(ds)).arrayBuffer());
}

/** Parsed template: { size, palette:[{name,props}], blocks:Int32Array(x,y,z,state,nbtIndex), nbts, jigsaws } */
export function template(id) {
  id = ns(id);
  let t = tplCache.get(id);
  if (t) return t;
  t = (async () => {
    const bytes = S.nbt['data/minecraft/structure/' + strip(id) + '.nbt'];
    if (!bytes) return null;
    const root = readNbt(await gunzip(bytes));
    const pal = root.palette || (root.palettes && root.palettes[0]) || [];
    const palette = pal.map(e => ({ name: ns(e.Name || e.id), props: e.Properties || e.properties || {} })); // 26.x: id/properties
    const blocks = root.blocks || [], arr = new Int32Array(blocks.length * 5), nbts = [];
    const jig = [];
    blocks.forEach((b, i) => {
      arr[i * 5] = b.pos[0]; arr[i * 5 + 1] = b.pos[1]; arr[i * 5 + 2] = b.pos[2]; arr[i * 5 + 3] = b.state;
      arr[i * 5 + 4] = b.nbt ? nbts.push(b.nbt) - 1 : -1;
      const st = palette[b.state];
      if (st && st.name === 'minecraft:jigsaw' && b.nbt) {
        const n = b.nbt, [front, top] = (st.props.orientation || 'north_up').split('_');
        jig.push({ pos: b.pos, front, top, name: ns(n.name || 'empty'), target: ns(n.target || 'empty'), pool: ns(n.pool || 'empty'),
          final: n.final_state || 'minecraft:air', joint: n.joint || (front === 'up' || front === 'down' ? 'rollable' : 'aligned'),
          sel: n.selection_priority | 0, place: n.placement_priority | 0 });
      }
    });
    // the game keeps blocks with NBT sorted by y, then x, then z
    jig.sort((a, b) => a.pos[1] - b.pos[1] || a.pos[0] - b.pos[0] || a.pos[2] - b.pos[2]);
    return { size: root.size, palette, blocks: arr, nbts, jigsaws: jig };
  })();
  tplCache.set(id, t);
  return t;
}

// ---------------- geometry helpers ----------------
const HOR = ['north', 'east', 'south', 'west'];
const OPP = { north: 'south', south: 'north', east: 'west', west: 'east', up: 'down', down: 'up' };
const STEP = { north: [0, 0, -1], south: [0, 0, 1], east: [1, 0, 0], west: [-1, 0, 0], up: [0, 1, 0], down: [0, -1, 0] };
// Rotation order as in the game: NONE, CLOCKWISE_90, CLOCKWISE_180, COUNTERCLOCKWISE_90
export function tf(p, r) {
  const [x, y, z] = p;
  return r === 0 ? [x, y, z] : r === 1 ? [-z, y, x] : r === 2 ? [-x, y, -z] : [z, y, -x];
}
const rotDir = (d, r) => { const i = HOR.indexOf(d); return i < 0 ? d : HOR[(i + r) & 3]; };
const add = (a, b) => [a[0] + b[0], a[1] + b[1], a[2] + b[2]];
const inside = (bb, p) => p[0] >= bb[0] && p[0] <= bb[3] && p[1] >= bb[1] && p[1] <= bb[4] && p[2] >= bb[2] && p[2] <= bb[5];
const bbFrom = (a, b) => [Math.min(a[0], b[0]), Math.min(a[1], b[1]), Math.min(a[2], b[2]), Math.max(a[0], b[0]), Math.max(a[1], b[1]), Math.max(a[2], b[2])];
const moveBB = (bb, dx, dy, dz) => [bb[0] + dx, bb[1] + dy, bb[2] + dz, bb[3] + dx, bb[4] + dy, bb[5] + dz];

// ---------------- pools & elements ----------------
function processorsOf(v) {
  if (!v) return [];
  if (typeof v === 'string') { const pl = S.processors[ns(v)]; return pl ? pl.processors || [] : []; }
  if (Array.isArray(v)) return v;
  return v.processors || [];
}
function element(json, projection) {
  const t = strip(json.element_type || 'empty_pool_element');
  const proj = json.projection || projection || 'rigid';
  if (t === 'single_pool_element' || t === 'legacy_single_pool_element')
    return { kind: 'single', legacy: t.startsWith('legacy'), loc: ns(json.location), proc: json.processors ?? null, proj };
  if (t === 'list_pool_element') return { kind: 'list', proj, elements: (json.elements || []).map(e => element(e, proj)) };
  if (t === 'feature_pool_element') return { kind: 'feature', proj };
  return { kind: 'empty' };
}
function pool(id) {
  id = ns(id);
  let p = poolCache.get(id);
  if (p) return p;
  const json = S.pools[id];
  if (!json) { p = { id, templates: [], fallback: 'minecraft:empty', missing: id !== 'minecraft:empty' }; }
  else {
    const templates = [];
    for (const e of json.elements || []) { const el = element(e.element); for (let i = 0; i < (e.weight ?? 1); i++) templates.push(el); }
    p = { id, templates, fallback: ns(json.fallback || 'minecraft:empty') };
  }
  poolCache.set(id, p);
  return p;
}
function shuffled(list, rnd) { const a = list.slice(); DS.shuffle(a, rnd); return a; }

async function elBox(el, pos, r) {
  if (el.kind === 'single') {
    const t = await template(el.loc); if (!t) return [pos[0], pos[1], pos[2], pos[0], pos[1], pos[2]];
    const c = add(tf([t.size[0] - 1, t.size[1] - 1, t.size[2] - 1], r), pos);
    return bbFrom(pos, c);
  }
  if (el.kind === 'list') {
    let bb = null;
    for (const e of el.elements) { const b = await elBox(e, pos, r); bb = bb ? [Math.min(bb[0], b[0]), Math.min(bb[1], b[1]), Math.min(bb[2], b[2]), Math.max(bb[3], b[3]), Math.max(bb[4], b[4]), Math.max(bb[5], b[5])] : b; }
    return bb || [pos[0], pos[1], pos[2], pos[0], pos[1], pos[2]];
  }
  return [pos[0], pos[1], pos[2], pos[0], pos[1], pos[2]];
}
const FEATURE_JIG = { front: 'down', top: 'south', name: 'minecraft:bottom', target: 'minecraft:empty', pool: 'minecraft:empty', final: 'minecraft:air', joint: 'rollable', sel: 0, place: 0 };
async function jigsaws(el, pos, r, rnd) {
  if (el.kind === 'single') {
    const t = await template(el.loc); if (!t) return [];
    const list = t.jigsaws.map(j => ({ ...j, pos: add(tf(j.pos, r), pos), front: rotDir(j.front, r), top: rotDir(j.top, r) }));
    DS.shuffle(list, rnd);
    list.sort((a, b) => b.sel - a.sel); // stable, like List.sort
    return list;
  }
  if (el.kind === 'list') return el.elements.length ? jigsaws(el.elements[0], pos, r, rnd) : [];
  if (el.kind === 'feature') return [{ ...FEATURE_JIG, pos }];
  return [];
}
const canAttach = (a, b) => a.front === OPP[b.front] && (a.joint === 'rollable' || a.top === b.top) && a.target === b.name;
async function poolMaxSize(id) {
  if (maxSizeCache.has(id)) return maxSizeCache.get(id);
  let m = 0;
  for (const el of pool(id).templates) if (el.kind !== 'empty') { const b = await elBox(el, [0, 0, 0], 0); m = Math.max(m, b[4] - b[1] + 1); }
  maxSizeCache.set(id, m);
  return m;
}

// free space: an outer box with boxes cut out of it (the game uses voxel shapes)
const shape = (outer) => ({ outer, holes: [] });
function fits(sh, bb) {
  const o = sh.outer;
  if (bb[0] < o[0] || bb[1] < o[1] || bb[2] < o[2] || bb[3] + 1 > o[3] || bb[4] + 1 > o[4] || bb[5] + 1 > o[5]) return false;
  for (const h of sh.holes) if (bb[0] <= h[3] && bb[3] >= h[0] && bb[1] <= h[4] && bb[4] >= h[1] && bb[2] <= h[5] && bb[5] >= h[2]) return false;
  return true;
}

// ---------------- jigsaw assembly ----------------
/**
 * Assemble one jigsaw structure start. ctx: { gen, rs, seed (BigInt), minY, height, biomeAt(qx,qy,qz) -> name }.
 * Returns { name, adapt, pieces } or null if the structure can't start here.
 */
export async function assemble(ctx, structId, cx, cz) {
  const st = S.structures[ns(structId)];
  if (!st || strip(st.type) !== 'jigsaw') return null;
  const rnd = DS.LegacyRandom.fromLargeFeatureSeed(ctx.seed, cx, cz);
  const wctx = ctx.gen.getWorldgenContext();
  const y0 = DS.HeightProvider.fromJson(st.start_height)(rnd, wctx);
  const startPos = [cx << 4, y0, cz << 4];
  const aliases = aliasLookup(st.pool_aliases || [], startPos, ctx.seed);
  const firstFree = (x, z) => ctx.gen.getBaseHeight(x, z, 'WORLD_SURFACE_WG', ctx.rs);

  const rot = rnd.nextInt(4);
  const sp = pool(aliases(ns(st.start_pool)));
  if (!sp.templates.length) return null;
  const startEl = sp.templates[rnd.nextInt(sp.templates.length)];
  if (startEl.kind === 'empty') return null;
  let anchor = startPos;
  if (st.start_jigsaw_name) {
    const want = ns(st.start_jigsaw_name);
    const j = (await jigsaws(startEl, startPos, rot, rnd)).find(q => q.name === want);
    if (!j) return null;
    anchor = j.pos;
  }
  const off = [anchor[0] - startPos[0], anchor[1] - startPos[1], anchor[2] - startPos[2]];
  const p2 = [startPos[0] - off[0], startPos[1] - off[1], startPos[2] - off[2]];
  let bb = await elBox(startEl, p2, rot);
  const ci = Math.trunc((bb[3] + bb[0]) / 2), cj = Math.trunc((bb[5] + bb[2]) / 2);
  const k = st.project_start_to_heightmap ? startPos[1] + firstFree(ci, cj) : p2[1];
  const dy = k - (bb[1] + 1);
  const start = { el: startEl, pos: [p2[0], p2[1] + dy, p2[2]], rot, bb: moveBB(bb, 0, dy, 0), gd: 1 };
  const m = k + off[1];
  // the structure only exists if the biome at its centre allows it
  const tag = typeof st.biomes === 'string' && st.biomes.startsWith('#') ? biomeTag(st.biomes.slice(1)) : new Set([].concat(st.biomes || []).map(ns));
  const centreBiome = ctx.biomeAt(ci >> 2, m >> 2, cj >> 2);
  const biomeOk = tag.has(ns(centreBiome));
  if (!biomeOk && !ctx.lenient) return null;

  const pieces = [start], stats = { jig: 0, cand: 0, attach: 0, nofit: 0, skip: 0 };
  const maxDepth = st.size ?? 0, maxDist = st.max_distance_from_center ?? 80;
  const pad = typeof st.dimension_padding === 'number' ? { top: st.dimension_padding, bottom: st.dimension_padding } : (st.dimension_padding || { top: 0, bottom: 0 });
  const expansion = !!st.use_expansion_hack;
  if (maxDepth > 0) {
    const outer = [ci - maxDist, Math.max(m - maxDist, ctx.minY + (pad.bottom || 0)), cj - maxDist, ci + maxDist + 1, Math.min(m + maxDist + 1, ctx.minY + ctx.height - (pad.top || 0)), cj + maxDist + 1];
    const free = shape(outer); free.holes.push(start.bb);
    const queue = new Map(); let qsize = 0;
    const push = (item, prio) => { let q = queue.get(prio); if (!q) queue.set(prio, q = []); q.push(item); qsize++; };
    const pop = () => { let best = -Infinity; for (const [p, q] of queue) if (q.length && p > best) best = p; const it = queue.get(best).shift(); qsize--; return it; };
    const placeChildren = async (piece, freeShape, depth) => {
      const el = piece.el, rigid = el.proj === 'rigid', pbb = piece.bb, i0 = pbb[1];
      let inner = null;
      for (const jb of await jigsaws(el, piece.pos, piece.rot, rnd)) {
        stats.jig++;
        const fstep = STEP[jb.front], jpos = jb.pos, tpos = add(jpos, fstep);
        const j = jpos[1] - i0;
        let kk = null;
        const target = pool(aliases(jb.pool));
        if (target.missing) { stats.skip++; continue; }
        if (!target.templates.length && target.id !== 'minecraft:empty') continue;
        const fb = pool(target.fallback);
        if (fb.missing || (!fb.templates.length && fb.id !== 'minecraft:empty')) continue;
        let sh;
        if (inside(pbb, tpos)) { if (!inner) inner = shape([pbb[0], pbb[1], pbb[2], pbb[3] + 1, pbb[4] + 1, pbb[5] + 1]); sh = inner; }
        else sh = freeShape;
        const cands = [];
        if (depth !== maxDepth) cands.push(...shuffled(target.templates, rnd));
        cands.push(...shuffled(fb.templates, rnd));
        let placed = false;
        for (const el2 of cands) {
          if (el2.kind === 'empty') break;
          for (const r2 of shuffled([0, 1, 2, 3], rnd)) {
            const js2 = await jigsaws(el2, [0, 0, 0], r2, rnd);
            const bb2 = await elBox(el2, [0, 0, 0], r2);
            let mExp = 0;
            if (expansion && bb2[4] - bb2[1] + 1 <= 16) {
              for (const q of js2) {
                if (!inside(bb2, add(q.pos, STEP[q.front]))) continue;
                const pid = aliases(q.pool), pl = pool(pid);
                const a = pl.missing ? 0 : await poolMaxSize(pid), b = pl.missing ? 0 : await poolMaxSize(pl.fallback);
                mExp = Math.max(mExp, a, b);
              }
            }
            for (const q of js2) {
              stats.cand++;
              if (!canAttach(jb, q)) continue;
              stats.attach++;
              const qp = q.pos, p5 = [tpos[0] - qp[0], tpos[1] - qp[1], tpos[2] - qp[2]];
              const bb3 = await elBox(el2, p5, r2);
              const n = bb3[1], rigid2 = el2.proj === 'rigid', o = qp[1];
              const pp = j - o + fstep[1];
              let qy;
              if (rigid && rigid2) qy = i0 + pp;
              else { if (kk == null) kk = firstFree(jpos[0], jpos[2]); qy = kk - o; }
              const rr = qy - n;
              let bb4 = moveBB(bb3, 0, rr, 0);
              const p6 = [p5[0], p5[1] + rr, p5[2]];
              if (mExp > 0) { const s = Math.max(mExp + 1, bb4[4] - bb4[1]); bb4 = [bb4[0], bb4[1], bb4[2], bb4[3], Math.max(bb4[4], bb4[1] + s), bb4[5]]; }
              if (!fits(sh, bb4)) { stats.nofit++; continue; }
              sh.holes.push(bb4);
              const gd = rigid2 ? piece.gd - pp : 1;
              const child = { el: el2, pos: p6, rot: r2, bb: bb4, gd };
              pieces.push(child);
              if (depth + 1 <= maxDepth) push({ piece: child, free: sh, depth: depth + 1 }, q.place);
              placed = true; break;
            }
            if (placed) break;
          }
          if (placed) break;
        }
      }
    };
    await placeChildren(start, free, 0);
    let guard = 0;
    while (qsize > 0 && guard++ < 4000) { const s = pop(); await placeChildren(s.piece, s.free, s.depth); }
  }
  // flatten for placement: one entry per template
  const out = [];
  const ref = [Math.trunc((start.bb[0] + start.bb[3]) / 2), start.bb[1], Math.trunc((start.bb[2] + start.bb[5]) / 2)];
  const emit = (el, pc) => {
    if (el.kind === 'single') out.push({ t: el.loc, x: pc.pos[0], y: pc.pos[1], z: pc.pos[2], r: pc.rot, rigid: el.proj === 'rigid', legacy: el.legacy, proc: el.proc, bb: pc.bb, gd: pc.gd, ref });
    else if (el.kind === 'list') for (const e of el.elements) emit(e, pc);
  };
  for (const pc of pieces) emit(pc.el, pc);
  return { name: ns(structId), adapt: st.terrain_adaptation || 'none', ref, pieces: out, biomeOk, centre: [ci, m, cj], stats };
}

function aliasLookup(bindings, pos, seed) {
  if (!bindings.length) return (id) => id;
  const rnd = new DS.LegacyRandom(seed).forkPositional().at(pos[0], pos[1], pos[2]);
  const map = new Map();
  const pickW = (list) => { const tot = list.reduce((s, e) => s + (e.weight ?? 1), 0); if (!tot) return null; let v = rnd.nextInt(tot); for (const e of list) { v -= e.weight ?? 1; if (v < 0) return e.data; } return null; };
  const resolve = (b) => {
    const t = strip(b.type || '');
    if (t === 'direct') map.set(ns(b.alias), ns(b.target));
    else if (t === 'random') { const d = pickW(b.targets || []); if (d) map.set(ns(b.alias), ns(d)); }
    else if (t === 'random_group') { const g = pickW(b.groups || []); if (g) for (const x of g) resolve(x); }
  };
  for (const b of bindings) resolve(b);
  return (id) => map.get(ns(id)) || ns(id);
}

// ---------------- tags ----------------
function tagSet(kind, id) {
  const key = kind + '|' + ns(id);
  let s = tagCache.get(key);
  if (s) return s;
  s = new Set(); tagCache.set(key, s);
  const json = S.tags[kind][ns(id)];
  for (const v of (json && json.values) || []) {
    const id2 = typeof v === 'string' ? v : v.id;
    if (id2.startsWith('#')) for (const x of tagSet(kind, id2.slice(1))) s.add(x); else s.add(ns(id2));
  }
  return s;
}
export const biomeTag = (id) => tagSet('biome', id);
const blockTag = (id) => tagSet('block', id);

// ---------------- placement into a chunk ----------------
// fast java.util.Random (48-bit LCG in two 24-bit halves)
class JRand {
  constructor(seed) { const s = (BigInt.asUintN(64, seed) ^ 0x5DEECE66Dn) & 0xFFFFFFFFFFFFn; this.hi = Number(s >> 24n); this.lo = Number(s & 0xFFFFFFn); }
  next24() {
    const lo = this.lo, hi = this.hi;
    const p0 = lo * 0xECE66D + 0xB, c = Math.floor(p0 / 16777216);
    this.lo = p0 - c * 16777216;
    this.hi = (hi * 0xECE66D + lo * 0x5DE + c) % 16777216;
    return this.hi;
  }
  nextFloat() { return this.next24() / 16777216; }
}
function mthSeed(x, y, z) {
  let l = BigInt(Math.imul(x, 3129871)) ^ (BigInt(z) * 116129781n) ^ BigInt(y);
  l = BigInt.asIntN(64, l * l * 42317861n + l * 11n);
  return l >> 16n;
}
export function parseState(s) {
  const m = /^([^\[]+)(?:\[(.*)\])?$/.exec(s.trim());
  const props = {};
  if (m && m[2]) for (const kv of m[2].split(',')) { const [a, b] = kv.split('='); if (a) props[a.trim()] = (b || '').trim(); }
  return { name: ns(m ? m[1] : s), props };
}
const sameProps = (a, b) => { for (const k in a) if (String(a[k]) !== String(b[k] ?? '')) return false; return true; };

const stateFromJson = (o) => typeof o === 'string' ? parseState(o) : { name: ns(o.Name || o.id), props: o.Properties || o.properties || {} };
function testBlock(pred, state, rnd) {
  const t = strip(pred.predicate_type || '');
  switch (t) {
    case 'always_true': return true;
    case 'block_match': return state.name === ns(pred.block);
    case 'random_block_match': return state.name === ns(pred.block) && rnd.nextFloat() < pred.probability;
    case 'blockstate_match': { const w = stateFromJson(pred.block_state || ''); return state.name === w.name && sameProps(w.props, state.props); }
    case 'random_blockstate_match': { const w = stateFromJson(pred.block_state || ''); return state.name === w.name && sameProps(w.props, state.props) && rnd.nextFloat() < pred.probability; }
    case 'tag_match': return blockTag(pred.tag).has(state.name);
    default: return false;
  }
}

/** Run a template block through the piece's processors. Returns {pos, state} or null. */
function processBlock(procs, local, pos, state, nbt, world, ref, legacy) {
  let cur = { pos, state, nbt };
  // jigsaw replacement comes first
  if (cur.state.name === 'minecraft:jigsaw') {
    const fs = parseState((nbt && nbt.final_state) || 'minecraft:air');
    if (fs.name === 'minecraft:structure_void') return null;
    cur = { pos, state: fs, nbt: null };
  }
  if (!legacy && cur.state.name === 'minecraft:structure_block') return null;
  for (const pr of procs) {
    const t = strip(pr.processor_type || '');
    if (t === 'rule') {
      const rnd = new JRand(mthSeed(cur.pos[0], cur.pos[1], cur.pos[2]));
      const at = world.get(cur.pos[0], cur.pos[1], cur.pos[2]);
      for (const rule of pr.rules || []) {
        if (!testBlock(rule.input_predicate || {}, cur.state, rnd)) continue;
        if (!testBlock(rule.location_predicate || { predicate_type: 'always_true' }, at, rnd)) continue;
        const pp = rule.position_predicate;
        if (pp && strip(pp.predicate_type || '') === 'axis_aligned_linear_pos') {
          const ax = pp.axis || 'y', d = Math.abs(ax === 'x' ? cur.pos[0] - ref[0] : ax === 'y' ? cur.pos[1] - ref[1] : cur.pos[2] - ref[2]);
          const a = pp.min_dist ?? 0, b = pp.max_dist ?? 0, t2 = b === a ? 0 : Math.min(1, Math.max(0, (d - a) / (b - a)));
          const ch = (pp.min_chance ?? 0) + ((pp.max_chance ?? 0) - (pp.min_chance ?? 0)) * t2;
          if (!(rnd.nextFloat() <= ch)) continue;
        }
        cur = { pos: cur.pos, state: stateFromJson(rule.output_state), nbt: null };
        break;
      }
    } else if (t === 'block_rot') {
      if (pr.rottable_blocks && !blockTag(String(pr.rottable_blocks).replace(/^#/, '')).has(state.name)) continue;
      const rnd = new JRand(mthSeed(cur.pos[0], cur.pos[1], cur.pos[2]));
      if (!(rnd.nextFloat() <= (pr.integrity ?? 1))) return null;
    } else if (t === 'block_ignore') {
      const ig = (pr.blocks || []).map(b => ns(typeof b === 'string' ? b : (b.Name || b.id)));
      if (ig.includes(cur.state.name)) return null;
    } else if (t === 'protected_blocks') {
      const at = world.get(cur.pos[0], cur.pos[1], cur.pos[2]);
      if (blockTag(String(pr.value || '').replace(/^#/, '')).has(at.name)) return null;
    } else if (t === 'gravity') {
      const h = world.height(cur.pos[0], cur.pos[2]) + (pr.offset ?? 0);
      cur = { pos: [cur.pos[0], h + local[1], cur.pos[2]], state: cur.state, nbt: cur.nbt };
    }
    // capped / block_age / blackstone_replace / lava_submerged_block: cosmetic, skipped
  }
  if (legacy && (cur.state.name === 'minecraft:structure_block' || cur.state.name === 'minecraft:air')) return null;
  return cur;
}

// block-state rotation (BlockState.rotate) for the properties that matter visually
const ROT_CYCLE = ['north', 'east', 'south', 'west'];
export function rotateState(st, r) {
  if (!r) return st;
  const p = { ...st.props };
  for (const k of ['facing', 'horizontal_facing']) if (p[k] && ROT_CYCLE.includes(p[k])) p[k] = ROT_CYCLE[(ROT_CYCLE.indexOf(p[k]) + r) & 3];
  if (p.axis && (r & 1)) p.axis = p.axis === 'x' ? 'z' : p.axis === 'z' ? 'x' : p.axis;
  if (p.rotation != null && /^\d+$/.test(p.rotation)) p.rotation = String((+p.rotation + r * 4) & 15);
  if (['north', 'east', 'south', 'west'].some(d => d in p)) {
    const o = {}; for (let i = 0; i < 4; i++) if (ROT_CYCLE[i] in p) o[ROT_CYCLE[(i + r) & 3]] = p[ROT_CYCLE[i]];
    for (const d of ROT_CYCLE) delete p[d];
    Object.assign(p, o);
  }
  if (p.shape && /^(north_south|east_west|ascending_\w+|north_east|south_east|south_west|north_west)$/.test(p.shape)) {
    const rs = (s) => s.replace(/north|east|south|west/g, d => ROT_CYCLE[(ROT_CYCLE.indexOf(d) + r) & 3]);
    let s = rs(p.shape);
    if (s === 'east_south') s = 'south_east'; else if (s === 'west_south') s = 'south_west'; else if (s === 'east_north') s = 'north_east'; else if (s === 'west_north') s = 'north_west';
    else if (s === 'south_north') s = 'north_south'; else if (s === 'west_east') s = 'east_west';
    p.shape = s;
  }
  return { name: st.name, props: p };
}

/**
 * Place pieces into a world accessor for one chunk. world: { get(x,y,z)->{name,props}, set(x,y,z,state),
 * height(x,z) -> first free y, inBox(x,z) }. Pieces come from assemble().
 */
export async function placePieces(pieces, world) {
  for (const pc of pieces) {
    const t = await template(pc.t); if (!t) continue;
    const procs = processorsOf(pc.proc).slice();
    if (!pc.rigid) procs.push({ processor_type: 'minecraft:gravity', heightmap: 'WORLD_SURFACE_WG', offset: -1 });
    const B = t.blocks, n = B.length / 5;
    for (let i = 0; i < n; i++) {
      const lx = B[i * 5], ly = B[i * 5 + 1], lz = B[i * 5 + 2];
      const q = tf([lx, ly, lz], pc.r), pos = [q[0] + pc.x, q[1] + pc.y, q[2] + pc.z];
      if (!world.inBox(pos[0], pos[2])) continue;
      const st = t.palette[B[i * 5 + 3]]; if (!st) continue;
      const ni = B[i * 5 + 4];
      const res = processBlock(procs, [lx, ly, lz], pos, st, ni >= 0 ? t.nbts[ni] : null, world, pc.ref, pc.legacy);
      if (!res) continue;
      world.set(res.pos[0], res.pos[1], res.pos[2], rotateState(res.state, pc.r));
    }
  }
}
