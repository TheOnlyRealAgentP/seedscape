// Sandbox: paint the world you want, then search for the seed that matches it best.
import { STRUCTURES, BIOME_GROUPS, groupOfBiome } from './data.js';
import { SearchRun, fmtNum } from './searchrun.js';
import { $, el, iconCanvas } from './app.js';
import { drawIcon } from './map2d.js';

const PIN_TYPES = [5, 8, 9, 13, 24, 1, 2, 10]; // village, monument, mansion, ancient city, trial chambers, desert/jungle temple, outpost

const PRESETS = {
  island: { name: 'Island spawn', n: 12, cell: 96, paint(set) { for (let z = 0; z < 12; z++) for (let x = 0; x < 12; x++) { const d = Math.hypot(x - 5.5, z - 5.5); set(x, z, d < 2.2 ? 'plains' : d < 3.1 ? 'beach' : 'ocean'); } } },
  coast: { name: 'Village on a coast', n: 10, cell: 128, paint(set) { for (let z = 0; z < 10; z++) for (let x = 0; x < 10; x++) set(x, z, x < 4 ? 'ocean' : x === 4 ? 'beach' : 'plains'); }, pins: [{ stype: 5, gx: 6, gz: 5 }] },
  split: { name: 'Desert meets jungle', n: 10, cell: 160, paint(set) { for (let z = 0; z < 10; z++) for (let x = 0; x < 10; x++) set(x, z, x + z < 9 ? 'desert' : x + z > 10 ? 'jungle' : null); } },
  peaks: { name: 'Snowy mountains', n: 10, cell: 128, paint(set) { for (let z = 0; z < 10; z++) for (let x = 0; x < 10; x++) { const d = Math.hypot(x - 4.5, z - 4.5); set(x, z, d < 2.5 ? 'snowy' : d < 4.5 ? 'mountain' : null); } } },
};

export function initSandbox(app) {
  const P = $('sandboxPanel');
  const st = { n: 12, cell: 128, cx: 0, cz: 0, cells: [], pins: [], tool: 'plains', edition: app.state.edition, minPct: 60, showOnMap: true, run: null, results: [] };
  st.cells = new Array(st.n * st.n).fill(null);
  let canvas, painting = false;

  const groupIndex = (k) => BIOME_GROUPS.findIndex(g => g.key === k);
  function resize(n) {
    const old = st.cells, on = st.n; st.n = n; st.cells = new Array(n * n).fill(null);
    for (let z = 0; z < Math.min(n, on); z++) for (let x = 0; x < Math.min(n, on); x++) st.cells[z * n + x] = old[z * on + x];
    st.pins = st.pins.filter(p => p.gx < n && p.gz < n);
  }
  const x0 = () => st.cx - st.n * st.cell / 2, z0 = () => st.cz - st.n * st.cell / 2;

  function render() {
    P.innerHTML = '';
    P.append(el('p', {}, 'Paint the world you want around a point, drop structure pins, then let Seedscape hunt for the seed that matches best.'));
    // presets
    const pre = el('div', { class: 'chips' });
    for (const [k, p] of Object.entries(PRESETS)) { const c = el('span', { class: 'chip' }, p.name); c.onclick = () => applyPreset(k); pre.append(c); }
    pre.append(el('span', { class: 'chip', onclick: () => { st.cells.fill(null); st.pins = []; render(); } }, 'Clear'));
    P.append(el('h3', {}, 'Start from'), pre);

    // palette
    P.append(el('h3', {}, 'Brush'));
    const pal = el('div', { class: 'palette' });
    for (const g of BIOME_GROUPS) {
      const c = el('span', { class: 'chip' + (st.tool === g.key ? ' on' : '') }, el('span', { class: 'sw', style: `background:${g.color};width:11px;height:11px` }), g.name);
      c.onclick = () => { st.tool = g.key; render(); }; pal.append(c);
    }
    const er = el('span', { class: 'chip' + (st.tool === 'erase' ? ' on' : '') }, '⌫ Any biome'); er.onclick = () => { st.tool = 'erase'; render(); }; pal.append(er);
    P.append(pal);
    const pins = el('div', { class: 'chips', style: 'margin-top:6px' });
    for (const t of PIN_TYPES) {
      const d = STRUCTURES.find(s => s.t === t); if (!d || !structOK(d)) continue;
      const c = el('span', { class: 'chip' + (st.tool === 'pin:' + t ? ' on' : '') }, iconCanvas(d, 14), d.name);
      c.onclick = () => { st.tool = 'pin:' + t; render(); }; pins.append(c);
    }
    P.append(el('div', { class: 'lbl', style: 'margin-top:8px' }, 'Structure pins (click a cell; click again to remove)'), pins);

    // canvas
    canvas = el('canvas', { id: 'sketchCanvas', width: 600, height: 600 });
    P.append(el('div', { class: 'sketch-wrap' }, canvas));
    bindCanvas(); draw();

    // geometry
    const num = (v, on, w = 70) => { const i = el('input', { type: 'number', class: 'num', style: `width:${w}px`, value: v }); i.onchange = () => on(+i.value); return i; };
    const gsel = el('select', { class: 'select sm' }); for (const n of [6, 8, 10, 12, 16, 20, 24]) gsel.append(el('option', { value: n }, `${n}×${n}`)); gsel.value = st.n;
    gsel.onchange = () => { resize(+gsel.value); render(); app.map.invalidate(); };
    const csel = el('select', { class: 'select sm' }); for (const c of [32, 64, 96, 128, 160, 256, 384, 512]) csel.append(el('option', { value: c }, `${c} blocks`)); csel.value = st.cell;
    csel.onchange = () => { st.cell = +csel.value; render(); app.map.invalidate(); };
    P.append(el('div', { class: 'inline' }, el('span', { class: 'lbl' }, 'Grid'), gsel, el('span', { class: 'lbl' }, 'cell'), csel));
    P.append(el('div', { class: 'inline', style: 'margin-top:6px' }, el('span', { class: 'lbl' }, 'Centred on'), num(st.cx, v => { st.cx = v || 0; app.map.invalidate(); }), num(st.cz, v => { st.cz = v || 0; app.map.invalidate(); }),
      el('button', { class: 'btn', onclick: () => { st.cx = Math.round(app.map.cx); st.cz = Math.round(app.map.cz); render(); app.map.invalidate(); } }, '◎ map centre')));
    P.append(el('p', { class: 'fine' }, `Covers ${st.n * st.cell} × ${st.n * st.cell} blocks.`));
    const show = el('input', { type: 'checkbox' }); show.checked = st.showOnMap; show.onchange = () => { st.showOnMap = show.checked; app.map.invalidate(); };
    P.append(el('label', { class: 'lrow' }, show, el('span', { class: 'nm' }, 'Show sketch outline on the map')));

    // edition + threshold
    const seg = el('div', { class: 'seg' });
    for (const [k, label] of [['java', 'Java'], ['bedrock', 'Bedrock'], ['both', 'Both']]) { const b = el('button', { class: st.edition === k ? 'on' : '' }, label); b.onclick = () => { st.edition = k; render(); }; seg.append(b); }
    const pct = el('b', {}, st.minPct + '%');
    const rng = el('input', { type: 'range', min: 20, max: 100, step: 5, value: st.minPct }); rng.oninput = () => { st.minPct = +rng.value; pct.textContent = st.minPct + '%'; };
    P.append(el('h3', {}, 'Search'), el('div', { class: 'inline' }, el('span', { class: 'lbl' }, 'Edition'), seg),
      el('div', { class: 'field' }, el('label', {}, 'Only keep seeds matching at least ', pct, ' of painted cells'), rng));
    if (st.edition !== 'java' && app.state.mc < app.mc118) P.append(el('div', { class: 'note warn' }, 'Bedrock needs 1.18 or newer. Pick a newer version in the top bar.'));
    const running = st.run && st.run.running;
    const painted = st.cells.filter(c => c != null).length;
    const go = el('button', { class: 'btn ' + (running ? 'danger' : 'primary') + ' wide', disabled: !painted && !st.pins.length }, running ? 'Stop' : 'Find matching seeds');
    go.onclick = () => running ? stop() : start();
    P.append(go);
    st.statsEl = el('div', { class: 'stats' }); P.append(st.statsEl); showStats();
    st.resEl = el('div', { class: 'results' }); P.append(st.resEl); renderResults();
    P.append(el('p', { class: 'fine' }, 'A world can\'t be generated backwards from a drawing, so this scores real seeds against your sketch and keeps the closest matches. Pins are strict: a pinned structure must land within one cell of its spot.'));
  }

  function structOK(d) {
    const eds = st.edition === 'both' ? [0, 1] : [st.edition === 'bedrock' ? 1 : 0];
    return eds.every(e => (app.meta.avail[e][app.state.mc] || []).includes(d.t));
  }

  function applyPreset(k) {
    const p = PRESETS[k]; st.n = p.n; st.cell = p.cell; st.cells = new Array(p.n * p.n).fill(null); st.pins = [];
    p.paint((x, z, g) => st.cells[z * p.n + x] = g == null ? null : groupIndex(g));
    for (const pin of p.pins || []) st.pins.push({ ...pin });
    render(); app.map.invalidate();
  }

  function bindCanvas() {
    const cellAt = (e) => { const r = canvas.getBoundingClientRect(); const gx = Math.floor((e.clientX - r.left) / r.width * st.n), gz = Math.floor((e.clientY - r.top) / r.height * st.n); return gx >= 0 && gz >= 0 && gx < st.n && gz < st.n ? [gx, gz] : null; };
    const apply = (e, first) => {
      const c = cellAt(e); if (!c) return;
      const [gx, gz] = c;
      if (st.tool.startsWith('pin:')) {
        if (!first) return;
        const t = +st.tool.slice(4); const i = st.pins.findIndex(p => p.gx === gx && p.gz === gz && p.stype === t);
        if (i >= 0) st.pins.splice(i, 1); else st.pins.push({ stype: t, gx, gz });
      } else st.cells[gz * st.n + gx] = st.tool === 'erase' ? null : groupIndex(st.tool);
      draw(); app.map.invalidate();
    };
    canvas.onpointerdown = (e) => { painting = true; canvas.setPointerCapture(e.pointerId); apply(e, true); };
    canvas.onpointermove = (e) => { if (painting) apply(e, false); };
    canvas.onpointerup = canvas.onpointercancel = () => { painting = false; render(); };
  }
  function draw() {
    if (!canvas) return;
    const c = canvas.getContext('2d'), W = canvas.width, s = W / st.n;
    c.fillStyle = '#0b1117'; c.fillRect(0, 0, W, W);
    for (let z = 0; z < st.n; z++) for (let x = 0; x < st.n; x++) {
      const g = st.cells[z * st.n + x];
      if (g == null) { c.fillStyle = (x + z) % 2 ? '#111a23' : '#0e161e'; } else c.fillStyle = BIOME_GROUPS[g].color;
      c.fillRect(x * s, z * s, s + 0.5, s + 0.5);
    }
    c.strokeStyle = 'rgba(255,255,255,0.08)'; c.lineWidth = 1;
    for (let i = 1; i < st.n; i++) { c.beginPath(); c.moveTo(i * s, 0); c.lineTo(i * s, W); c.moveTo(0, i * s); c.lineTo(W, i * s); c.stroke(); }
    c.strokeStyle = 'rgba(255,90,90,.7)'; c.beginPath(); c.moveTo(W / 2 - 8, W / 2); c.lineTo(W / 2 + 8, W / 2); c.moveTo(W / 2, W / 2 - 8); c.lineTo(W / 2, W / 2 + 8); c.stroke();
    for (const p of st.pins) { const d = STRUCTURES.find(x => x.t === p.stype); drawIcon(c, d, (p.gx + 0.5) * s, (p.gz + 0.5) * s, Math.min(40, s * 0.8)); }
  }

  function params() {
    const mc = app.state.mc;
    const groupIds = BIOME_GROUPS.map(g => app.meta.biomes.filter(b => b.dims[mc] === 0 && groupOfBiome(b.name) === g.key).map(b => b.id));
    return {
      mc, large: st.edition === 'java' ? app.state.large : 0, edition: st.edition, bedrock: st.edition !== 'java', constraints: [],
      sketch: {
        n: st.n, cell: st.cell, x0: x0(), z0: z0(), cells: st.cells, groupIds, minScore: st.minPct / 100,
        pins: st.pins.map(p => ({ stype: p.stype, x: Math.round(x0() + (p.gx + 0.5) * st.cell), z: Math.round(z0() + (p.gz + 0.5) * st.cell), r: Math.round(st.cell * 1.1), count: 1 })),
      },
    };
  }
  function start() {
    st.results = []; st.params = params();
    st.run = new SearchRun(app, st.params, {
      maxHits: 100000,
      bar: () => st.results.length >= 15 ? st.results[14].score : 0,
      onHits: (hits) => {
        const seen = new Set(st.results.map(r => r.seed));
        for (const h of hits) if (!seen.has(h.seed)) st.results.push(h);
        st.results.sort((a, b) => b.score - a.score); st.results.length = Math.min(st.results.length, 15);
        renderResults();
      },
      onStats: (s, done) => { showStats(s); if (done) render(); },
    });
    st.run.start(); render();
  }
  function stop() { st.run?.stop(); render(); }
  function showStats(s) {
    if (!st.statsEl) return; s = s || st.run?.stats(); if (!s) return;
    const best = st.results[0] ? Math.round(st.results[0].score * 100) + '%' : '—';
    st.statsEl.innerHTML = `<span>Tested <b>${fmtNum(s.tested)}</b></span><span><b>${fmtNum(s.rate)}</b>/s</span><span>Best <b>${best}</b></span>`;
  }
  function renderResults() {
    if (!st.resEl) return; st.resEl.innerHTML = '';
    for (const h of st.results) {
      const r = el('div', { class: 'result' }, h.seed, el('span', { class: 'sc' }, Math.round(h.score * 100) + '% match'));
      r.onclick = () => {
        if (st.edition !== 'both') app.state.edition = st.edition;
        app.state.dim = 0; app.pin = null; app.setSeed(h.seed);
        const span = st.n * st.cell; app.map.setView(st.cx, st.cz, Math.log2(span * 1.3 / Math.min(app.map.W, app.map.H)));
      };
      st.resEl.append(r);
    }
  }

  // outline on the 2D map
  app.sketchOverlay = (ctx, map) => {
    if (!st.showOnMap || app.state.dim !== 0 || !document.querySelector('[data-panel="sandbox"].on')) return;
    const b = map.bpp, s = st.cell / b;
    const [ox, oz] = map.toScreen(x0(), z0());
    ctx.save(); ctx.globalAlpha = 0.35;
    for (let z = 0; z < st.n; z++) for (let x = 0; x < st.n; x++) {
      const g = st.cells[z * st.n + x]; if (g == null) continue;
      ctx.fillStyle = BIOME_GROUPS[g].color; ctx.fillRect(ox + x * s, oz + z * s, s, s);
    }
    ctx.globalAlpha = 1; ctx.strokeStyle = '#fff'; ctx.setLineDash([6, 4]); ctx.lineWidth = 1.5;
    ctx.strokeRect(ox, oz, st.n * s, st.n * s); ctx.setLineDash([]);
    for (const p of st.pins) { const d = STRUCTURES.find(x => x.t === p.stype); ctx.globalAlpha = 0.8; drawIcon(ctx, d, ox + (p.gx + 0.5) * s, oz + (p.gz + 0.5) * s, 16); }
    ctx.restore();
  };

  applyPreset('coast');
  return { onWorldChange() { if (!(st.run && st.run.running)) render(); } };
}
