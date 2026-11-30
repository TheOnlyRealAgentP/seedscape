// 2D tiled map: biome tiles, terrain shading, structure markers, overlays.
import { STRUCTURES, WORLD_POINTS } from './data.js';
import { PERF } from './perf.js';

const TILE = 256;
const MIN_LV = -3, MAX_LV = 8;      // blocks-per-pixel = 2^lv
const MAX_TILES = PERF.maxTiles;

export class Map2D {
  constructor(canvas, app) {
    this.cv = canvas; this.ctx = canvas.getContext('2d'); this.app = app;
    this.cx = 0; this.cz = 0; this.lv = 1;
    this.tiles = new Map();          // key -> {bmp, ids, n, biomes, t}
    this.inflight = new Set();
    this.structCells = new Map();    // key -> list | 'loading'
    this.slimeCells = new Map();
    this.worldPts = new Map();
    this.masks = new Map();
    this.highlight = null;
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
    this.W = r.width; this.H = r.height; this.dpr = dpr;
    this.cv.width = Math.round(r.width * dpr); this.cv.height = Math.round(r.height * dpr);
    this.cv.style.width = r.width + 'px'; this.cv.style.height = r.height + 'px';
    this.dirty = true;
  }
  invalidate() { this.dirty = true; }
  resetCaches() { this.tiles.clear(); this.structCells.clear(); this.slimeCells.clear(); this.worldPts.clear(); this.masks.clear(); this.inflight.clear(); this.dirty = true; }

  toWorld(sx, sy) { const b = this.bpp; return [this.cx + (sx - this.W / 2) * b, this.cz + (sy - this.H / 2) * b]; }
  toScreen(wx, wz) { const b = this.bpp; return [this.W / 2 + (wx - this.cx) / b, this.H / 2 + (wz - this.cz) / b]; }
  setView(cx, cz, lv) { this.cx = cx; this.cz = cz; if (lv != null) this.lv = Math.max(MIN_LV, Math.min(MAX_LV, lv)); this.dirty = true; this.app.onViewChange(); }
  zoomAt(sx, sy, dl) {
    const [wx, wz] = this.toWorld(sx, sy);
    if (dl < 0 && this.lv <= MIN_LV + 1e-6 && this.app.enter3DAt) {
      // already at the closest level: keep zooming to fly into the 3D world here
      const now = performance.now();
      this.over = (now - (this.overT || 0) < 1200 ? (this.over || 0) : 0) - dl; this.overT = now;
      if (this.over > 0.9) { this.over = 0; this.app.enter3DAt(Math.round(wx), Math.round(wz)); return; }
      if (!this._overHint) { this._overHint = true; this.app.flash('Keep zooming in to fly into 3D here'); }
    }
    this.lv = Math.max(MIN_LV, Math.min(MAX_LV, this.lv + dl));
    const b = this.bpp; this.cx = wx - (sx - this.W / 2) * b; this.cz = wz - (sy - this.H / 2) * b;
    this.dirty = true; this.app.onViewChange();
  }

  // ---------- input ----------
  _bindInput() {
    const cv = this.cv, ptrs = new Map();
    let drag = null, pinch = null, moved = false;
    cv.addEventListener('pointerdown', e => {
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
      }
      this.app.onHover(this.pick(e.offsetX, e.offsetY));
    });
    const up = e => {
      ptrs.delete(e.pointerId);
      if (ptrs.size < 2) pinch = null;
      if (ptrs.size === 0) { if (drag && !moved) this.app.onClick(this.pick(e.offsetX, e.offsetY), e); drag = null; }
    };
    cv.addEventListener('pointerup', up); cv.addEventListener('pointercancel', up);
    cv.addEventListener('pointerleave', () => this.app.onHover(null));
    cv.addEventListener('wheel', e => {
      e.preventDefault();
      const dl = (e.deltaMode === 1 ? e.deltaY * 16 : e.deltaY) * 0.0025;
      this.zoomAt(e.offsetX, e.offsetY, dl);
    }, { passive: false });
    cv.addEventListener('dblclick', e => this.zoomAt(e.offsetX, e.offsetY, e.shiftKey ? 1 : -1));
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
  tileKey(L, tx, tz) { return `${this.app.worldKey}|${this.app.state.shade ? 1 : 0}|${L}|${tx}|${tz}`; }

  requestTile(L, tx, tz, prio) {
    const key = this.tileKey(L, tx, tz);
    if (this.tiles.has(key) || this.inflight.has(key)) return;
    this.inflight.add(key);
    const span = TILE * Math.pow(2, L), s = this.app.state;
    const job = { ...this.app.genParams(), x0: tx * span, z0: tz * span, bpp: Math.pow(2, L), shade: s.shade, y: s.y };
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
      if (t) { t.t = performance.now(); ctx.drawImage(t.bmp, sx, sy, sz + 0.5, sz + 0.5); if (this.highlight != null) this._drawMask(t, this.tileKey(L, tx, tz), sx, sy, sz); }
      else this._drawFallback(L, tx, tz, sx, sy, sz);
    }
    ctx.imageSmoothingEnabled = true;
    if (app.state.overlays.slime && app.state.dim === 0 && b <= 4) this._drawSlime();
    if (app.state.overlays.grid) this._drawGrid();
    this._drawStructures();
    app.drawScaleBar(b);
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
    const mk = key + '|h' + this.highlight;
    let m = this.masks.get(mk);
    if (!m) {
      const c = new OffscreenCanvas(t.n, t.n), cx = c.getContext('2d'), im = cx.createImageData(t.n, t.n);
      for (let i = 0; i < t.ids.length; i++) if (t.ids[i] !== this.highlight) im.data[i * 4 + 3] = 170;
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
    const counts = {};
    if (app.structuresAllowed()) {
      for (const def of STRUCTURES) {
        if (def.dim !== s.dim || !s.structs[def.key] || !app.structAvailable(def)) continue;
        if (b > def.maxBpp) { counts[def.key] = null; continue; }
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
  }
}

export function drawIcon(ctx, def, x, y, size, colorOverride, selected) {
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
