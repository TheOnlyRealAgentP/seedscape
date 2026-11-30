// Seedscape main controller: state, UI wiring, legend, hover/popup, URL sync.
import { Engine } from './engine.js';
import { Map2D, drawIcon } from './map2d.js';
import { DIMENSIONS, STRUCTURES, WORLD_POINTS, OVERLAYS, DISPLAY_KEYS, prettyBiome, prettyVersion, BEDROCK_CONFIDENCE, CONFIDENCE_TEXT } from './data.js';
import { initFinder } from './finder.js';
import { initSandbox } from './sandbox.js';
import { initMobile } from './mobile.js';
import { PERF } from './perf.js';

const $ = (id) => document.getElementById(id);
const el = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (k === 'class') e.className = v; else if (k === 'html') e.innerHTML = v;
    else if (k.startsWith('on')) e.addEventListener(k.slice(2), v); else if (v !== false && v != null) e.setAttribute(k, v === true ? '' : v);
  }
  for (const k of kids.flat()) if (k != null) e.append(k.nodeType ? k : document.createTextNode(k));
  return e;
};
export { $, el };

// ---------- seeds ----------
export function javaStringHash(s) { let h = 0; for (let i = 0; i < s.length; i++) h = (Math.imul(31, h) + s.charCodeAt(i)) | 0; return h; }
export function parseSeed(text) {
  const t = (text || '').trim();
  if (!t) return null;
  if (/^[+-]?\d+$/.test(t)) {
    const b = BigInt(t);
    if (b >= -(2n ** 63n) && b < 2n ** 63n) return b.toString();
  }
  return String(javaStringHash(t));
}
export function randomSeed(edition) {
  const u = new Uint32Array(2); crypto.getRandomValues(u);
  if (edition === 'bedrock') return String(u[0] | 0);
  return BigInt.asIntN(64, (BigInt(u[1]) << 32n) | BigInt(u[0])).toString();
}

class App {
  constructor() {
    this.engine = new Engine();
    this.state = {
      seed: '0', edition: 'java', mc: 0, dim: 0, large: 0, y: 63, shade: false, borders: true, labels: true, terrain3d: true, mode: '2d', style3d: 'game',
      overlays: { slime: false, grid: false }, structs: {}, points: { spawn: true, stronghold: true, gateway_ring: true },
    };
    for (const s of STRUCTURES) this.state.structs[s.key] = !s.off;
    try { const d = JSON.parse(localStorage.getItem('seedscape-display') || '{}'); for (const k of DISPLAY_KEYS) if (typeof d[k] === 'boolean') this.state[k] = d[k]; } catch { /* private mode */ }
    this.ready = false; this.pin = null; this.selected = null;
    this.dimDef = DIMENSIONS[0];
  }

  async start() {
    try {
      await this.engine.start();
    } catch (e) {
      $('boot').innerHTML = `<p>Couldn't start the world generator: ${String(e.message || e)}</p><p class="fine">This site needs WebAssembly and Web Workers (any current browser).</p>`;
      throw e;
    }
    this.meta = await this.engine.run('meta', {});
    this.biomeById = new Map(this.meta.biomes.map(b => [b.id, b]));
    this.colorById = new Map(this.meta.biomes.map(b => [b.id, [(b.color >> 16) & 255, (b.color >> 8) & 255, b.color & 255]]));
    this.mc118 = (this.meta.versions.find(v => v.name === '1.18' || v.name.startsWith('1.18')) || { mc: 22 }).mc;
    this.mcNewest = this.meta.newest;
    this.state.mc = this.mcNewest;

    this.map = new Map2D($('mapCanvas'), this);
    this._readHash();
    this._bindTopbar();
    this._bindStage();
    this.finder = initFinder(this);
    this.sandbox = initSandbox(this);
    initMobile(this);
    this._renderAbout();
    this.applyWorld({ keepView: true });
    this.ready = true; this.map.invalidate();
    $('boot').classList.add('gone'); setTimeout(() => $('boot').remove(), 400);
    if (this.state.mode === '3d') this.setMode('3d');
  }

  // ---------- generation params ----------
  get bedrock() { return this.state.edition === 'bedrock'; }
  genParams() { const s = this.state; return { mc: s.mc, seed: s.seed, dim: s.dim, large: this.bedrock ? 0 : s.large, bedrock: this.bedrock }; }
  get worldKey() { const s = this.state; return `${s.mc}|${s.seed}|${s.dim}|${this.bedrock ? 0 : s.large}|${this.bedrock ? 1 : 0}|${s.y}`; }
  structAvailable(def) { return (this.meta.avail[this.bedrock ? 1 : 0][this.state.mc] || []).includes(def.t); }
  structuresAllowed() { return true; }
  biomeColor(id) { return this.colorById.get(id) || [30, 30, 30]; }
  prettyBiomeName(id) { return id == null || id === 255 ? '' : prettyBiome(this.biomeName(id)); }
  biomeName(id) { const b = this.biomeById.get(id); if (!b) return id == null ? '—' : `Biome ${id}`; return this.state.mc < 16 && this.meta.legacy[id] ? this.meta.legacy[id] : b.name; }
  versionsFor(edition) { return this.meta.versions.filter(v => edition !== 'bedrock' || v.mc >= this.mc118); }
  dimsFor() { const mc = this.state.mc; return DIMENSIONS.filter(d => d.id === 0 || d.id === -1 || mc >= 3); }

  /** Re-apply world settings (seed/version/edition/dim) and refresh everything. */
  applyWorld(opts = {}) {
    const s = this.state;
    const vers = this.versionsFor(s.edition);
    if (!vers.find(v => v.mc === s.mc)) s.mc = vers[vers.length - 1].mc;
    if (!this.dimsFor().find(d => d.id === s.dim)) s.dim = 0;
    this.dimDef = DIMENSIONS.find(d => d.id === s.dim);
    $('seedInput').value = s.seedText ?? s.seed;
    this._renderVersionSel(); this._renderDimSeg(); this._renderEdition();
    this.map.highlight = null; this.selected = null; this.hidePopup();
    this.map.invalidate();
    this.renderLegend();
    this._updateBanner();
    this._syncHash();
    if (s.mode === '3d') this.setMode('3d');
    this.finder?.onWorldChange(); this.sandbox?.onWorldChange();
    this._syncYUI(); this._updateOverhead();
  }

  setSeed(seed, text) { this.state.seed = seed; this.state.seedText = text ?? seed; this.sheet?.collapse(); document.activeElement?.blur?.(); this.applyWorld(); }

  // ---------- top bar ----------
  _bindTopbar() {
    $('seedForm').addEventListener('submit', (e) => {
      e.preventDefault();
      const txt = $('seedInput').value; let seed = parseSeed(txt);
      if (seed == null) { seed = randomSeed(this.state.edition); this.setSeed(seed); return; }
      this.setSeed(seed, txt.trim());
    });
    $('randomSeed').onclick = () => this.setSeed(randomSeed(this.state.edition));
    $('editionSeg').addEventListener('click', (e) => {
      const b = e.target.closest('button'); if (!b) return;
      this.state.edition = b.dataset.ed; this.applyWorld();
    });
    $('versionSel').onchange = (e) => { this.state.mc = +e.target.value; this.applyWorld(); };
    $('modeSeg').addEventListener('click', (e) => { const b = e.target.closest('button'); if (b) this.setMode(b.dataset.mode); });
    $('style3dSeg').addEventListener('click', (e) => { const b = e.target.closest('button'); if (!b) return; this.state.style3d = b.dataset.s; this.setMode('3d'); });
    $('gotoBar').addEventListener('submit', (e) => { e.preventDefault(); this.gotoCoords($('gotoInput').value); });
    $('shareBtn').onclick = async () => { this._syncHash(true); try { await navigator.clipboard.writeText(location.href); this.flash('Link copied'); } catch { this.flash('Copy the address bar to share'); } };
    document.querySelectorAll('.tabs button').forEach(b => b.onclick = () => {
      document.querySelectorAll('.tabs button').forEach(x => x.classList.toggle('on', x === b));
      document.querySelectorAll('.tab-panel').forEach(p => p.classList.toggle('on', p.dataset.panel === b.dataset.tab));
      this.map.invalidate();
    });
    const tb = document.querySelector('.topbar');
    new ResizeObserver(() => document.documentElement.style.setProperty('--topbar-h', tb.offsetHeight + 'px')).observe(tb);
  }
  _renderEdition() { document.querySelectorAll('#editionSeg button').forEach(b => b.classList.toggle('on', b.dataset.ed === this.state.edition)); }
  _renderVersionSel() {
    const sel = $('versionSel'); sel.innerHTML = '';
    const vers = this.versionsFor(this.state.edition).slice().reverse();
    for (const v of vers) {
      let label = prettyVersion(v.name);
      if (this.bedrock && /WD|latest/.test(label)) label = '1.21.50+ (latest)';
      sel.append(el('option', { value: v.mc }, (this.bedrock ? 'Bedrock ' : 'Java ') + label));
    }
    sel.value = this.state.mc;
  }
  _renderDimSeg() {
    const seg = $('dimSeg'); seg.innerHTML = '';
    for (const d of DIMENSIONS) {
      const ok = this.dimsFor().includes(d);
      const b = el('button', { class: d.id === this.state.dim ? 'on' : '', disabled: !ok, title: ok ? d.name : `${d.name} isn't in this version` }, d.name);
      b.onclick = () => { this.state.dim = d.id; this.applyWorld(); };
      seg.append(b);
    }
  }
  /** Jump to typed coordinates: "X Z", "X Y Z", "X, Z" or a pasted "/tp @s X Y Z" (~ means "here"). */
  gotoCoords(text) {
    const bar = $('gotoBar');
    const cur = this.state.mode === '3d' && this.state.style3d === 'game' && this.game?.active ? this.game.camera.position : { x: this.map.cx, y: null, z: this.map.cz };
    const toks = String(text || '').replace(/^\s*\/?(tp|teleport)(?=\s|$)/i, '').replace(/@\w+(\[[^\]]*\])?/g, '').split(/[\s,;]+/).filter(Boolean);
    const vals = [];
    for (const t of toks) {
      if (/^~/.test(t)) { vals.push({ rel: true, v: t.length > 1 ? parseFloat(t.slice(1)) : 0 }); continue; }
      const n = Number(t);
      if (Number.isFinite(n)) vals.push({ rel: false, v: n });
    }
    if (vals.length < 2 || vals.some(v => Number.isNaN(v.v))) {
      bar.classList.add('bad'); setTimeout(() => bar.classList.remove('bad'), 900);
      this.flash('Type X Z, or X Y Z');
      return;
    }
    const [vx, vy, vz] = vals.length >= 3 ? vals.slice(-3) : [vals[0], null, vals[1]];
    const res = (a, base) => Math.floor(a.rel ? (base ?? 0) + a.v : a.v);
    const x = res(vx, cur.x), z = res(vz, cur.z), y = vy ? res(vy, cur.y ?? 64) : null;
    this.pin = [x, z];
    this.hidePopup();
    if (this.state.mode === '3d' && this.state.style3d === 'game' && this.game) {
      this.map.setView(x, z);
      this.game.teleport(x + 0.5, z + 0.5);
      if (y != null) { this.game.camera.position.y = y + 1.6; this.game._pendingDrop = false; }
    } else if (this.state.mode === '3d') {
      this.map.setView(x, z); this.build3D(false);
    } else {
      this.map.setView(x, z, Math.min(this.map.lv, 0));
    }
    $('gotoInput').blur();
    this.flash(`Went to ${x}${y != null ? ' ' + y : ''} ${z}`);
  }

  /** Zoomed past the closest map level: fly into the game-style 3D world right there. */
  enter3DAt(x, z) {
    this.map.setView(x, z);
    this.state.style3d = 'game'; this._birds = true;
    this.setMode('3d');
  }
  exitGameToMap() {
    const p = this.game?.camera.position;
    if (p) this.map.setView(Math.round(p.x), Math.round(p.z), Math.min(this.map.lv, -2));
    this.setMode('2d');
  }
  setMode(mode) {
    if (mode === '2d' && this.state.mode === '3d' && this.state.style3d === 'game' && this.game?.active) {
      const p = this.game.camera.position; this.map.setView(Math.round(p.x), Math.round(p.z));
    }
    this.state.mode = mode;
    document.body.classList.toggle('mode3d', mode === '3d');
    document.querySelectorAll('#modeSeg button').forEach(b => b.classList.toggle('on', b.dataset.mode === mode));
    $('view2d').classList.toggle('hidden', mode !== '2d'); $('view3d').classList.toggle('hidden', mode !== '3d');
    const relief = mode === '3d' && this.state.style3d === 'relief';
    $('panel3d').classList.toggle('hidden', !relief); $('zoomBtns').classList.toggle('hidden', mode !== '2d');
    $('scalebar').classList.toggle('hidden', mode !== '2d'); $('coords').classList.toggle('hidden', mode === '3d' && !relief);
    $('style3dSeg').classList.toggle('hidden', mode !== '3d');
    document.querySelectorAll('#style3dSeg button').forEach(b => b.classList.toggle('on', b.dataset.s === this.state.style3d));
    this.hidePopup(); $('tooltip').classList.add('hidden');
    this.map.visible = mode === '2d'; this.map.invalidate();
    if (mode === '3d' && !relief) {
      this.view3d?.setActive(false); this.view3d?.renderer.domElement.classList.add('hidden');
      this._ensureGame().then(async (g) => {
        g.renderer.domElement.classList.remove('hidden'); g.setActive(true);
        const birds = this._birds; this._birds = false;
        const ok = await g.enter(this.map.cx, this.map.cz, { birds });
        if (!ok && this.state.mode === '3d') { this.flash('Couldn\'t load Minecraft\'s data (offline?). Showing the relief view.'); this.state.style3d = 'relief'; this.setMode('3d'); }
      });
    } else if (relief) {
      this.game?.setActive(false); this.game?.renderer.domElement.classList.add('hidden');
      this._ensure3D().then(() => { this.view3d.renderer.domElement.classList.remove('hidden'); this.view3d.setActive(true); if (!this.view3d.patches?.length || this._3dKey !== this.worldKey) this.build3D(false); });
    } else { this.view3d?.setActive(false); this.game?.setActive(false); }
    $('ylevel').classList.toggle('hidden', mode !== '2d');
    this._syncHash();
    this._updateOverhead();
  }

  // ---------- zooming into 3D: the map turns into the real terrain seen from above ----------
  _updateOverhead() {
    const s = this.state, m = this.map;
    if (!m || !this.ready || !m.W) return;
    const T0 = 320, FULL = 230, PREP = 1100;
    const w = m.viewBlocks, allowed = s.terrain3d && s.mode === '2d';
    const mt = $('meter3d');
    if (allowed && w > T0) {
      mt.classList.remove('hidden');
      $('meter3dT').textContent = `3D in ${Math.round(w - T0).toLocaleString()} blocks`;
      $('meter3dB').style.width = (100 * Math.max(0.02, Math.min(1, Math.log(130000 / w) / Math.log(130000 / T0)))) + '%';
    } else mt.classList.add('hidden');
    if (!allowed || w > PREP) { this._setOverhead(false); return; }
    if (!this.game) { if (!this._ohGame) { this._ohGame = true; this._ensureGame().then(() => { this._ohGame = false; this._updateOverhead(); }); } return; }
    if (!this.game.ready) {
      if (!this._ohInit) {
        this._ohInit = true; this.set3DNote('Getting 3D ready… the map keeps working meanwhile');
        this.game.init().then(ok => {
          this._ohInit = false; this.set3DNote('');
          if (!ok) { s.terrain3d = false; this.flash("Couldn't load Minecraft's data for 3D (offline?)"); this.renderLegend(); return; }
          this._updateOverhead();
        });
      }
      return;
    }
    this.game.syncWorld();
    if (w <= T0) {
      this._setOverhead(true);
      this.game.setOverheadOpacity(Math.max(0, Math.min(1, (T0 - w) / (T0 - FULL))));
      if (this.game.cutY !== this._yCut()) this.game.setCut(this._yCut());
    } else this._setOverhead(false);
  }
  _setOverhead(on) {
    if (!this.game) return;
    if (on) this.game.setOverhead($('view2d'), this.map.cv); else this.game.setOverhead(null);
    if (this.overhead3D !== on) { this.overhead3D = on; this.map.invalidate(); }
    $('compass').classList.toggle('hidden', !on);
  }
  set3DNote(t) { const s = $('status'); if (t) { s.textContent = t; this._note = t; } else if (s.textContent === this._note) s.textContent = ''; }

  // ---------- Y level: slices the 3D terrain and picks the biome layer ----------
  _yCut() { const v = +$('yRange').value; return v >= 320 ? null : v; }
  _syncYUI() {
    const r = $('yRange'), s = this.state; if (!r) return;
    const [lo, hi] = s.dim === -1 ? [0, 128] : s.dim === 1 ? [0, 256] : [-64, 320];
    r.min = lo; r.max = 320;
    if (+r.value < lo) r.value = 320;
    this._showY();
  }
  _showY() {
    const c = this._yCut();
    $('yVal').textContent = c == null ? 'Top' : String(c);
    $('yPill').classList.toggle('hidden', c == null || this.state.mode !== '2d');
    if (c != null) $('yPillT').textContent = `You're at Y ${c}`;
  }
  _applyY() {
    const s = this.state, c = this._yCut();
    this._showY();
    // the 2D map shows biomes at this height (cave biomes underground) where the version has them
    if (s.dim === 0 && s.mc >= this.mc118) {
      const y = c == null ? 63 : Math.min(63, Math.round(c / 4) * 4);
      if (y !== s.y) { s.y = y; this.map.invalidate(); this._syncHash(); }
    }
    if (this.game && this.overhead3D) this.game.setCut(c);
  }

  /** Save the current view as a picture (map, 3D layer and icons). */
  screenshot() {
    const m = this.map, c = document.createElement('canvas');
    c.width = m.cv.width; c.height = m.cv.height;
    const x = c.getContext('2d');
    x.drawImage(m.cv, 0, 0);
    if (this.overhead3D && this.game) {
      const g = this.game; g.renderer.render(g.scene, g.camera);
      x.globalAlpha = +g.canvas.style.opacity || 1; x.drawImage(g.canvas, 0, 0, c.width, c.height); x.globalAlpha = 1;
    }
    x.drawImage(m.ov, 0, 0);
    x.setTransform(m.dpr, 0, 0, m.dpr, 0, 0);
    const s = this.state, label = `Seed ${s.seedText ?? s.seed} · X ${Math.round(m.cx)} · Z ${Math.round(m.cz)}`;
    x.font = '600 13px system-ui, sans-serif'; x.textBaseline = 'bottom';
    const tw = x.measureText(label).width;
    x.fillStyle = 'rgba(10,15,20,.75)'; x.fillRect(8, m.H - 30, tw + 16, 22);
    x.fillStyle = '#fff'; x.fillText(label, 16, m.H - 12);
    c.toBlob(b => {
      if (!b) return;
      const a = document.createElement('a'); a.href = URL.createObjectURL(b);
      a.download = `seedscape-${s.seedText ?? s.seed}-${Math.round(m.cx)}_${Math.round(m.cz)}.png`;
      a.click(); setTimeout(() => URL.revokeObjectURL(a.href), 4000);
    }, 'image/png');
  }
  onHiddenStructures(names) {
    const n = $('zoomNote');
    const t = !names.length ? '' : names.length <= 2 ? `Zoom in to see ${names.join(' and ')}` : `Zoom in to see ${names.slice(0, 2).join(', ')} and ${names.length - 2} more`;
    if (n.textContent !== t) { n.textContent = t; n.classList.toggle('hidden', !t); }
  }

  // ---------- 3D ----------
  _ensureGame() {
    if (!this._gameP) this._gameP = (async () => {
      $('status').textContent = 'Loading 3D engine…';
      const { Game3D } = await import('./game3d.js');
      this.game = new Game3D($('view3d'), this);
      $('status').textContent = '';
      return this.game;
    })();
    return this._gameP;
  }
  _ensure3D() { return this._reliefP || (this._reliefP = this._makeRelief()); }
  async _makeRelief() {
    $('status').textContent = 'Loading 3D engine…';
    const { View3D } = await import('./view3d.js');
    this.view3d = new View3D($('view3d'), this);
    const upd = () => { $('t3ExagV').textContent = (+$('t3Exag').value).toFixed(1); };
    $('t3Exag').oninput = upd; upd();
    $('t3Exag').onchange = () => this.build3D(true);
    for (const id of ['t3Water', 't3Detail', 't3Flat', 't3Blocks']) $(id).onchange = () => this.build3D(true);
    $('t3Area').onchange = () => this.build3D(false);
    $('t3Rebuild').onclick = () => this.build3D(false);
    $('status').textContent = '';
  }
  build3D(keepCamera) {
    if (!this.view3d) return;
    const opts = { step4: +$('t3Area').value, exag: +$('t3Exag').value, water: $('t3Water').checked, detail: $('t3Detail').checked, flat: $('t3Flat').checked, blocks: $('t3Blocks').checked, keepCamera };
    this._3dKey = this.worldKey;
    const notes = { 0: 'Surface heights come from the generator\'s terrain-shape estimate (no caves or overhangs).', '-1': 'The Nether has no open surface, so this terrain is illustrative. Biomes and structures are real.', 1: 'End island heights come from the real End noise.' };
    $('t3Note').textContent = notes[this.state.dim] + (opts.detail && this.state.dim !== -1 ? ' "Surface detail" adds cosmetic noise.' : '');
    this.view3d.build(this.map.cx, this.map.cz, opts);
  }
  set3DStatus(t) { $('status').textContent = t; }

  // ---------- stage / hover / popup ----------
  _bindStage() {
    $('zoomIn').onclick = () => this.map.zoomAt(this.map.W / 2, this.map.H / 2, -1);
    $('zoomOut').onclick = () => this.map.zoomAt(this.map.W / 2, this.map.H / 2, 1);
    $('zoomHome').onclick = () => { this.map.setView(0, 0, 1); this.hidePopup(); };
    $('shotBtn').onclick = () => this.screenshot();
    $('fullBtn').onclick = () => { if (document.fullscreenElement) document.exitFullscreen?.(); else document.documentElement.requestFullscreen?.().catch(() => {}); };
    $('compass').onclick = () => this.flash('North is always up on the map');
    const yr = $('yRange');
    yr.oninput = () => this._showY();
    yr.onchange = () => this._applyY();
    $('ySurface').onclick = () => { yr.value = 320; this._applyY(); };
    window.addEventListener('keydown', (e) => {
      if (e.target.closest('input, select, textarea') || this.state.mode !== '2d') return;
      const step = 120 * this.map.bpp;
      const k = e.key;
      if (k === '+' || k === '=') this.map.zoomAt(this.map.W / 2, this.map.H / 2, -0.5);
      else if (k === '-' || k === '_') this.map.zoomAt(this.map.W / 2, this.map.H / 2, 0.5);
      else if (k === 'ArrowLeft') this.map.setView(this.map.cx - step, this.map.cz);
      else if (k === 'ArrowRight') this.map.setView(this.map.cx + step, this.map.cz);
      else if (k === 'ArrowUp') this.map.setView(this.map.cx, this.map.cz - step);
      else if (k === 'ArrowDown') this.map.setView(this.map.cx, this.map.cz + step);
      else if (k === 'Escape') this.hidePopup();
      else if (k === 'Enter') this.onClick(this.map.pick(this.map.W / 2, this.map.H / 2));
      else return;
      e.preventDefault();
    });
    window.addEventListener('hashchange', () => { if (this._ownHash !== location.hash) { this._readHash(); this.applyWorld({ keepView: true }); this.setMode(this.state.mode); } });
  }

  onViewChange() {
    clearTimeout(this._vt); this._vt = setTimeout(() => this._syncHash(), 400);
    this._updateOverhead();
    if (this.selected) this._placePopup();
    clearTimeout(this._bt); this._bt = setTimeout(() => this._renderBiomesInView(), 250);
  }
  onTilesChanged() { clearTimeout(this._bt); this._bt = setTimeout(() => this._renderBiomesInView(), 250); }
  onWorldPoints(r) { this._renderWorldInfo(r); }

  _coordText(x, z, y) {
    const s = this.state, conv = s.dim === 0 ? ` · Nether ${Math.floor(x / 8)}, ${Math.floor(z / 8)}` : s.dim === -1 ? ` · Overworld ${x * 8}, ${z * 8}` : '';
    return `X ${x}${y != null ? ` · Y ${y}` : ''} · Z ${z}${conv}`;
  }
  onHover(p) {
    const tt = $('tooltip');
    if (!p) { tt.classList.add('hidden'); return; }
    const gy = this.overhead3D ? this.game?.surfaceAt(p.wx, p.wz) : null;
    $('coords').textContent = this._coordText(p.wx, p.wz, gy != null ? gy + 1 : null);
    if (p.marker) {
      const m = p.marker, zombie = m.extra && m.def.key === 'village' ? ' (zombie)' : '';
      tt.innerHTML = `<b>${m.def.name}${zombie}</b><div class="m">${m.x}, ${m.z}</div>`;
    } else if (p.biome != null && p.biome !== 255) {
      tt.innerHTML = `<b>${prettyBiome(this.biomeName(p.biome))}</b><div class="m">${p.wx}, ${p.wz}</div>`;
    } else { tt.classList.add('hidden'); return; }
    tt.style.left = p.sx + 'px'; tt.style.top = p.sy + 'px'; tt.classList.remove('hidden');
  }
  on3DHover(p) {
    if (!p) { $('tooltip').classList.add('hidden'); return; }
    $('coords').textContent = this._coordText(p.wx, p.wz, p.y);
    $('tooltip').classList.add('hidden');
  }
  onClick(p) {
    if (!p) return;
    this.selected = p; this.sheet?.collapse(); this._placePopup(true); this.map.invalidate();
  }
  hidePopup() { this.selected = null; $('popup').classList.add('hidden'); this.map?.invalidate(); }
  _placePopup(rebuild) {
    const p = this.selected, pop = $('popup'); if (!p) return;
    const x = p.marker ? p.marker.x : p.wx, z = p.marker ? p.marker.z : p.wz;
    if (rebuild) {
      const m = p.marker, s = this.state;
      const title = m ? m.def.name + (m.extra && m.def.key === 'village' ? ' (zombie village)' : '') : prettyBiome(this.biomeName(p.biome));
      const conf = m && this.bedrock && BEDROCK_CONFIDENCE[m.def.key];
      const wp = this.map.worldPts.get(this.worldKey);
      const spawn = wp && wp.spawn;
      const rows = [['Block', `${x}, ${z}`], ['Chunk', `${Math.floor(x / 16)}, ${Math.floor(z / 16)}`]];
      if (s.dim === 0) rows.push(['Nether', `${Math.floor(x / 8)}, ${Math.floor(z / 8)}`]);
      if (s.dim === -1) rows.push(['Overworld', `${x * 8}, ${z * 8}`]);
      if (spawn && s.dim === 0) rows.push(['From spawn', `${Math.round(Math.hypot(x - spawn[0], z - spawn[1]))} blocks`]);
      if (m && !m.point) rows.push(['Biome', prettyBiome(this.biomeName(this.map.biomeAt(x, z)))]);
      const tp = `/tp @s ${x} ~ ${z}`;
      pop.innerHTML = '';
      const ic = el('canvas', { width: 44, height: 44, style: 'width:22px;height:22px' });
      if (m) { const c = ic.getContext('2d'); c.scale(2, 2); drawIcon(c, m.def, 11, 11, 18); }
      pop.append(
        el('button', { class: 'close', onclick: () => this.hidePopup(), 'aria-label': 'Close' }, '×'),
        el('h4', {}, m ? ic : el('span', { class: 'sw', style: `background:rgb(${this.biomeColor(p.biome).join(',')})` }), title),
        el('div', { class: 'kv' }, rows.flatMap(([k, v]) => [el('span', {}, k), el('b', {}, v)])),
        conf ? el('p', { class: 'fine' }, el('span', { class: 'badge ' + conf }, conf), ' ', CONFIDENCE_TEXT[conf]) : null,
        el('div', { class: 'acts' },
          el('button', { class: 'btn', onclick: () => this.copy(tp) }, 'Copy /tp'),
          el('button', { class: 'btn', onclick: () => this.copy(`${x} ${z}`) }, 'Copy X Z'),
          el('button', { class: 'btn', onclick: () => { this.map.setView(x, z, Math.min(this.map.lv, 0)); } }, 'Zoom here'),
          el('button', { class: 'btn', onclick: () => { this.map.setView(x, z); this.setMode('3d'); } }, 'View in 3D')),
      );
      pop.classList.remove('hidden');
    }
    const [sx, sy] = this.map.toScreen(x + (p.marker ? 8 : 0), z + (p.marker ? 8 : 0));
    const w = pop.offsetWidth, h = pop.offsetHeight;
    pop.style.left = Math.max(8, Math.min(this.map.W - w - 8, sx + 14)) + 'px';
    pop.style.top = Math.max(8, Math.min(this.map.H - h - 8, sy - h / 2)) + 'px';
  }
  async copy(t) { try { await navigator.clipboard.writeText(t); this.flash('Copied ' + t); } catch { this.flash(t); } }
  flash(msg) { const s = $('status'); s.textContent = msg; clearTimeout(this._ft); this._ft = setTimeout(() => { if (s.textContent === msg) s.textContent = ''; }, 2200); }

  drawScaleBar(bpp) {
    const target = 110 * bpp; const p = Math.pow(10, Math.floor(Math.log10(target)));
    const nice = [1, 2, 5, 10].map(m => m * p).reverse().find(v => v <= target) || p;
    const sb = $('scalebar'); sb.querySelector('span').style.width = (nice / bpp) + 'px';
    sb.querySelector('em').textContent = nice >= 1000 ? `${nice / 1000} km` : `${nice} blocks`;
  }

  // ---------- legend ----------
  renderLegend() {
    const P = $('legendPanel'), s = this.state; P.innerHTML = '';
    const ed = this.bedrock ? 1 : 0;
    // goto
    const gx = el('input', { class: 'num', type: 'number', placeholder: 'X' }), gz = el('input', { class: 'num', type: 'number', placeholder: 'Z' });
    const go = () => { if (gx.value === '' || gz.value === '') return; const x = +gx.value, z = +gz.value; this.pin = [x, z]; this.map.setView(x, z, Math.min(this.map.lv, 1)); if (s.mode === '3d') this.build3D(false); };
    gx.onkeydown = gz.onkeydown = (e) => { if (e.key === 'Enter') go(); };
    P.append(el('h3', {}, 'Go to'), el('div', { class: 'inline' }, gx, gz, el('button', { class: 'btn', onclick: go }, 'Go'), el('button', { class: 'btn', onclick: () => { this.pin = null; this.map.invalidate(); } }, 'Clear pin')));
    this.worldInfoEl = el('div', { class: 'fine', style: 'margin-top:6px' }); P.append(this.worldInfoEl);
    const wp = this.map.worldPts.get(this.worldKey); if (wp && wp !== 'loading') this._renderWorldInfo(wp);

    if (this.bedrock) P.append(el('div', { class: 'note', html: `<b>Bedrock mode.</b> Overworld biomes and terrain use the same generator as Java 1.18+. Structure positions use Bedrock's own placement. The badge on each structure says how sure that position is (hover it for details). Spawn, strongholds and slime chunks aren't shown for Bedrock because they can't be predicted reliably yet.` }));

    // structures
    const defs = STRUCTURES.filter(d => d.dim === s.dim);
    const h = el('h3', {}, 'Structures', el('span', { class: 'links' }, el('button', { onclick: () => { defs.forEach(d => s.structs[d.key] = true); this.renderLegend(); this.map.invalidate(); this._refresh3DMarkers(); } }, 'all'), el('button', { onclick: () => { defs.forEach(d => s.structs[d.key] = false); this.renderLegend(); this.map.invalidate(); this._refresh3DMarkers(); } }, 'none')));
    P.append(h);
    this.countEls = {};
    let any = false;
    for (const d of defs) {
      const avail = this.structAvailable(d);
      if (!avail) continue; any = true;
      const cb = el('input', { type: 'checkbox' }); cb.checked = !!s.structs[d.key];
      cb.onchange = () => { s.structs[d.key] = cb.checked; this.map.invalidate(); this._refresh3DMarkers(); };
      const ct = el('span', { class: 'ct' }); this.countEls[d.key] = ct;
      const conf = this.bedrock ? BEDROCK_CONFIDENCE[d.key] : null;
      P.append(el('label', { class: 'lrow', title: conf ? CONFIDENCE_TEXT[conf] : '' }, cb, iconCanvas(d), el('span', { class: 'nm' }, d.name), conf ? el('span', { class: 'badge ' + conf }, conf) : null, ct));
    }
    if (!any) P.append(el('p', { class: 'fine' }, 'No structures in this dimension for this version.'));
    const notIn = defs.filter(d => !this.structAvailable(d));
    if (notIn.length) P.append(el('p', { class: 'fine' }, `Not in this ${this.bedrock ? 'Bedrock' : 'Java'} version: ${notIn.map(d => d.name).join(', ')}.`));

    // world points
    const pts = WORLD_POINTS.filter(p => p.dim === s.dim && !this.bedrock && s.mc >= (p.minMc || 0));
    if (pts.length) {
      P.append(el('h3', {}, 'Landmarks'));
      for (const p of pts) {
        const cb = el('input', { type: 'checkbox' }); cb.checked = !!s.points[p.key];
        cb.onchange = () => { s.points[p.key] = cb.checked; this.map.invalidate(); this._refresh3DMarkers(); };
        const ct = el('span', { class: 'ct' }); this.countEls[p.key] = ct;
        P.append(el('label', { class: 'lrow' }, cb, iconCanvas(p), el('span', { class: 'nm' }, p.name), ct));
      }
    }

    // overlays + layer
    P.append(el('h3', {}, 'Layers'));
    for (const o of OVERLAYS) {
      if (o.dim != null && o.dim !== s.dim) continue;
      if (o.key === 'slime' && this.bedrock) continue;
      if (o.key === 'shade' && s.dim === -1) continue;
      const cb = el('input', { type: 'checkbox' });
      const top = DISPLAY_KEYS.includes(o.key);
      cb.checked = top ? !!s[o.key] : !!s.overlays[o.key];
      cb.onchange = () => {
        if (top) {
          s[o.key] = cb.checked;
          try { localStorage.setItem('seedscape-display', JSON.stringify(Object.fromEntries(DISPLAY_KEYS.map(k => [k, s[k]])))); } catch { /* ignore */ }
          if (o.key === 'terrain3d') this._updateOverhead();
        } else s.overlays[o.key] = cb.checked;
        this.map.invalidate();
      };
      const hint = o.maxBpp ? el('span', { class: 'ct' }, 'zoom in') : null;
      P.append(el('label', { class: 'lrow' }, cb, el('span', { class: 'sw', style: `background:${o.color}` }), el('span', { class: 'nm' }, o.name), hint));
    }
    if (!this.bedrock && s.dim === 0 && s.mc >= 3) {
      const cb = el('input', { type: 'checkbox' }); cb.checked = !!s.large;
      cb.onchange = () => { s.large = cb.checked ? 1 : 0; this.applyWorld(); };
      P.append(el('label', { class: 'lrow' }, cb, el('span', { class: 'sw', style: 'background:#6a8f4e' }), el('span', { class: 'nm' }, 'Large Biomes world')));
    }

    // biomes in view
    P.append(el('h3', {}, 'Biomes in view', el('span', { class: 'links' }, el('button', { onclick: () => { this.map.highlight = null; this.map.invalidate(); this._renderBiomesInView(); } }, 'clear highlight'))));
    this.biomeListEl = el('div'); P.append(this.biomeListEl);
    P.append(el('p', { class: 'fine' }, 'Click a biome to highlight it on the map.'));
    this._renderBiomesInView();
  }
  _renderWorldInfo(r) {
    if (!this.worldInfoEl) return;
    const bits = [];
    if (r.spawn) bits.push(`Spawn ${r.spawn[0]}, ${r.spawn[1]}`);
    if (r.strongholds?.length) { const n = r.strongholds[0]; bits.push(`Nearest stronghold ${n[0]}, ${n[1]}`); }
    this.worldInfoEl.textContent = bits.join(' · ');
  }
  _refresh3DMarkers() {
    if (this.state.mode !== '3d') return;
    if (this.state.style3d === 'relief') { if (this.view3d) this.build3D(true); }
    else if (this.game) this.game._markersAt = null;
  }
  onCounts(counts) {
    if (!this.countEls) return;
    for (const [k, e] of Object.entries(this.countEls)) {
      const v = counts[k];
      e.textContent = v === null ? 'zoom in' : v == null ? '' : String(v);
    }
  }
  _renderBiomesInView() {
    if (!this.biomeListEl || !this.map) return;
    const L = this.map.tileLevel(), ids = new Map();
    for (const [tx, tz] of this.map.visibleTiles(L, 0)) {
      const t = this.map.tiles.get(this.map.tileKey(L, tx, tz));
      if (t) for (const id of t.biomes) ids.set(id, (ids.get(id) || 0) + 1);
    }
    const list = [...ids.keys()].filter(id => id >= 0 && id < 255).sort((a, b) => this.biomeName(a).localeCompare(this.biomeName(b)));
    const key = list.join(',') + '|' + this.map.highlight;
    if (key === this._lastBiomeKey) return; this._lastBiomeKey = key;
    this.biomeListEl.innerHTML = '';
    for (const id of list) {
      const row = el('div', { class: 'lrow biome-row' + (this.map.highlight === id ? ' sel' : '') }, el('span', { class: 'sw', style: `background:rgb(${this.biomeColor(id).join(',')})` }), el('span', { class: 'nm' }, prettyBiome(this.biomeName(id))));
      row.onclick = () => { this.map.highlight = this.map.highlight === id ? null : id; this.map.invalidate(); this._lastBiomeKey = null; this._renderBiomesInView(); };
      this.biomeListEl.append(row);
    }
    if (!list.length) this.biomeListEl.append(el('p', { class: 'fine' }, 'Loading…'));
  }

  _updateBanner() {
    const s = this.state, b = $('banner'); let msg = '';
    if (this.bedrock && s.dim !== 0) msg = 'Bedrock Nether/End biomes are modelled from the low 32 bits of the seed. That matches current research but hasn\'t been confirmed in-game.';
    else if (!this.bedrock && s.mc < 3 && s.dim !== 0) msg = 'This Beta version has no dimension variety: the map shows a single biome.';
    b.textContent = msg; b.classList.toggle('hidden', !msg);
  }

  // ---------- URL hash ----------
  _readHash() {
    const h = new URLSearchParams(location.hash.slice(1)), s = this.state;
    if (h.has('seed')) { const v = parseSeed(h.get('seed')); if (v != null) { s.seed = v; s.seedText = h.get('seed'); } }
    else { s.seed = randomSeed('java'); s.seedText = s.seed; }
    s.edition = h.get('e') === 'bedrock' ? 'bedrock' : 'java';
    if (h.has('v')) { const v = this.meta.versions.find(x => x.name === h.get('v')); if (v) s.mc = v.mc; }
    if (h.has('d')) s.dim = +h.get('d') || 0;
    if (h.has('large')) s.large = +h.get('large') ? 1 : 0;
    if (h.has('y')) s.y = +h.get('y');
    s.mode = h.get('m') === '3d' ? '3d' : '2d';
    s.style3d = h.get('s3') === 'relief' ? 'relief' : 'game';
    const x = +h.get('x') || 0, z = +h.get('z') || 0, zoom = h.has('zoom') ? +h.get('zoom') : 1;
    this.map.setView(x, z, zoom);
  }
  _syncHash(force) {
    if (!this.map || !this.meta) return;
    const s = this.state, v = this.meta.versions.find(x => x.mc === s.mc);
    const h = new URLSearchParams({ seed: s.seedText ?? s.seed, v: v ? v.name : '', e: s.edition, d: s.dim, x: Math.round(this.map.cx), z: Math.round(this.map.cz), zoom: this.map.lv.toFixed(2) });
    if (s.large && !this.bedrock) h.set('large', 1);
    if (s.y !== 63) h.set('y', s.y);
    if (s.mode === '3d') h.set('m', '3d');
    if (s.style3d === 'relief') h.set('s3', 'relief');
    const nh = '#' + h.toString();
    if (nh !== location.hash || force) { this._ownHash = nh; history.replaceState(null, '', nh); }
  }

  _renderAbout() {
    $('aboutPanel').innerHTML = `<div class="about">
      <p>Seedscape shows the world a Minecraft seed will generate, right in your browser. Nothing is uploaded.</p>
      <h4>Accuracy</h4>
      <p><b>Java:</b> biomes, structures, strongholds, spawn and slime chunks come from Seedscape's Rust port of <a href="https://github.com/Cubitect/cubiomes" target="_blank" rel="noopener">cubiomes</a>, a faithful re-implementation of Java world generation, compiled to WebAssembly and checked call-for-call against the original. It covers Beta 1.7 through 1.21.4. Later versions use the newest generator, which still matches as long as Mojang hasn't changed world generation.</p>
      <p><b>Bedrock:</b> from 1.18 on, Bedrock overworld biomes and terrain shape match Java's for the same seed. Structure positions use Bedrock's own placement (a Mersenne Twister per region, with a per-structure salt). This site re-implements that independently. It was checked against reference coordinates: 0 mismatches in 300,000 random placements against an open-source reference, and an exact match on 9 of 9 recorded Bedrock structures. Each structure has a badge:</p>
      <p><span class="badge verified">verified</span> matches in-game or recorded coordinates · <span class="badge agreed">agreed</span> three independent tools agree on placement, but biome checks near edges may differ · <span class="badge inferred">inferred</span> one rule is inferred, not confirmed (how a nether complex picks fortress or bastion, and the End City distance rule).</p>
      <p><b>3D, Game world:</b> real terrain from Minecraft's own world generation (caves, cliffs, aquifers, surface layers), built from the game's data and textures that your browser downloads straight from Mojang. Nothing from the game is hosted here, and the files are cached on your device after the first visit. Generation runs in Seedscape's own engine, written in Rust and compiled to WebAssembly. It runs the game's 26.x noise router, aquifers and material rules (ore veins, badlands bands, steep slopes), uses the game's fuzzy biome zoom, and meshes chunks with the game's block models. Biomes come from the climate tree used by cubiomes. Terrain is from the latest Java release. Villages, pillager outposts, bastions, ancient cities, trail ruins and trial chambers are assembled from the game's own building templates, using an independent port of the game's jigsaw rules. Layouts should match Java; on Bedrock they're an approximation. Trees, plants and ores come from the game's own feature definitions (underground cave decoration isn't placed yet). Other structures show as beacons. "Cut away above Y" slices the world open, and X-ray (<kbd>X</kbd> cycles: ores and structures, structures only) turns natural ground into a faint skin so what's buried shows through. Bedrock 1.18+ terrain uses the same generator. <b>Relief:</b> a quick overview with optional cosmetic detail, smooth or as stepped blocks.</p>
      <h4>Seed finder &amp; sandbox</h4>
      <p>Seeds are tested by brute force on every CPU core. A world can't be run backwards from a sketch, so the sandbox scores random seeds against your drawing and keeps the closest matches. "Both editions" only accepts a seed if its structures land where you asked in Java <i>and</i> in Bedrock.</p>
      <h4>On phones</h4>
      <p>Drag the panel's handle up or down, or tap a tab to open it. Tap a structure or any spot for coordinates, a /tp command and a 3D view. You can add Seedscape to your home screen: it then works offline and opens full-screen. Seed searches pause when you switch apps, to save battery.</p>
      <h4>Controls</h4>
      <p>Drag to pan, scroll or pinch to zoom, double-click to zoom in (<kbd>Shift</kbd> to zoom out). A flick keeps the map gliding. Arrow keys pan, <kbd>+</kbd> / <kbd>−</kbd> zoom and <kbd>Enter</kbd> selects the centre. Zoom in close and the map turns into the real 3D terrain seen from above (the meter shows how far there is to go); the Y slider then slices it to show caves and buried structures, and lower down picks cave biomes on the map. The 3D button flies into the world. In the game-world 3D view, click to look around and use <kbd>W</kbd><kbd>A</kbd><kbd>S</kbd><kbd>D</kbd> to fly. <kbd>M</kbd> returns to the map. In the relief view, drag to orbit, right-drag to pan, scroll to zoom.</p>
      <p class="fine">Not affiliated with Mojang or Microsoft. "Minecraft" is a trademark of Mojang Synergies AB.</p></div>`;
  }
}

export function iconCanvas(def, size = 18) {
  const c = el('canvas', { width: size * 2, height: size * 2, style: `width:${size}px;height:${size}px` });
  const x = c.getContext('2d'); x.scale(2, 2); drawIcon(x, def, size / 2, size / 2, size - 2);
  return c;
}

const app = new App();
window.seedscape = app;
app.start().catch(e => console.error(e));

// offline support / installable app (skipped on localhost so development always sees fresh files)
if ('serviceWorker' in navigator && !/^(localhost|127\.0\.0\.1)$/.test(location.hostname)) {
  addEventListener('load', () => navigator.serviceWorker.register('sw.js').catch(() => {}));
  // a new version took over: reload once so the page and its workers all run the same code
  const hadController = !!navigator.serviceWorker.controller;
  let reloaded = false;
  navigator.serviceWorker.addEventListener('controllerchange', () => { if (hadController && !reloaded) { reloaded = true; location.reload(); } });
}
