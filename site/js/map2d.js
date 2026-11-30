// 2D tiled map: biome tiles, terrain shading, structure markers, overlays.
import { STRUCTURES, WORLD_POINTS } from './data.js';
import { PERF } from './perf.js';

const TILE = 256;
const MIN_LV = -4, MAX_LV = 8;      // blocks-per-pixel = 2^lv
const MAX_TILES = PERF.maxTiles;

export class Map2D {
  constructor(canvas, app) {
    this.cv = canvas; this.ctx = canvas.getContext('2d'); this.app = app;
    // overlay above the map (and above the top-down 3D layer): icons, labels, selection
    this.ov = document.createElement('canvas');
    Object.assign(this.ov.style, { position: 'absolute', left: '0', top: '0', pointerEvents: 'none' });
    canvas.after(this.ov); this.octx = this.ov.getContext('2d');
    this.cx = 0; this.cz = 0; this.lv = 1;
    this.tiles = new Map();          // key -> {bmp, ids, n, biomes, t}
    this.inflight = new Set();
    this.structCells = new Map();    // key -> list | 'loading'
    this.slimeCells = new Map();
    this.worldPts = new Map();
    this.masks = new Map();
    this.highlight = new Set();      // biome ids highlighted from the Biomes panel
    this.markers = [];               // screen-space markers drawn last frame
    this.dirty = true; this.wanted = new Set();
    this._bindInput();
    new ResizeObserver(() => this.resize()).observe(canvas.parentElement);
    this.resize();
    const loop = () => { if (this.dirty && this.visible) { this.dirty = false; this.draw(); } requestAnimationFrame(loop); };
    this.visible = true; requestAnimationFrame(loop);
  }

  get bpp() { return Math.pow(2, this.lv); }
  resize() {
    const r = this.cv.parentElement.getBoundingClientRect(), dpr = Math.min(PERF.dprCap, window.devicePixelRatio || 1);
    if (!r.width || !r.height) return; // hidden (3D mode): keep the last real size
    this.W = r.width; this.H = r.height; this.dpr = dpr;
    this.cv.width = Math.round(r.width * dpr); this.cv.height = Math.round(r.height * dpr);
    this.cv.style.width = r.width + 'px'; this.cv.style.height = r.height + 'px';
    if (this.app.map === this) this.app.onViewChange();
    this.ov.width = this.cv.width; this.ov.height = this.cv.height; this.ov.style.width = this.cv.style.width; this.ov.style.height = this.cv.style.height;
    this.dirty = true;
  }
  invalidate() { this.dirty = true; }
  resetCaches() { this.tiles.clear(); this.structCells.clear(); this.slimeCells.clear(); this.worldPts.clear(); this.masks.clear(); this.inflight.clear(); this.dirty = true; }

  toWorld(sx, sy) { const b = this.bpp; return [this.cx + (sx - this.W / 2) * b, this.cz + (sy - this.H / 2) * b]; }
  toScreen(wx, wz) { const b = this.bpp; return [this.W / 2 + (wx - this.cx) / b, this.H / 2 + (wz - this.cz) / b]; }
  setView(cx, cz, lv) { this.cx = cx; this.cz = cz; if (lv != null) this.lv = Math.max(MIN_LV, Math.min(MAX_LV, lv)); this.dirty = true; this.app.onViewChange(); }
  get viewBlocks() { return this.W * this.bpp; }
  isVisible(wx, wz) { const [sx, sy] = this.toScreen(wx, wz); return sx >= 0 && sy >= 0 && sx <= this.W && sy <= this.H; }
  zoomAt(sx, sy, dl) {
    const [wx, wz] = this.toWorld(sx, sy);
    this.lv = Math.max(MIN_LV, Math.min(MAX_LV, this.lv + dl));
    const b = this.bpp; this.cx = wx - (sx - this.W / 2) * b; this.cz = wz - (sy - this.H / 2) * b;
    this.dirty = true; this.app.onViewChange();
  }

  // ---------- input ----------
  _bindInput() {
    const cv = this.cv, ptrs = new Map();
    let drag = null, pinch = null, moved = false;
    let trail = [];
    cv.addEventListener('pointerdown', e => {
      this._fling = null; trail = [];
      cv.setPointerCapture(e.pointerId); ptrs.set(e.pointerId, [e.offsetX, e.offsetY]); moved = false;
      if (ptrs.size === 1) drag = { x: e.offsetX, y: e.offsetY, cx: this.cx, cz: this.cz };
      if (ptrs.size === 2) { const [a, b] = [...ptrs.values()]; pinch = { d: Math.hypot(a[0] - b[0], a[1] - b[1]), lv: this.lv }; drag = null; }
    });
    cv.addEventListener('pointermove', e => {
      if (ptrs.has(e.pointerId)) ptrs.set(e.pointerId, [e.offsetX, e.offsetY]);
      if (pinch && ptrs.size === 2) {
        const [a, b] = [...ptrs.values()]; const d = Math.hypot(a[0] - b[0], a[1] - b[1]);
        const target = pinch.lv - Math.log2(d / pinch.d);
        this.zoomAt((a[0] + b[0]) / 2, (a[1] + b[1]) / 2, target - this.lv); moved = true; return;
      }
      if (drag) {
        const dx = e.offsetX - drag.x, dy = e.offsetY - drag.y;
        if (Math.abs(dx) + Math.abs(dy) > 3) moved = true;
        this.cx = drag.cx - dx * this.bpp; this.cz = drag.cz - dy * this.bpp; this.dirty = true; this.app.onViewChange();
        const t = performance.now(); trail.push([t, e.offsetX, e.offsetY]); while (trail.length > 2 && t - trail[0][0] > 90) trail.shift();
      }
      this.app.onHover(this.pick(e.offsetX, e.offsetY));
    });
    const up = e => {
      ptrs.delete(e.pointerId);
      if (ptrs.size < 2) pinch = null;
      if (ptrs.size === 0) {
        if (drag && !moved) this.app.onClick(this.pick(e.offsetX, e.offsetY), e);
        else if (drag && trail.length >= 2) {
          // flick: keep gliding and slow down
          const a = trail[0], b = trail[trail.length - 1], dt = Math.max(8, b[0] - a[0]);
          const vx = (b[1] - a[1]) / dt, vy = (b[2] - a[2]) / dt;
          if (performance.now() - b[0] < 60 && Math.hypot(vx, vy) > 0.25) this._startFling(vx, vy);
        }
        drag = null;
      }
    };
    cv.addEventListener('pointerup', up); cv.addEventListener('pointercancel', up);
    cv.addEventListener('pointerleave', () => this.app.onHover(null));
    cv.addEventListener('wheel', e => {
      e.preventDefault(); this._fling = null;
      const dl = (e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY) * 0.0025;
      this.zoomAt(e.offsetX, e.offsetY, dl);
    }, { passive: false });
    cv.addEventListener('dblclick', e => this.zoomAt(e.offsetX, e.offsetY, e.shiftKey ? 1 : -1));
  }

  _startFling(vx, vy) {
    const f = this._fling = { vx, vy, t: performance.now() };
    const step = (now) => {
      if (this._fling !== f) return;
      const dt = Math.min(40, now - f.t); f.t = now;
      const k = Math.exp(-dt / 260);
      f.vx *= k; f.vy *= k;
      this.cx -= f.vx * dt * this.bpp; this.cz -= f.vy * dt * this.bpp; this.dirty = true; this.app.onViewChange();
      if (Math.hypot(f.vx, f.vy) > 0.02) requestAnimationFrame(step); else this._fling = null;
    };
    requestAnimationFrame(step);
  }

  pick(sx, sy) {
    const [wx, wz] = this.toWorld(sx, sy);
    let best = null, bd = PERF.pickRadius;
    for (const m of this.markers) { const d = Math.hypot(m.sx - sx, m.sy - sy); if (d < bd) { bd = d; best = m; } }
    return { wx: Math.floor(wx), wz: Math.floor(wz), biome: this.biomeAt(wx, wz), marker: best, sx, sy };
  }
  biomeAt(wx, wz) {
    const L = this.tileLevel(), span = TILE * Math.pow(2, L);
    const tx = Math.floor(wx / span), tz = Math.floor(wz / span);
    const t = this.tiles.get(this.tileKey(L, tx, tz));
    if (!t || !t.ids) return null;
    const fx = (wx - tx * span) / span, fz = (wz - tz * span) / span;
    const i = Math.min(t.n - 1, Math.floor(fz * t.n)) * t.n + Math.min(t.n - 1, Math.floor(fx * t.n));
    return t.ids[i];
  }

  // ---------- tiles ----------
  tileLevel() { return Math.max(-2, Math.min(MAX_LV, Math.round(this.lv))); }
  tileKey(L, tx, tz) { const s = this.app.state; return `${this.app.worldKey}|${s.shade ? 1 : 0}${s.borders ? 1 : 0}|${s.y}|${L}|${tx}|${tz}`; }

  requestTile(L, tx, tz, prio) {
    const key = this.tileKey(L, tx, tz);
    if (this.tiles.has(key) || this.inflight.has(key)) return;
    this.inflight.add(key);
    const span = TILE * Math.pow(2, L), s = this.app.state;
    const job = { ...this.app.genParams(), x0: tx * span, z0: tz * span, bpp: Math.pow(2, L), shade: s.shade, borders: s.borders, y: s.y };
    this.app.engine.run('tile', job, { priority: prio, alive: () => this.wanted.has(key) })
      .then(async res => {
        this.inflight.delete(key);
        const bmp = await createImageBitmap(new ImageData(new Uint8ClampedArray(res.buf), TILE, TILE));
        this.tiles.set(key, { bmp, ids: res.ids ? new Uint8Array(res.ids) : null, n: res.n, biomes: res.biomes || [], t: performance.now() });
        this._evict(); this.dirty = true; this.app.onTilesChanged();
      })
      .catch(err => { this.inflight.delete(key); if (!err.cancelled) console.warn('tile', err); });
  }
  _evict() {
    if (this.tiles.size <= MAX_TILES) return;
    const arr = [...this.tiles.entries()].filter(([k]) => !this.wanted.has(k)).sort((a, b) => a[1].t - b[1].t);
    for (let i = 0; i < arr.length && this.tiles.size > MAX_TILES * 0.8; i++) { arr[i][1].bmp.close?.(); this.tiles.delete(arr[i][0]); }
  }

  visibleTiles(L, margin = 0) {
    const span = TILE * Math.pow(2, L), b = this.bpp;
    const [x0, z0] = [this.cx - this.W / 2 * b - margin * span, this.cz - this.H / 2 * b - margin * span];
    const [x1, z1] = [this.cx + this.W / 2 * b + margin * span, this.cz + this.H / 2 * b + margin * span];
    const out = [];
    for (let tz = Math.floor(z0 / span); tz <= Math.floor(z1 / span); tz++)
      for (let tx = Math.floor(x0 / span); tx <= Math.floor(x1 / span); tx++) out.push([tx, tz, span]);
    return out;
  }

  // ---------- drawing ----------
  draw() {
    const ctx = this.ctx, app = this.app, dpr = this.dpr;
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    ctx.fillStyle = app.dimDef.bg; ctx.fillRect(0, 0, this.W, this.H);
    if (!app.ready) return;
    const L = this.tileLevel(), b = this.bpp;
    const vis = this.visibleTiles(L, 1);
    this.wanted = new Set();
    const ctr = TILE * Math.pow(2, L);
    for (const [tx, tz, span] of vis) {
      const key = this.tileKey(L, tx, tz); this.wanted.add(key);
      const d = Math.hypot((tx + 0.5) * span - this.cx, (tz + 0.5) * span - this.cz) / ctr;
      this.requestTile(L, tx, tz, d);
    }
    // keep prioritising by distance as we move
    app.engine.reprioritize((job, type) => type === 'tile' ? Math.hypot(job.x0 + job.bpp * 128 - this.cx, job.z0 + job.bpp * 128 - this.cz) / (job.bpp * 256) + (job.bpp === Math.pow(2, L) ? 0 : 50) : null);

    ctx.imageSmoothingEnabled = b > 1;
    for (const [tx, tz, span] of vis) {
      const [sx, sy] = this.toScreen(tx * span, tz * span); const sz = span / b;
      if (sx > this.W || sy > this.H || sx + sz < 0 || sy + sz < 0) continue;
      const t = this.tiles.get(this.tileKey(L, tx, tz));
      if (t) { t.t = performance.now(); ctx.drawImage(t.bmp, sx, sy, sz + 0.5, sz + 0.5); if (this.highlight.size) this._drawMask(t, this.tileKey(L, tx, tz), sx, sy, sz); }
      else this._drawFallback(L, tx, tz, sx, sy, sz);
    }
    ctx.imageSmoothingEnabled = true;
    // everything else goes on the overlay, which sits above the top-down 3D layer
    const o = this.octx; o.setTransform(dpr, 0, 0, dpr, 0, 0); o.clearRect(0, 0, this.W, this.H);
    this.ctx = o;
    try {
      if (app.state.overlays.slime && app.state.dim === 0 && b <= 4) this._drawSlime();
      if (app.state.overlays.grid) this._drawGrid();
      if (app.state.labels && !app.overhead3D) this._drawLabels(L, vis);
      this._drawStructures();
      app.drawMapExtras?.(o, this);
      this._drawSelection();
    } finally { this.ctx = ctx; }
    app.drawScaleBar(b);
  }

  /** Biome names at the middle of the larger patches, spaced out so they don't pile up. */
  _drawLabels(L, vis) {
    const ctx = this.ctx, placed = [], cands = [];
    for (const [tx, tz, span] of vis) {
      const t = this.tiles.get(this.tileKey(L, tx, tz));
      if (!t || !t.ids) continue;
      if (!t.labels) t.labels = tileLabels(t);
      for (const lb of t.labels) {
        const [sx, sy] = this.toScreen((tx + lb.fx) * span, (tz + lb.fz) * span);
        if (sx < 20 || sy < 14 || sx > this.W - 20 || sy > this.H - 14) continue;
        cands.push({ sx, sy, id: lb.id, w: lb.w });
      }
    }
    cands.sort((a, b) => b.w - a.w);
    ctx.font = '16px "Seedscape Pixel", system-ui, sans-serif'; ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    ctx.lineJoin = 'round';
    for (const c of cands) {
      const name = this.app.prettyBiomeName(c.id); if (!name) continue;
      if (placed.some(p => Math.hypot(p.sx - c.sx, p.sy - c.sy) < (p.name === name ? 260 : 70))) continue;
      placed.push({ sx: c.sx, sy: c.sy, name });
      // Minecraft-style text: a hard drop shadow
      const tx = Math.round(c.sx), ty = Math.round(c.sy);
      ctx.fillStyle = 'rgba(30,30,30,.9)'; ctx.fillText(name, tx + 2, ty + 2);
      ctx.fillStyle = '#fff'; ctx.fillText(name, tx, ty);
      if (placed.length > 40) break;
    }
  }
  /** Corner brackets round the selected spot. */
  _drawSelection() {
    const p = this.app.selected; if (!p || p.marker) return;
    const [sx, sy] = this.toScreen(p.wx + 0.5, p.wz + 0.5), r = 11, k = 5, ctx = this.ctx;
    ctx.lineWidth = 2; ctx.strokeStyle = '#fff'; ctx.shadowColor = 'rgba(0,0,0,.7)'; ctx.shadowBlur = 3;
    ctx.beginPath();
    for (const [dx, dy] of [[-1, -1], [1, -1], [1, 1], [-1, 1]]) {
      const x = sx + dx * r, y = sy + dy * r;
      ctx.moveTo(x, y - dy * k); ctx.lineTo(x, y); ctx.lineTo(x - dx * k, y);
    }
    ctx.stroke(); ctx.shadowBlur = 0;
  }

  _drawFallback(L, tx, tz, sx, sy, sz) {
    const ctx = this.ctx;
    for (let up = 1; up <= 4; up++) {               // parent tiles, cropped
      const PL = L + up; if (PL > MAX_LV) break;
      const f = 1 << up, ptx = Math.floor(tx / f), ptz = Math.floor(tz / f);
      const p = this.tiles.get(this.tileKey(PL, ptx, ptz));
      if (p) {
        const sub = TILE / f, ox = (tx - ptx * f) * sub, oz = (tz - ptz * f) * sub;
        ctx.drawImage(p.bmp, ox, oz, sub, sub, sx, sy, sz + 0.5, sz + 0.5); return;
      }
    }
    ctx.fillStyle = 'rgba(255,255,255,0.03)'; ctx.fillRect(sx + 1, sy + 1, sz - 2, sz - 2);
  }

  _drawMask(t, key, sx, sy, sz) {
    if (!t.ids) return;
    const dim = this.app.state.dimOthers !== false;
    const mk = key + '|h' + [...this.highlight].sort().join(',') + (dim ? 'd' : 'l');
    let m = this.masks.get(mk);
    if (!m) {
      const c = new OffscreenCanvas(t.n, t.n), cx = c.getContext('2d'), im = cx.createImageData(t.n, t.n);
      // dim the rest, or (with dimming off) lighten the highlighted biomes
      for (let i = 0; i < t.ids.length; i++) {
        const on = this.highlight.has(t.ids[i]);
        if (dim ? !on : on) { const o = i * 4; if (!dim) { im.data[o] = im.data[o + 1] = im.data[o + 2] = 255; im.data[o + 3] = 90; } else im.data[o + 3] = 170; }
      }
      cx.putImageData(im, 0, 0); m = c; this.masks.set(mk, m);
      if (this.masks.size > 400) this.masks.delete(this.masks.keys().next().value);
    }
    this.ctx.imageSmoothingEnabled = false; this.ctx.drawImage(m, sx, sy, sz + 0.5, sz + 0.5); this.ctx.imageSmoothingEnabled = this.bpp > 1;
  }

  _cells(size) {
    const b = this.bpp, x0 = this.cx - this.W / 2 * b, z0 = this.cz - this.H / 2 * b, x1 = this.cx + this.W / 2 * b, z1 = this.cz + this.H / 2 * b;
    const out = [];
    for (let cz = Math.floor(z0 / size); cz <= Math.floor(z1 / size); cz++)
      for (let cx = Math.floor(x0 / size); cx <= Math.floor(x1 / size); cx++) out.push([cx, cz]);
    return out;
  }

  _drawSlime() {
    const CS = 2048, ctx = this.ctx;
    ctx.imageSmoothingEnabled = false;
    for (const [cx, cz] of this._cells(CS)) {
      const key = `${this.app.worldKey}|${cx}|${cz}`;
      const v = this.slimeCells.get(key);
      if (!v) {
        this.slimeCells.set(key, 'loading');
        this.app.engine.run('slime', { ...this.app.genParams(), x0: cx * CS, z0: cz * CS, size: CS }, { priority: 5 }).then(r => {
          const c = new OffscreenCanvas(r.cw, r.cw), x = c.getContext('2d'), im = x.createImageData(r.cw, r.cw);
          for (let i = 0; i < r.grid.length; i++) if (r.grid[i]) { im.data[i * 4] = 90; im.data[i * 4 + 1] = 230; im.data[i * 4 + 2] = 70; im.data[i * 4 + 3] = 150; }
          x.putImageData(im, 0, 0); this.slimeCells.set(key, c); this.dirty = true;
        }).catch(() => this.slimeCells.delete(key));
        continue;
      }
      if (v === 'loading') continue;
      const [sx, sy] = this.toScreen(cx * CS, cz * CS); ctx.drawImage(v, sx, sy, CS / this.bpp, CS / this.bpp);
    }
    ctx.imageSmoothingEnabled = true;
  }

  _drawGrid() {
    const ctx = this.ctx, b = this.bpp;
    const lines = (size, style, w) => {
      if (size / b < 6) return;
      ctx.strokeStyle = style; ctx.lineWidth = w; ctx.beginPath();
      const [x0, z0] = this.toWorld(0, 0), [x1, z1] = this.toWorld(this.W, this.H);
      for (let x = Math.ceil(x0 / size) * size; x <= x1; x += size) { const sx = Math.round(this.toScreen(x, 0)[0]) + 0.5; ctx.moveTo(sx, 0); ctx.lineTo(sx, this.H); }
      for (let z = Math.ceil(z0 / size) * size; z <= z1; z += size) { const sy = Math.round(this.toScreen(0, z)[1]) + 0.5; ctx.moveTo(0, sy); ctx.lineTo(this.W, sy); }
      ctx.stroke();
    };
    lines(16, 'rgba(0,0,0,0.18)', 1);
    lines(512, 'rgba(255,255,255,0.35)', 1);
    // axes
    ctx.strokeStyle = 'rgba(255,80,80,0.6)'; ctx.lineWidth = 1.5; ctx.beginPath();
    const [ox, oz] = this.toScreen(0, 0); ctx.moveTo(ox, 0); ctx.lineTo(ox, this.H); ctx.moveTo(0, oz); ctx.lineTo(this.W, oz); ctx.stroke();
  }

  _drawStructures() {
    const app = this.app, s = app.state, b = this.bpp, ctx = this.ctx;
    this.markers = [];
    const counts = {}, hidden = [];
    if (app.structuresAllowed() && s.showStructs !== false) {
      for (const def of STRUCTURES) {
        if (def.dim !== s.dim || !s.structs[def.key] || !app.structAvailable(def)) continue;
        if (b > def.maxBpp) { counts[def.key] = null; hidden.push(def.name); continue; }
        const CS = Math.max(2048, def.maxBpp * 256);
        let n = 0;
        for (const [cx, cz] of this._cells(CS)) {
          const key = `${app.worldKey}|${def.t}|${cx}|${cz}`;
          const v = this.structCells.get(key);
          if (v === undefined) {
            this.structCells.set(key, 'loading');
            app.engine.run('structs', { ...app.genParams(), stype: def.t, x0: cx * CS, z0: cz * CS, size: CS }, { priority: 2 })
              .then(r => { this.structCells.set(key, r.list); this.dirty = true; app.onTilesChanged(); })
              .catch(e => { this.structCells.delete(key); console.warn(e); });
            continue;
          }
          if (v === 'loading') continue;
          for (const [x, z, extra] of v) {
            const [sx, sy] = this.toScreen(x + 8, z + 8);
            if (sx < -20 || sy < -20 || sx > this.W + 20 || sy > this.H + 20) continue;
            n++;
            this.markers.push({ def, x, z, extra, sx, sy });
          }
        }
        counts[def.key] = n;
      }
    }
    // world points (spawn, strongholds, gateway ring)
    const wk = app.worldKey, wp = this.worldPts.get(wk);
    if (wp === undefined) {
      this.worldPts.set(wk, 'loading');
      app.engine.run('world', { ...app.genParams(), accurateSpawn: true }, { priority: 1 })
        .then(r => { this.worldPts.set(wk, r); this.dirty = true; app.onWorldPoints(r); })
        .catch(e => { console.warn(e); this.worldPts.set(wk, {}); });
    } else if (wp !== 'loading') {
      const add = (key, list) => {
        const def = WORLD_POINTS.find(d => d.key === key);
        if (!s.points[key] || !list) return;
        let n = 0;
        for (const [x, z] of list) { const [sx, sy] = this.toScreen(x + 8, z + 8); if (sx < -20 || sy < -20 || sx > this.W + 20 || sy > this.H + 20) continue; n++; this.markers.push({ def, x, z, sx, sy, point: true }); }
        counts[key] = n;
      };
      if (s.dim === 0 && app.structuresAllowed()) add('stronghold', wp.strongholds);
      if (s.dim === 0) add('spawn', wp.spawn ? [wp.spawn] : null);
      if (s.dim === 1 && app.structuresAllowed()) add('gateway_ring', wp.gateways);
    }
    // icons shrink a little when zoomed out
    const size = b >= 16 ? 14 : b >= 4 ? 17 : 21;
    for (const m of this.markers) drawIcon(ctx, m.def, m.sx, m.sy, m.def.key === 'spawn' ? 24 : size, m.extra ? '#7d8b6a' : null, m === app.selected?.marker);
    // pinned search location
    if (app.pin) { const [sx, sy] = this.toScreen(app.pin[0], app.pin[1]); drawPin(ctx, sx, sy); }
    if (app.sketchOverlay) app.sketchOverlay(ctx, this);
    app.onCounts(counts);
    app.onHiddenStructures?.(hidden);
  }
}

/** Label spots for a tile: the centre of each biome that covers a good share of it. */
function tileLabels(t) {
  const n = t.n, acc = new Map();
  for (let z = 0; z < n; z++) for (let x = 0; x < n; x++) {
    const id = t.ids[z * n + x]; if (id === 255) continue;
    let a = acc.get(id); if (!a) acc.set(id, a = [0, 0, 0]);
    a[0]++; a[1] += x; a[2] += z;
  }
  const out = [];
  for (const [id, [c, sx, sz]] of acc) {
    if (c < n * n * 0.06) continue;
    const fx = (sx / c + 0.5) / n, fz = (sz / c + 0.5) / n;
    // the centroid of a curved patch can fall outside it
    if (t.ids[Math.min(n - 1, Math.floor(fz * n)) * n + Math.min(n - 1, Math.floor(fx * n))] !== id) continue;
    out.push({ id, fx, fz, w: c / (n * n) });
  }
  return out;
}

// Icons are painted once per (look, size, scale) into a small sprite and then copied: a blurred
// shadow + path + text per marker cost ~25µs each, which added up to ~60ms a frame with thousands on screen.
const sprites = new Map();
export function drawIcon(ctx, def, x, y, size, colorOverride, selected) {
  const k = ctx.getTransform().a || 1;
  const key = `${def.key || def.glyph}|${def.color}|${def.shape}|${size}|${colorOverride || ''}|${selected ? 1 : 0}|${k}`;
  let sp = sprites.get(key);
  if (!sp) {
    if (sprites.size > 600) sprites.clear();
    const pad = 4, half = size / 2 + pad, px = Math.ceil(half * 2 * k);
    const c = document.createElement('canvas'); c.width = c.height = px;
    const g = c.getContext('2d'); g.scale(k, k);
    paintIcon(g, def, half, half, size, colorOverride, selected);
    sp = { c, half, w: px / k };
    sprites.set(key, sp);
  }
  // snap to device pixels so copies stay as crisp as the original
  ctx.drawImage(sp.c, Math.round((x - sp.half) * k) / k, Math.round((y - sp.half) * k) / k, sp.w, sp.w);
}
function paintIcon(ctx, def, x, y, size, colorOverride, selected) {
  const r = size / 2, col = colorOverride || def.color;
  ctx.save(); ctx.translate(x, y);
  ctx.shadowColor = 'rgba(0,0,0,0.55)'; ctx.shadowBlur = 4; ctx.shadowOffsetY = 1;
  ctx.beginPath();
  switch (def.shape) {
    case 'square': ctx.roundRect(-r * 0.85, -r * 0.85, r * 1.7, r * 1.7, r * 0.3); break;
    case 'diamond': ctx.moveTo(0, -r); ctx.lineTo(r, 0); ctx.lineTo(0, r); ctx.lineTo(-r, 0); ctx.closePath(); break;
    case 'triangle': ctx.moveTo(0, -r); ctx.lineTo(r * 0.95, r * 0.75); ctx.lineTo(-r * 0.95, r * 0.75); ctx.closePath(); break;
    case 'hex': for (let i = 0; i < 6; i++) { const a = Math.PI / 6 + i * Math.PI / 3; ctx.lineTo(Math.cos(a) * r, Math.sin(a) * r); } ctx.closePath(); break;
    case 'star': for (let i = 0; i < 10; i++) { const a = -Math.PI / 2 + i * Math.PI / 5, rr = i % 2 ? r * 0.45 : r; ctx.lineTo(Math.cos(a) * rr, Math.sin(a) * rr); } ctx.closePath(); break;
    default: ctx.arc(0, 0, r * 0.9, 0, Math.PI * 2);
  }
  ctx.fillStyle = col; ctx.fill();
  ctx.shadowColor = 'transparent';
  ctx.lineWidth = selected ? 3 : 1.5; ctx.strokeStyle = selected ? '#fff' : 'rgba(0,0,0,0.75)'; ctx.stroke();
  if (def.shape !== 'star') {
    const lum = luminance(col);
    ctx.fillStyle = lum > 0.55 ? '#111' : '#fff';
    ctx.font = `700 ${Math.round(size * (def.glyph.length > 1 ? 0.42 : 0.55))}px ui-sans-serif, system-ui, sans-serif`;
    ctx.textAlign = 'center'; ctx.textBaseline = 'middle';
    ctx.fillText(def.glyph, 0, def.shape === 'triangle' ? r * 0.18 : 0.5);
  }
  ctx.restore();
}
function drawPin(ctx, x, y) {
  ctx.save(); ctx.translate(x, y); ctx.fillStyle = '#ff4d6d'; ctx.strokeStyle = '#fff'; ctx.lineWidth = 2;
  ctx.beginPath(); ctx.arc(0, -16, 7, Math.PI, 0); ctx.lineTo(0, 0); ctx.closePath(); ctx.fill(); ctx.stroke(); ctx.restore();
}
function luminance(hex) {
  const n = parseInt(hex.slice(1), 16); return (0.299 * (n >> 16 & 255) + 0.587 * (n >> 8 & 255) + 0.114 * (n & 255)) / 255;
}
