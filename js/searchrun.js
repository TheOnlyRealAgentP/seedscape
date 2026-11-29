// Drives a parallel seed search across the worker pool.
export class SearchRun {
  constructor(app, params, { sequentialFrom = null, onHits, onStats, maxHits = 200, bar = null } = {}) {
    this.app = app; this.params = params; this.onHits = onHits; this.onStats = onStats;
    this.maxHits = maxHits; this.barFn = bar;
    this.id = Math.random().toString(36).slice(2);
    this.running = false; this.tested = 0; this.hits = 0; this.t0 = 0;
    this.seq = sequentialFrom != null ? BigInt(sequentialFrom) : null;
    this.blockSize = 400; this.inflight = 0;
    this._vis = () => { if (!document.hidden && this.running) this._fill(); };
  }
  start() {
    this.running = true; this.t0 = performance.now();
    document.addEventListener('visibilitychange', this._vis);
    this._fill();
    this._tick = setInterval(() => this._stats(), 400);
  }
  stop() { this.running = false; clearInterval(this._tick); document.removeEventListener('visibilitychange', this._vis); this._stats(); }
  _fill() { if (document.hidden || !this.running) return; while (this.inflight < this.app.engine.size) this._next(); }
  get paused() { return document.hidden; }
  _next() {
    if (!this.running || document.hidden) return; // paused in background to save battery
    this.inflight++;
    const job = { searchId: this.id, params: this.params, budgetMs: 300, bar: this.barFn ? this.barFn() : 0 };
    if (this.seq != null) { job.seqStart = this.seq.toString(); job.count = this.blockSize; this.seq += BigInt(this.blockSize); }
    const t = performance.now();
    this.app.engine.run('search', job, { priority: 100 }).then(r => {
      this.inflight--;
      this.tested += r.tested;
      if (this.seq != null) { // adapt block size to ~300 ms of work
        const ms = performance.now() - t; if (ms > 0) this.blockSize = Math.max(20, Math.min(200000, Math.round(this.blockSize * 300 / ms)));
      }
      if (r.hits.length && this.running) { this.hits += r.hits.length; this.onHits(r.hits); }
      if (this.hits >= this.maxHits) { this.stop(); this.onStats?.(this.stats(), true); return; }
      this._next();
    }).catch(e => { this.inflight--; console.error(e); if (this.running) setTimeout(() => this._next(), 500); });
  }
  stats() {
    const s = (performance.now() - this.t0) / 1000;
    return { tested: this.tested, hits: this.hits, rate: s > 0 ? this.tested / s : 0, secs: s, next: this.seq != null ? this.seq.toString() : null };
  }
  _stats() { this.onStats?.(this.stats(), !this.running); }
}

export function fmtNum(n) {
  if (n >= 1e9) return (n / 1e9).toFixed(2) + 'B';
  if (n >= 1e6) return (n / 1e6).toFixed(2) + 'M';
  if (n >= 1e4) return (n / 1e3).toFixed(1) + 'k';
  return String(Math.round(n));
}
