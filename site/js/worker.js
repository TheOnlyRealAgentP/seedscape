// Seedscape generation worker: owns one cubiomes instance (WASM) and answers jobs.
let ex = null, memory = null;
let cur = { mc: -1, seed: null, dim: null, large: -1, br: -1 };
let colorLUT = null;            // Uint8Array(256*3)
let searchState = null;

function wasiImports() {
  const view = () => new DataView(memory.buffer);
  const stub = () => 0;
  const impl = {
    fd_write(fd, iovs, iovsLen, nwritten) {
      const v = view(); let n = 0;
      for (let i = 0; i < iovsLen; i++) n += v.getUint32(iovs + i * 8 + 4, true);
      v.setUint32(nwritten, n, true); return 0;
    },
    random_get(ptr, len) { crypto.getRandomValues(new Uint8Array(memory.buffer, ptr, len)); return 0; },
    clock_time_get(id, prec, out) { view().setBigUint64(out, BigInt(Math.round(performance.now() * 1e6)), true); return 0; },
    proc_exit(code) { throw new Error('wasm exit ' + code); },
    environ_sizes_get(a, b) { const v = view(); v.setUint32(a, 0, true); v.setUint32(b, 0, true); return 0; },
    args_sizes_get(a, b) { const v = view(); v.setUint32(a, 0, true); v.setUint32(b, 0, true); return 0; },
    fd_prestat_get() { return 8; }, // EBADF: no preopened dirs
  };
  return new Proxy(impl, { get: (t, k) => t[k] || stub });
}

async function boot(module) {
  const inst = await WebAssembly.instantiate(module, { wasi_snapshot_preview1: wasiImports() });
  ex = inst.exports; memory = ex.memory;
  if (ex._initialize) ex._initialize();
  colorLUT = new Uint8Array(256 * 3);
  for (let i = 0; i < 256; i++) {
    const c = ex.ss_biome_color(i);
    colorLUT[i * 3] = (c >> 16) & 255; colorLUT[i * 3 + 1] = (c >> 8) & 255; colorLUT[i * 3 + 2] = c & 255;
  }
}

const I32 = () => new Int32Array(memory.buffer, ex.ss_out_ptr(), ex.ss_out_cap());
const F32 = () => new Float32Array(memory.buffer, ex.ss_outf_ptr(), ex.ss_out_cap());
function cstr(ptr) {
  if (!ptr) return null;
  const b = new Uint8Array(memory.buffer, ptr, 256); let n = 0; while (b[n]) n++;
  return new TextDecoder().decode(b.subarray(0, n));
}
function splitSeed(seedStr) {
  const s = BigInt.asUintN(64, BigInt(seedStr));
  return [Number(s & 0xffffffffn) >>> 0, Number(s >> 32n) >>> 0];
}
function ensure(j) {
  const br = j.bedrock ? 1 : 0;
  if (cur.mc === j.mc && cur.seed === j.seed && cur.dim === j.dim && cur.large === (j.large | 0) && cur.br === br) return;
  const [lo, hi] = splitSeed(j.seed);
  ex.ss_init(j.mc, lo, hi, j.dim, j.large | 0, br);
  cur = { mc: j.mc, seed: j.seed, dim: j.dim, large: j.large | 0, br };
}

// ---------- jobs ----------
const SCALES = [1, 4, 16, 64, 256];

function jobMeta() {
  const newest = ex.ss_newest();
  const versions = [];
  for (let mc = 1; mc <= newest; mc++) versions.push({ mc, name: cstr(ex.ss_mc_name(mc)) });
  const biomes = [];
  for (let id = 0; id < 256; id++) {
    const name = cstr(ex.ss_biome_name(newest, id));
    if (!name) continue;
    const dims = {};
    for (let mc = 1; mc <= newest; mc++) dims[mc] = ex.ss_biome_dim(mc, id);
    biomes.push({ id, name, color: ex.ss_biome_color(id), dims });
  }
  // legacy names for old versions
  const legacy = {};
  for (let id = 0; id < 256; id++) { const n = cstr(ex.ss_biome_name(1, id)); if (n) legacy[id] = n; }
  // structure availability per version and edition: avail[ed][mc] = [stype...]
  const avail = [{}, {}];
  for (let ed = 0; ed < 2; ed++) for (let mc = 1; mc <= newest; mc++) {
    avail[ed][mc] = [];
    for (let t = 0; t < 25; t++) if (ex.ss_struct_avail(t, mc, ed)) avail[ed][mc].push(t);
  }
  return { versions, biomes, legacy, newest, avail };
}

function pickScale(bpp, dim) {
  let s = SCALES.find(v => v >= bpp) || 256;
  if (dim === 1 && s > 64) s = 64; // End supports up to 1:64
  return s;
}

function jobTile(j) {
  ensure(j);
  const SIZE = 256, bpp = j.bpp;                // blocks per pixel (may be < 1)
  const s = pickScale(bpp, j.dim);
  const tileBlocks = SIZE * bpp;
  const n = Math.max(1, Math.round(tileBlocks / s)); // cells per side
  const cx = Math.floor(j.x0 / s), cz = Math.floor(j.z0 / s);
  let y = j.y != null ? j.y : 63;
  const ys = Math.floor(y / s);
  const rc = ex.ss_biomes(cx, cz, n, n, s, ys);
  const out = new Uint8ClampedArray(SIZE * SIZE * 4);
  if (rc !== 0) { out.fill(40); return { buf: out.buffer, err: rc }; }
  const ids = I32().slice(0, n * n);

  // optional hillshade from approximate surface heights
  let shade = null;
  if (j.shade && j.dim !== -1) shade = computeShade(j, SIZE, bpp);

  const pxPerCell = SIZE / n;
  const present = new Set();
  for (let py = 0; py < SIZE; py++) {
    const cyi = Math.min(n - 1, Math.floor(py / pxPerCell));
    for (let px = 0; px < SIZE; px++) {
      const cxi = Math.min(n - 1, Math.floor(px / pxPerCell));
      const id = ids[cyi * n + cxi];
      const o = (py * SIZE + px) * 4;
      if (id < 0 || id > 255) { out[o] = out[o + 1] = out[o + 2] = 20; out[o + 3] = 255; continue; }
      let r = colorLUT[id * 3], g = colorLUT[id * 3 + 1], b = colorLUT[id * 3 + 2];
      if (shade) { const f = shade[py * SIZE + px]; r *= f; g *= f; b *= f; }
      out[o] = r; out[o + 1] = g; out[o + 2] = b; out[o + 3] = 255;
    }
  }
  // thin darker lines where the biome changes
  if (j.borders && pxPerCell >= 1) {
    for (let py = 0; py < SIZE; py++) {
      const cyi = Math.min(n - 1, Math.floor(py / pxPerCell)), cyn = Math.min(n - 1, Math.floor((py + 1) / pxPerCell));
      for (let px = 0; px < SIZE; px++) {
        const cxi = Math.min(n - 1, Math.floor(px / pxPerCell)), cxn = Math.min(n - 1, Math.floor((px + 1) / pxPerCell));
        const id = ids[cyi * n + cxi];
        if ((cxn !== cxi && ids[cyi * n + cxn] !== id) || (cyn !== cyi && ids[cyn * n + cxi] !== id)) {
          const o = (py * SIZE + px) * 4; out[o] *= 0.55; out[o + 1] *= 0.55; out[o + 2] *= 0.55;
        }
      }
    }
  }
  // compact biome-id grid (<=256x256) for hover lookups and highlight masks
  const m = Math.min(n, 256), st = n / m, idg = new Uint8Array(m * m);
  for (let zz = 0; zz < m; zz++) for (let xx = 0; xx < m; xx++) {
    const id = ids[Math.floor(zz * st) * n + Math.floor(xx * st)];
    idg[zz * m + xx] = id < 0 ? 255 : id; present.add(id);
  }
  return { buf: out.buffer, ids: idg.buffer, n: m, biomes: [...present].filter(v => v >= 0) };
}

// Lambert hillshade sampled on a coarse grid then bilinearly upsampled.
function computeShade(j, SIZE, bpp) {
  const G = bpp >= 16 ? 40 : 64;              // grid intervals across tile
  const spanBlocks = SIZE * bpp;
  const stepBlocks = spanBlocks / G;
  const step4 = Math.max(1, Math.round(stepBlocks / 4));
  const W = G + 3;                            // one extra sample around for gradients
  const x4 = Math.floor(j.x0 / 4) - step4, z4 = Math.floor(j.z0 / 4) - step4;
  if (ex.ss_heights_sparse(x4, z4, step4, W, W) !== 0) return null;
  const H = F32().slice(0, W * W);
  const realStep = step4 * 4;
  const L = [-0.55, -0.6, 0.58]; const ln = Math.hypot(...L); L[0] /= ln; L[1] /= ln; L[2] /= ln;
  const exag = j.dim === 1 ? 1.0 : 1.6;
  const S = new Float32Array(W * W).fill(1);
  for (let zz = 1; zz < W - 1; zz++) for (let xx = 1; xx < W - 1; xx++) {
    const c = H[zz * W + xx];
    if (j.dim === 0 && c < 62) { S[zz * W + xx] = 0.92 + Math.max(-0.25, (c - 62) / 160); continue; }
    if (j.dim === 1 && c <= 0) { S[zz * W + xx] = 0.35; continue; }
    const dx = (H[zz * W + xx + 1] - H[zz * W + xx - 1]) * exag / (2 * realStep);
    const dz = (H[(zz + 1) * W + xx] - H[(zz - 1) * W + xx]) * exag / (2 * realStep);
    const nl = Math.hypot(dx, dz, 1);
    let d = (-dx * L[0] - dz * L[1] + L[2]) / nl;
    S[zz * W + xx] = Math.max(0.45, Math.min(1.25, 0.35 + d * 0.95));
  }
  const out = new Float32Array(SIZE * SIZE);
  const scale = stepBlocks / realStep; // grid index per tile-grid unit (≈1)
  for (let py = 0; py < SIZE; py++) {
    const gy = 1 + (py / SIZE) * G * scale;
    const y0 = Math.min(W - 2, Math.floor(gy)), fy = gy - y0;
    for (let px = 0; px < SIZE; px++) {
      const gx = 1 + (px / SIZE) * G * scale;
      const x0 = Math.min(W - 2, Math.floor(gx)), fx = gx - x0;
      const a = S[y0 * W + x0], b = S[y0 * W + x0 + 1], c = S[(y0 + 1) * W + x0], d = S[(y0 + 1) * W + x0 + 1];
      out[py * SIZE + px] = (a * (1 - fx) + b * fx) * (1 - fy) + (c * (1 - fx) + d * fx) * fy;
    }
  }
  return out;
}

/** Nearest patches of a biome around (x, z) within radius r: each patch's closest point. */
function jobFindBiome(j) {
  ensure(j);
  const R = Math.max(16, j.r);
  let s = 4; while (2 * R / s > 900 && s < 256) s *= 4;
  if (j.dim === 1 && s > 64) s = 64;
  const n = Math.ceil(2 * R / s) + 1;
  const cx = Math.floor((j.x - R) / s), cz = Math.floor((j.z - R) / s);
  const ys = Math.floor((j.y != null ? j.y : 63) / s);
  if (ex.ss_biomes(cx, cz, n, n, s, ys) !== 0) return { list: [] };
  const ids = I32().slice(0, n * n), seen = new Uint8Array(n * n), out = [], q = [];
  for (let k = 0; k < n * n; k++) {
    if (seen[k] || ids[k] !== j.id) continue;
    let best = null; q.length = 0; q.push(k); seen[k] = 1;
    while (q.length) {
      const c = q.pop(), i = c % n, z = (c / n) | 0;
      const wx = (cx + i) * s + (s >> 1), wz = (cz + z) * s + (s >> 1), d = Math.hypot(wx - j.x, wz - j.z);
      if (!best || d < best[2]) best = [wx, wz, d];
      for (const [di, dz] of [[1, 0], [-1, 0], [0, 1], [0, -1]]) {
        const a = i + di, b = z + dz; if (a < 0 || b < 0 || a >= n || b >= n) continue;
        const k2 = b * n + a; if (!seen[k2] && ids[k2] === j.id) { seen[k2] = 1; q.push(k2); }
      }
    }
    if (best && best[2] <= R) out.push([best[0], best[1], Math.round(best[2])]);
  }
  out.sort((a, b) => a[2] - b[2]);
  return { list: out.slice(0, 30), scale: s };
}

function jobStructs(j) {
  ensure(j);
  const rs = ex.ss_struct_info(j.stype);
  if (!rs) return { list: [] };
  const rb = rs * 16;
  const x1 = j.x0 + j.size, z1 = j.z0 + j.size;
  const rx0 = Math.floor(j.x0 / rb), rz0 = Math.floor(j.z0 / rb);
  const rx1 = Math.floor((x1 - 1) / rb), rz1 = Math.floor((z1 - 1) / rb);
  const n = ex.ss_structs(j.stype, rx0, rz0, rx1, rz1, 1);
  const a = I32(), list = [];
  for (let i = 0; i < n; i++) {
    const x = a[i * 3], z = a[i * 3 + 1];
    if (x >= j.x0 && x < x1 && z >= j.z0 && z < z1) list.push([x, z, a[i * 3 + 2]]);
  }
  return { list };
}

function jobSlime(j) {
  ensure(j);
  const cw = j.size / 16, cx = Math.floor(j.x0 / 16), cz = Math.floor(j.z0 / 16);
  ex.ss_slime(cx, cz, cw, cw);
  return { grid: Uint8Array.from(I32().subarray(0, cw * cw)), cw };
}

function jobWorldPoints(j) {
  ensure(j);
  const res = {};
  if (j.bedrock) return res; // spawn / strongholds / gateway ring are not modelled for Bedrock
  if (j.dim === 0) {
    const n = ex.ss_strongholds(128); const a = I32();
    res.strongholds = []; for (let i = 0; i < n; i++) res.strongholds.push([a[i * 2], a[i * 2 + 1]]);
    ex.ss_spawn(j.accurateSpawn ? 1 : 0); const b = I32(); res.spawn = [b[0], b[1]];
  }
  if (j.dim === 1) {
    const n = ex.ss_end_gateways(); const a = I32();
    res.gateways = []; for (let i = 0; i < n; i++) res.gateways.push([a[i * 2], a[i * 2 + 1]]);
  }
  return res;
}

function jobHeights(j) {
  ensure(j);
  const n = j.n, step4 = j.step4;
  const x4 = Math.floor(j.x0 / 4), z4 = Math.floor(j.z0 / 4);
  let heights, ids;
  if (j.dim === -1) {
    // Nether: no surface height in cubiomes; return biomes only
    const s = 4; ex.ss_biomes(x4, z4, n * step4, n * step4, s, 8);
    const a = I32(); ids = new Int32Array(n * n);
    for (let zz = 0; zz < n; zz++) for (let xx = 0; xx < n; xx++) ids[zz * n + xx] = a[(zz * step4) * n * step4 + xx * step4];
    heights = null;
  } else {
    const rc = ex.ss_heights_sparse(x4, z4, step4, n, n);
    if (rc !== 0) return { err: rc };
    heights = F32().slice(0, n * n); ids = I32().slice(0, n * n);
    if ((j.dim === 0 && cur.mc >= 22) || j.dim === 1) {
      // surface biome for colouring: sample biome map at sea level for 1.18+
      ex.ss_biomes(x4, z4, n * step4, n * step4, 4, 16);
      const a = I32(); const W = n * step4;
      for (let zz = 0; zz < n; zz++) for (let xx = 0; xx < n; xx++) ids[zz * n + xx] = a[(zz * step4) * W + xx * step4];
    }
  }
  return { heights: heights && heights.buffer, ids: ids.buffer };
}

// Contiguous 1:4 heights + surface biomes for a w*h rectangle (voxel view)
function jobHeightsRect(j) {
  ensure(j);
  const { x4, z4, w, h } = j;
  let heights = null;
  if (j.dim !== -1) {
    if (ex.ss_heights(x4, z4, w, h) !== 0) return { err: 1 };
    heights = F32().slice(0, w * h);
  }
  let ids = I32().slice(0, w * h);
  if (j.dim !== 0 || cur.mc >= 22) { ex.ss_biomes(x4, z4, w, h, 4, j.dim === -1 ? 8 : 16); ids = I32().slice(0, w * h); }
  return { heights: heights && heights.buffer, ids: ids.buffer };
}

// ---------- seed search ----------
// Constraint kinds: biomeNear, structNear, spawnBiome, strongholdNear; plus sketch scoring.
function randSeed(bedrock) {
  const u = new Uint32Array(2); crypto.getRandomValues(u);
  if (bedrock) { const lo = u[0]; return [lo, (lo & 0x80000000) ? 0xffffffff : 0]; }
  return [u[0], u[1]];
}
function seedToStr(lo, hi) { return BigInt.asIntN(64, (BigInt(hi) << 32n) | BigInt(lo)).toString(); }

function regionsInCircle(rs, x, z, r) {
  const rb = rs * 16, out = [];
  for (let rz = Math.floor((z - r) / rb); rz <= Math.floor((z + r) / rb); rz++)
    for (let rx = Math.floor((x - r) / rb); rx <= Math.floor((x + r) / rb); rx++) out.push([rx, rz]);
  return out;
}

function prepSearch(p) {
  // precompute region lists and point samples for each constraint
  const eds = p.edition === 'both' ? [0, 1] : [p.edition === 'bedrock' ? 1 : 0];
  ex.ss_init(p.mc, 0, 0, 0, p.large | 0, eds[0]);
  cur = { mc: p.mc, seed: null, dim: 0, large: p.large | 0, br: -1 };
  const perEd = (c) => eds.map(e => { ex.ss_set_edition(e); const rs = ex.ss_struct_info(c.stype); return { ed: e, rs, regions: rs ? regionsInCircle(rs, c.x, c.z, c.r) : [] }; });
  const cons = (p.constraints || []).map(c => {
    const o = { ...c };
    if (c.kind === 'structNear') o.eds = perEd(c);
    if (c.kind === 'biomeNear') {
      const pts = []; const r = c.r, st = Math.max(16, Math.min(128, Math.round(r / 10) || 16));
      for (let dz = -r; dz <= r; dz += st) for (let dx = -r; dx <= r; dx += st)
        if (dx * dx + dz * dz <= r * r) pts.push([c.x + dx, c.z + dz]);
      if (!pts.length) pts.push([c.x, c.z]);
      pts.sort((a, b) => Math.hypot(a[0] - c.x, a[1] - c.z) - Math.hypot(b[0] - c.x, b[1] - c.z));
      o.pts = pts; o.set = new Set(c.biomes);
    }
    if (c.kind === 'spawnBiome') o.set = new Set(c.biomes);
    return o;
  });
  // cheap seed-only checks first, then generator checks
  const rank = { structNear: 0, strongholdNear: 1, biomeNear: 2, spawnBiome: 3 };
  cons.sort((a, b) => rank[a.kind] - rank[b.kind]);
  let sketch = null;
  if (p.sketch) {
    const sk = p.sketch, cells = [];
    for (let i = 0; i < sk.cells.length; i++) if (sk.cells[i] != null) {
      const gx = i % sk.n, gz = (i / sk.n) | 0;
      const x = sk.x0 + (gx + 0.5) * sk.cell, z = sk.z0 + (gz + 0.5) * sk.cell;
      cells.push({ x, z, set: new Set(sk.groupIds[sk.cells[i]]) });
    }
    const pins = (sk.pins || []).map(pn => ({ ...pn, eds: perEd(pn) }));
    sketch = { cells, pins, minScore: sk.minScore || 0 };
  }
  return { cons, sketch };
}

function structNearOK(c, lo, hi, needViable) {
  for (const e of c.eds) {
    if (!e.rs) return false;
    ex.ss_set_edition(e.ed);
    if (!structNearOne(c, e.regions, lo, hi, needViable)) return false;
  }
  return true;
}
function structNearOne(c, regions, lo, hi, needViable) {
  let found = 0;
  for (const [rx, rz] of regions) {
    if (!ex.ss_struct_pos(c.stype, lo, hi, rx, rz)) continue;
    const a = I32(); const x = a[0], z = a[1];
    const dx = x - c.x, dz = z - c.z;
    if (dx * dx + dz * dz > c.r * c.r) continue;
    if (needViable && !ex.ss_viable(c.stype, x, z)) continue;
    found++;
    if (found >= (c.count || 1)) return true;
  }
  return false;
}

function testSeed(st, lo, hi) {
  const { cons } = st;
  // phase 1: seed-only position checks (no generator needed)
  for (const c of cons) {
    if (c.kind === 'structNear' && !structNearOK(c, lo, hi, false)) return false;
    if (c.kind === 'strongholdNear') {
      ex.ss_stronghold_approx(lo, hi); const a = I32();
      if (Math.hypot(a[0] - c.x, a[1] - c.z) > c.r + 112) return false;
    }
  }
  // phase 2: seed the generator
  ex.ss_reseed(lo, hi, 0);
  for (const c of cons) {
    if (c.kind === 'structNear' && !structNearOK(c, lo, hi, true)) return false;
    if (c.kind === 'biomeNear') {
      let ok = false;
      for (const [x, z] of c.pts) if (c.set.has(ex.ss_biome_at(4, x >> 2, 16, z >> 2))) { ok = true; break; }
      if (!ok) return false;
    }
    if (c.kind === 'spawnBiome') {
      ex.ss_spawn(0); const a = I32();
      if (!c.set.has(ex.ss_biome_at(4, a[0] >> 2, 16, a[1] >> 2))) return false;
    }
    if (c.kind === 'strongholdNear') {
      cur.seed = null; // ss_strongholds re-seeds a temp generator; keep cur consistent
      const n = ex.ss_strongholds(3); const a = I32(); let ok = false;
      for (let i = 0; i < n; i++) if (Math.hypot(a[i * 2] - c.x, a[i * 2 + 1] - c.z) <= c.r) ok = true;
      if (!ok) return false;
    }
  }
  return true;
}

function scoreSketch(sk, lo, hi, best) {
  for (const pn of sk.pins) if (!structNearOK(pn, lo, hi, false)) return -1;
  ex.ss_reseed(lo, hi, 0);
  for (const pn of sk.pins) if (!structNearOK(pn, lo, hi, true)) return -1;
  const total = sk.cells.length; if (!total) return 1;
  let hit = 0, i = 0;
  const need = Math.max(sk.minScore, best) * total;
  for (const c of sk.cells) {
    if (c.set.has(ex.ss_biome_at(4, c.x >> 2, 16, c.z >> 2))) hit++;
    i++;
    if (hit + (total - i) < need) return -1; // cannot beat the bar any more
  }
  return hit / total;
}

function jobSearch(j) {
  // j.params immutable per search; prepare once per searchId
  if (!searchState || searchState.id !== j.searchId) {
    searchState = { id: j.searchId, ...prepSearch(j.params) };
  }
  const st = searchState, p = j.params;
  // generator is re-seeded continuously during search; force a re-init for later map jobs
  ex.ss_init(p.mc, 0, 0, 0, p.large | 0, p.edition === 'bedrock' ? 1 : 0);
  cur = { mc: p.mc, seed: null, dim: 0, large: p.large | 0, br: -1 };
  const t0 = performance.now(), hits = [];
  let tested = 0;
  let seq = j.seqStart != null ? BigInt(j.seqStart) : null;
  const fixed = seq != null && j.count;
  while (fixed ? tested < j.count : performance.now() - t0 < (j.budgetMs || 250)) {
    let lo, hi;
    if (seq != null) {
      const s = BigInt.asUintN(64, seq); lo = Number(s & 0xffffffffn) >>> 0; hi = Number(s >> 32n) >>> 0; seq++;
      if (p.bedrock) hi = (lo & 0x80000000) ? 0xffffffff : 0;
    } else [lo, hi] = randSeed(p.bedrock);
    tested++;
    if (st.sketch) {
      const sc = scoreSketch(st.sketch, lo, hi, j.bar || 0);
      if (sc >= 0) { hits.push({ seed: seedToStr(lo, hi), score: sc }); }
    } else if (testSeed(st, lo, hi)) {
      hits.push({ seed: seedToStr(lo, hi) });
    }
    if (hits.length >= 25) break;
  }
  return { tested, hits, seqNext: seq != null ? seq.toString() : null };
}

// ---------- dispatch ----------
// the 3D world (terrain, structures, meshing) is the Rust engine, loaded only when used
let RS = null;
const rs = async () => RS || (RS = await import('./rsengine.js'));
async function jobWgInit(j) { return (await rs()).engineInit(j); }
async function jobChunk(j) { return (await rs()).engineChunk(j); }
async function jobLayout(j) { return (await rs()).engineLayout(j); }
// debug/compare: biome from the Rust engine and from cubiomes at the same block
async function jobBiomeProbe(j) {
  ensure(j);
  const c = ex.ss_biome_at(4, j.x >> 2, j.y >> 2, j.z >> 2);
  const r = (await rs()).engineBiome(j).id;
  return { cubiomes: rgName(c), rust: rgName(r) };
}
const rgName = (id) => cstr(ex.ss_biome_name(cur.mc > 0 ? cur.mc : ex.ss_newest(), id)) || String(id);

const handlers = { meta: jobMeta, tile: jobTile, findBiome: jobFindBiome, structs: jobStructs, slime: jobSlime, world: jobWorldPoints, heights: jobHeights, heightsRect: jobHeightsRect, search: jobSearch, wgInit: jobWgInit, chunk: jobChunk, layout: jobLayout, biomeProbe: jobBiomeProbe };

self.onmessage = async (e) => {
  const { id, type, job, module } = e.data;
  if (type === 'boot') { await boot(module); self.postMessage({ id, ok: true }); return; }
  try {
    const res = await handlers[type](job);
    const transfer = res && res.__transfer ? res.__transfer : [];
    if (res && res.__transfer) delete res.__transfer;
    else for (const k of ['buf', 'heights', 'ids']) if (res && res[k] instanceof ArrayBuffer) transfer.push(res[k]);
    if (res && res.grid) transfer.push(res.grid.buffer);
    self.postMessage({ id, ok: true, res }, transfer);
  } catch (err) {
    cur = { mc: -1, seed: null, dim: null, large: -1, br: -1 };
    self.postMessage({ id, ok: false, err: String(err && err.stack || err) });
  }
};
