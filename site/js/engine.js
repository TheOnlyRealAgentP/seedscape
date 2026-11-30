// Worker pool with a priority queue and stale-job cancellation.
import { PERF } from './perf.js';
export class Engine {
  constructor() {
    this.workers = []; this.idle = []; this.queue = []; this.pending = new Map(); this.nextId = 1;
  }
  async start() {
    const resp = await fetch('seedmap.wasm');
    const module = await WebAssembly.compileStreaming
      ? await WebAssembly.compileStreaming(resp).catch(async () => WebAssembly.compile(await (await fetch('seedmap.wasm')).arrayBuffer()))
      : await WebAssembly.compile(await resp.arrayBuffer());
    const n = PERF.workers;
    await Promise.all(Array.from({ length: n }, () => this._spawn(module)));
    this.size = n;
  }
  _spawn(module) {
    return new Promise((resolve, reject) => {
      const w = new Worker(new URL('./worker.js', import.meta.url), { type: 'module' });
      w.onmessage = (e) => {
        const { id, ok, res, err } = e.data;
        if (id === 0) { if (ok) { this.workers.push(w); this.idle.push(w); resolve(); } else reject(err); return; }
        const p = this.pending.get(id); this.pending.delete(id);
        this.idle.push(w);
        if (p) ok ? p.resolve(res) : p.reject(new Error(err));
        this._pump();
      };
      w.onerror = (e) => reject(e);
      w.postMessage({ id: 0, type: 'boot', module });
    });
  }
  /** Run a job. opts.priority (lower = sooner), opts.alive() returns false if no longer needed. */
  run(type, job, opts = {}) {
    return new Promise((resolve, reject) => {
      this.queue.push({ type, job, resolve, reject, priority: opts.priority ?? 0, alive: opts.alive, target: opts.target, seq: (this.seqC = (this.seqC || 0) + 1) });
      this._dirty = true; this._pump();
    });
  }
  /** Run the same job once on every worker (e.g. to hand them shared data). */
  broadcast(type, job, opts = {}) { return Promise.all(this.workers.map(w => this.run(type, job, { ...opts, target: w }))); }
  reprioritize(fn) { for (const q of this.queue) { const p = fn(q.job, q.type); if (p != null) q.priority = p; } this._dirty = true; }
  _pump() {
    if (this._dirty) { this.queue.sort((a, b) => a.priority - b.priority || a.seq - b.seq); this._dirty = false; }
    let qi = 0;
    while (this.idle.length && qi < this.queue.length) {
      const q = this.queue[qi];
      if (q.alive && !q.alive()) { this.queue.splice(qi, 1); q.reject(Object.assign(new Error('cancelled'), { cancelled: true })); continue; }
      const wi = q.target ? this.idle.indexOf(q.target) : this.idle.length - 1;
      if (wi < 0) { qi++; continue; }
      this.queue.splice(qi, 1);
      const w = this.idle.splice(wi, 1)[0], id = this.nextId++;
      this.pending.set(id, q);
      w.postMessage({ id, type: q.type, job: q.job });
    }
  }
  get busy() { return this.queue.length + this.pending.size; }
}
