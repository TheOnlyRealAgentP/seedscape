// Worker-side glue for the Rust engine (engine.wasm): world generation, structure layouts and
// chunk meshing all run in Rust. This file only moves bytes in and out of wasm memory.
let mod = null, inst = null, ex = null, ready = false, worldKey = null;
let initArgs = null;
const enc = new TextEncoder(), dec = new TextDecoder();

function put(bytes) {
  const p = ex.alloc(bytes.length);
  new Uint8Array(ex.memory.buffer, p, bytes.length).set(bytes);
  return p;
}
function text(n) { return dec.decode(new Uint8Array(ex.memory.buffer, ex.text_ptr(), Math.abs(n))); }

function boot() {
  inst = new WebAssembly.Instance(mod, {});
  ex = inst.exports;
  const b = enc.encode(initArgs.bundle);
  const p = put(b);
  const r = ex.eng_init(p, b.length);
  ex.dealloc(p, b.length);
  if (r !== 0) throw new Error('engine: ' + text(r));
  for (const [path, bytes] of Object.entries(initArgs.files)) {
    const nb = enc.encode(path), np = put(nb), dp = put(bytes);
    ex.eng_add_file(np, nb.length, dp, bytes.length);
    ex.dealloc(np, nb.length); ex.dealloc(dp, bytes.length);
  }
  worldKey = null; ready = true;
}

/** Hand the worker the compiled engine and Minecraft's data (once per data version). */
export async function engineInit(j) {
  if (ready && initArgs && initArgs.version === j.version) return { ok: true };
  mod = j.module; initArgs = { version: j.version, bundle: j.bundle, files: j.files };
  boot();
  return { ok: true };
}

function setWorld(j) {
  let seed = BigInt.asIntN(64, BigInt(j.seed));
  if (j.bedrock && j.dim !== 0) seed = BigInt.asIntN(32, seed); // Bedrock Nether/End: low 32 bits
  const key = `${seed}|${j.dim}|${j.large ? 1 : 0}`;
  if (key === worldKey) return;
  const u = BigInt.asUintN(64, seed);
  const r = ex.eng_set_world(Number(u & 0xffffffffn), Number(u >> 32n), j.dim, j.large ? 1 : 0);
  if (r !== 0) throw new Error('engine: ' + text(r));
  worldKey = key;
}
// a trap (Rust panic) leaves the instance unusable: rebuild it before the next job
function guard(fn) {
  if (!ready) throw new Error('engine not initialised');
  try { return fn(); } catch (e) {
    if (e instanceof WebAssembly.RuntimeError) { try { boot(); } catch {} }
    throw e;
  }
}

export function engineChunk(j) {
  return guard(() => {
    setWorld(j);
    let pp = 0, pn = 0;
    if (j.pieces && j.pieces.length) { const b = enc.encode(JSON.stringify(j.pieces)); pp = put(b); pn = b.length; }
    if (ex.eng_set_xray) ex.eng_set_xray(j.xray | 0);
    const r = ex.eng_chunk(j.cx, j.cz, j.cutY == null ? -2147483648 : j.cutY, pp, pn);
    if (pn) ex.dealloc(pp, pn);
    if (r !== 0) throw new Error('engine: ' + text(r));
    const mem = ex.memory.buffer, meshes = [], transfer = [];
    const f32 = (layer, which) => new Float32Array(mem, ex.out_ptr(layer, which), ex.out_len(layer, which)).slice();
    for (let layer = 0; layer < 4; layer++) {
      const ni = ex.out_len(layer, 3);
      if (!ni) { meshes.push(null); continue; }
      const p = f32(layer, 0), uv = f32(layer, 1), c = f32(layer, 2);
      const idx32 = new Uint32Array(mem, ex.out_ptr(layer, 3), ni);
      const i = p.length / 3 < 65536 ? Uint16Array.from(idx32) : idx32.slice();
      meshes.push({ p: p.buffer, uv: uv.buffer, c: c.buffer, i: i.buffer, i32: i instanceof Uint32Array });
      transfer.push(p.buffer, uv.buffer, c.buffer, i.buffer);
    }
    const heights = new Int16Array(mem, ex.out_ptr(9, 0), ex.out_len(9, 0)).slice();
    transfer.push(heights.buffer);
    return { __transfer: transfer, meshes, heights: heights.buffer, sky: ex.out_sky(), cx: j.cx, cz: j.cz, cut: j.cutY ?? null, xray: j.xray | 0, rev: j.rev };
  });
}

export function engineLayout(j) {
  return guard(() => {
    setWorld(j);
    const kb = enc.encode(j.key), kp = put(kb);
    const n = ex.eng_layout(kp, kb.length, j.x, j.z, j.bedrock ? 1 : 0);
    ex.dealloc(kp, kb.length);
    if (n < 0) throw new Error('engine: ' + text(n));
    return JSON.parse(text(n));
  });
}

export function engineHeight(j) {
  return guard(() => { setWorld(j); return { y: ex.eng_base_height(j.x, j.z) }; });
}

export function engineBiome(j) {
  return guard(() => { setWorld(j); return { id: ex.eng_biome(j.x, j.y, j.z) }; });
}
