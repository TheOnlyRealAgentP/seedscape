// Side panels: Biomes, Structures, Find, Pins, Display, Go to — and the saved-pins store.
import { STRUCTURES, WORLD_POINTS, OVERLAYS, BEDROCK_CONFIDENCE, CONFIDENCE_TEXT, prettyBiome } from './data.js';
import { iconCanvas } from './app.js';

const $ = (id) => document.getElementById(id);
const el = (tag, attrs = {}, ...kids) => {
  const e = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs || {})) {
    if (v == null || v === false) continue;
    if (k.startsWith('on')) e[k] = v; else if (k === 'html') e.innerHTML = v; else e.setAttribute(k, v === true ? '' : v);
  }
  for (const c of kids.flat()) if (c != null && c !== false) e.append(c instanceof Node ? c : document.createTextNode(String(c)));
  return e;
};
const swatch = (rgb) => el('span', { class: 'sw', style: `background:rgb(${rgb.join(',')})` });
const check = (on, onchange) => { const cb = el('input', { type: 'checkbox' }); cb.checked = !!on; cb.onchange = () => onchange(cb.checked); return cb; };

// ---------------------------------------------------------------- pins (saved in this browser)
const PIN_KEY = 'seedscape-pins';
export function loadPins() { try { return JSON.parse(localStorage.getItem(PIN_KEY) || '[]'); } catch { return []; } }
function savePins(list) { try { localStorage.setItem(PIN_KEY, JSON.stringify(list)); } catch { /* storage full or off */ } }
const worldOf = (app) => ({ seed: String(app.state.seedText ?? app.state.seed), edition: app.state.edition, dim: app.state.dim });
export function worldPins(app) { const w = worldOf(app); return loadPins().filter(p => p.seed === w.seed && p.edition === w.edition && p.dim === w.dim); }
export function addPin(app, x, z, name) {
  const list = loadPins();
  const w = worldOf(app);
  if (list.some(p => p.seed === w.seed && p.edition === w.edition && p.dim === w.dim && p.x === x && p.z === z)) { app.flash('Already pinned'); return; }
  list.push({ id: Date.now().toString(36) + Math.random().toString(36).slice(2, 6), name: name || `${x}, ${z}`, x, z, ...w, t: Date.now() });
  savePins(list); app.flash(`Pinned ${name || ''}`.trim()); renderPins(app); app.map.invalidate();
}

// ---------------------------------------------------------------- Biomes
export function biomesForWorld(app) {
  const s = app.state;
  return app.meta.biomes.filter(b => b.dims[s.mc] === s.dim).map(b => b.id)
    .sort((a, b) => app.prettyBiomeName(a).localeCompare(app.prettyBiomeName(b)));
}
export function renderBiomes(app) {
  const P = $('biomesPanel'); P.innerHTML = '';
  const hl = app.map.highlight;
  const filter = el('input', { class: 'text', type: 'search', placeholder: 'Filter biomes…', 'aria-label': 'Filter biomes' });
  const clear = el('button', { class: 'btn sm', onclick: () => { hl.clear(); app.map.invalidate(); renderBiomes(app); } }, 'Clear');
  P.append(el('div', { class: 'inline' }, filter, clear), el('p', { class: 'fine' }, 'Tick biomes to highlight them on the map. Find shows the nearest ones.'));
  const list = el('div', { class: 'blist' });
  for (const id of biomesForWorld(app)) {
    const name = app.prettyBiomeName(id);
    const cb = check(hl.has(id), (on) => { if (on) hl.add(id); else hl.delete(id); app.map.invalidate(); });
    const find = el('button', { class: 'btn sm', onclick: (e) => { e.preventDefault(); app.openFind({ mode: 'biome', biome: id, run: true }); } }, 'Find');
    list.append(el('label', { class: 'lrow biome-row', 'data-id': id, 'data-name': name.toLowerCase() }, cb, swatch(app.biomeColor(id)), el('span', { class: 'nm' }, name), el('i', { class: 'dot', title: 'In view' }), find));
  }
  filter.oninput = () => { const q = filter.value.trim().toLowerCase(); for (const r of list.children) r.classList.toggle('hidden', !!q && !r.dataset.name.includes(q)); };
  P.append(list);
  markBiomesInView(app);
}
/** Mark the biomes currently on screen. */
export function markBiomesInView(app) {
  const P = $('biomesPanel'); if (!P || !app.map) return;
  const L = app.map.tileLevel(), ids = new Set();
  for (const [tx, tz] of app.map.visibleTiles(L, 0)) { const t = app.map.tiles.get(app.map.tileKey(L, tx, tz)); if (t) for (const id of t.biomes) ids.add(id); }
  for (const r of P.querySelectorAll('.biome-row')) r.classList.toggle('inview', ids.has(+r.dataset.id));
}

// ---------------------------------------------------------------- Structures
export function renderStructures(app) {
  const P = $('legendPanel'), s = app.state; P.innerHTML = '';
  const defs = STRUCTURES.filter(d => d.dim === s.dim);
  const refresh = () => { renderStructures(app); app.map.invalidate(); app._refresh3DMarkers(); };
  P.append(el('label', { class: 'lrow master' }, check(s.showStructs !== false, (on) => { s.showStructs = on; refresh(); }), el('span', { class: 'nm' }, 'Show structures')));
  P.append(el('div', { class: 'links' },
    el('button', { class: 'btn sm', onclick: () => { for (const d of defs) s.structs[d.key] = !d.off; refresh(); } }, 'Defaults'),
    el('button', { class: 'btn sm', onclick: () => { for (const d of defs) s.structs[d.key] = true; refresh(); } }, 'All'),
    el('button', { class: 'btn sm', onclick: () => { for (const d of defs) s.structs[d.key] = false; refresh(); } }, 'None')));
  if (app.bedrock) P.append(el('div', { class: 'note', html: '<b>Bedrock.</b> Structure positions use Bedrock\'s own placement. The badge says how sure each one is (hover it). Spawn, strongholds and slime chunks aren\'t predicted for Bedrock.' }));
  app.countEls = {};
  const list = el('div', { class: 'slist' + (s.showStructs === false ? ' off' : '') });
  let any = false;
  for (const d of defs) {
    if (!app.structAvailable(d)) continue; any = true;
    const ct = el('span', { class: 'ct' }); app.countEls[d.key] = ct;
    const conf = app.bedrock ? BEDROCK_CONFIDENCE[d.key] : null;
    list.append(el('label', { class: 'lrow', title: conf ? CONFIDENCE_TEXT[conf] : '' }, check(s.structs[d.key], (on) => { s.structs[d.key] = on; app.map.invalidate(); app._refresh3DMarkers(); }),
      iconCanvas(d), el('span', { class: 'nm' }, d.name), conf ? el('span', { class: 'badge ' + conf }, conf) : null, ct));
  }
  if (!any) list.append(el('p', { class: 'fine' }, 'No structures in this dimension for this version.'));
  const pts = WORLD_POINTS.filter(p => p.dim === s.dim && !app.bedrock && s.mc >= (p.minMc || 0));
  if (pts.length) {
    list.append(el('h3', {}, 'Landmarks'));
    for (const p of pts) {
      const ct = el('span', { class: 'ct' }); app.countEls[p.key] = ct;
      list.append(el('label', { class: 'lrow' }, check(s.points[p.key], (on) => { s.points[p.key] = on; app.map.invalidate(); app._refresh3DMarkers(); }), iconCanvas(p), el('span', { class: 'nm' }, p.name), ct));
    }
  }
  P.append(list);
  const notIn = defs.filter(d => !app.structAvailable(d));
  if (notIn.length) P.append(el('p', { class: 'fine' }, `Not in this ${app.bedrock ? 'Bedrock' : 'Java'} version: ${notIn.map(d => d.name).join(', ')}.`));
  app.worldInfoEl = el('p', { class: 'fine' }); P.append(app.worldInfoEl);
  const wp = app.map.worldPts.get(app.worldKey); if (wp && wp !== 'loading') app._renderWorldInfo(wp);
}

// ---------------------------------------------------------------- Find
export function renderFind(app) {
  const P = $('findPanel'), s = app.state, f = app.find; P.innerHTML = '';
  const v = app.meta.versions.find(x => x.mc === s.mc);
  P.append(el('p', { class: 'fine' }, `Seed ${s.seedText ?? s.seed} · ${app.bedrock ? 'Bedrock' : 'Java'} ${v ? v.name : ''} · ${app.dimDef.name}${s.dim === 0 ? ` · Y ${s.y}` : ''}`));
  const seg = el('div', { class: 'seg wide' },
    el('button', { class: f.mode === 'biome' ? 'on' : '', onclick: () => { f.mode = 'biome'; f.results = null; renderFind(app); } }, 'Biome'),
    el('button', { class: f.mode === 'structure' ? 'on' : '', onclick: () => { f.mode = 'structure'; f.results = null; renderFind(app); } }, 'Structure'));
  P.append(seg);
  let sel;
  if (f.mode === 'biome') {
    sel = el('select', { class: 'select wide', 'aria-label': 'Biome' }, el('option', { value: '' }, 'Choose a biome'), biomesForWorld(app).map(id => el('option', { value: id }, app.prettyBiomeName(id))));
    if (f.biome != null) sel.value = f.biome;
    sel.onchange = () => { f.biome = sel.value === '' ? null : +sel.value; };
  } else {
    const defs = STRUCTURES.filter(d => d.dim === s.dim && app.structAvailable(d));
    const pts = WORLD_POINTS.filter(p => p.dim === s.dim && !app.bedrock && p.key !== 'spawn' && s.mc >= (p.minMc || 0));
    sel = el('select', { class: 'select wide', 'aria-label': 'Structure' }, el('option', { value: '' }, 'Choose a structure'), [...defs, ...pts].map(d => el('option', { value: d.key }, d.name)));
    if (f.struct) sel.value = f.struct;
    sel.onchange = () => { f.struct = sel.value || null; };
  }
  P.append(el('label', { class: 'field' }, f.mode === 'biome' ? 'Find biome' : 'Find structure', sel));
  const fx = el('input', { class: 'text', type: 'number', value: Math.round(f.x), 'aria-label': 'X' });
  const fz = el('input', { class: 'text', type: 'number', value: Math.round(f.z), 'aria-label': 'Z' });
  fx.onchange = () => { f.x = +fx.value || 0; app.map.invalidate(); };
  fz.onchange = () => { f.z = +fz.value || 0; app.map.invalidate(); };
  const setFrom = (x, z) => { f.x = x; f.z = z; fx.value = x; fz.value = z; app.map.invalidate(); };
  P.append(el('div', { class: 'field' }, 'Search from', el('div', { class: 'xz' }, el('span', {}, 'X'), fx, el('span', {}, 'Z'), fz)),
    el('div', { class: 'links' },
      el('button', { class: 'btn sm', onclick: () => { const p = app.selected; if (p) setFrom(p.marker ? p.marker.x : p.wx, p.marker ? p.marker.z : p.wz); else app.flash('Select a spot on the map first'); } }, 'Selected point'),
      el('button', { class: 'btn sm', onclick: () => setFrom(Math.round(app.map.cx), Math.round(app.map.cz)) }, 'Map centre')));
  const rad = el('input', { class: 'text', type: 'number', min: 64, max: 20000, step: 64, value: f.r });
  rad.onchange = () => { f.r = Math.max(64, Math.min(20000, +rad.value || 1024)); rad.value = f.r; app.map.invalidate(); };
  P.append(el('label', { class: 'field' }, 'Search radius (blocks)', rad));
  P.append(el('label', { class: 'lrow' }, check(f.area, (on) => { f.area = on; app.map.invalidate(); }), el('span', { class: 'nm' }, 'Show search area')));
  P.append(el('button', { class: 'btn primary wide', onclick: () => runFind(app) }, f.mode === 'biome' ? 'Find biome' : 'Find structure'));
  const out = el('div', { class: 'results', id: 'findResults' });
  P.append(out);
  renderFindResults(app);
}
function renderFindResults(app) {
  const out = $('findResults'), f = app.find; if (!out) return;
  out.innerHTML = '';
  if (f.busy) { out.append(el('p', { class: 'fine' }, 'Searching…')); return; }
  if (!f.results) return;
  if (!f.results.length) { out.append(el('p', { class: 'fine' }, `None within ${f.r} blocks.`)); return; }
  out.append(el('p', { class: 'fine' }, `${f.results.length} nearest, closest first:`));
  f.results.forEach((r, i) => {
    out.append(el('button', { class: 'result', onclick: () => { app.map.setView(r.x, r.z, Math.min(app.map.lv, 1)); app.onClick({ wx: r.x, wz: r.z, biome: r.biome ?? app.map.biomeAt(r.x, r.z), marker: r.marker || null }); } },
      el('b', {}, `${i + 1}. ${r.name}`), el('span', { class: 'm' }, `${r.x}, ${r.z} · ${r.d.toLocaleString()} blocks`)));
  });
}
export async function runFind(app) {
  const f = app.find, s = app.state;
  if (f.mode === 'biome' && f.biome == null) { app.flash('Choose a biome first'); return; }
  if (f.mode === 'structure' && !f.struct) { app.flash('Choose a structure first'); return; }
  f.busy = true; f.results = null; f.active = true; renderFindResults(app); app.map.invalidate();
  try {
    if (f.mode === 'biome') {
      const r = await app.engine.run('findBiome', { ...app.genParams(), x: f.x, z: f.z, r: f.r, id: f.biome, y: s.y }, { priority: -60 });
      const name = app.prettyBiomeName(f.biome);
      f.results = r.list.map(([x, z, d]) => ({ x, z, d, name, biome: f.biome }));
    } else {
      const wp = WORLD_POINTS.find(p => p.key === f.struct);
      let pts = [];
      if (wp) {
        const w = app.map.worldPts.get(app.worldKey) || {};
        pts = (f.struct === 'stronghold' ? w.strongholds : w.gateways) || [];
        pts = pts.map(([x, z]) => [x, z, 0]);
      } else {
        const def = STRUCTURES.find(d => d.key === f.struct);
        const res = await app.engine.run('structs', { ...app.genParams(), stype: def.t, x0: Math.floor(f.x - f.r), z0: Math.floor(f.z - f.r), size: Math.ceil(2 * f.r) }, { priority: -60 });
        pts = res.list;
      }
      const def = STRUCTURES.find(d => d.key === f.struct) || wp;
      f.results = pts.map(([x, z, extra]) => ({ x: x + 8, z: z + 8, d: Math.round(Math.hypot(x + 8 - f.x, z + 8 - f.z)), name: def.name, marker: { def, x, z, extra } }))
        .filter(r => r.d <= f.r).sort((a, b) => a.d - b.d).slice(0, 30);
    }
  } catch (e) { console.warn(e); f.results = []; }
  f.busy = false; renderFindResults(app); app.map.invalidate();
  if (f.results && f.results[0] && !app.map.isVisible(f.results[0].x, f.results[0].z)) {
    const r = f.results[0]; app.map.setView(r.x, r.z, Math.min(app.map.lv, 1));
  }
}

// ---------------------------------------------------------------- Pins
export function renderPins(app) {
  const P = $('pinsPanel'); if (!P) return; P.innerHTML = '';
  P.append(el('p', { class: 'fine' }, 'Saved in this browser (clearing site data removes them). Select a spot on the map, then pin it from its card.'));
  const list = worldPins(app).sort((a, b) => b.t - a.t);
  if (!list.length) { P.append(el('p', { class: 'fine' }, 'No pins for this seed and dimension yet.')); return; }
  for (const p of list) {
    const name = el('span', { class: 'nm' }, p.name);
    const row = el('div', { class: 'pin-row' },
      el('button', { class: 'pin-go', title: 'Go there', onclick: () => { app.map.setView(p.x, p.z, Math.min(app.map.lv, 1)); app.onClick({ wx: p.x, wz: p.z, biome: app.map.biomeAt(p.x, p.z) }); } },
        name, el('span', { class: 'm' }, `${p.x}, ${p.z}`)),
      el('div', { class: 'acts' },
        el('button', { class: 'btn sm', title: 'Rename', onclick: () => { const n = prompt('Name this pin', p.name); if (n == null) return; const all = loadPins(); const q = all.find(x => x.id === p.id); if (q) { q.name = n.trim() || q.name; savePins(all); renderPins(app); app.map.invalidate(); } } }, 'Rename'),
        el('button', { class: 'btn sm', title: 'Copy a link to this spot', onclick: () => app.shareLink(p.x, p.z) }, 'Share'),
        el('button', { class: 'btn sm', title: 'Delete', onclick: () => { savePins(loadPins().filter(x => x.id !== p.id)); renderPins(app); app.map.invalidate(); } }, 'Delete')));
    P.append(row);
  }
}

// ---------------------------------------------------------------- Display
export function renderDisplay(app) {
  const P = $('displayPanel'), s = app.state; P.innerHTML = '';
  const row = (name, on, set, sw) => P.append(el('label', { class: 'lrow' }, check(on, set), sw ? el('span', { class: 'sw', style: `background:${sw}` }) : null, el('span', { class: 'nm' }, name)));
  const top = (key) => (on) => { s[key] = on; app.saveDisplay(); if (key === 'terrain3d') app._updateOverhead(); app.map.invalidate(); };
  row('3D terrain when zoomed in', s.terrain3d, top('terrain3d'));
  row('Seed and coordinates on saved pictures', s.shotLabel, top('shotLabel'));
  row('Biome labels', s.labels, top('labels'));
  row('Biome borders', s.borders, top('borders'));
  if (s.dim !== -1) row('Terrain shading', s.shade, top('shade'));
  row('Dim unhighlighted biomes', s.dimOthers, top('dimOthers'));
  for (const o of OVERLAYS) {
    if (['shade', 'borders', 'labels', 'terrain3d'].includes(o.key)) continue;
    if (o.dim != null && o.dim !== s.dim) continue;
    if (o.key === 'slime' && app.bedrock) continue;
    row(o.name, s.overlays[o.key], (on) => { s.overlays[o.key] = on; app.map.invalidate(); }, o.color);
  }
  if (!app.bedrock && s.dim === 0 && s.mc >= 3) row('Large Biomes world', s.large, (on) => { s.large = on ? 1 : 0; app.applyWorld(); });
  P.append(el('p', { class: 'fine' }, 'Display choices are kept in this browser. "Large Biomes world" changes the world itself.'));
}

// ---------------------------------------------------------------- Go to
export function renderGoto(app) {
  const P = $('gotoPanel'); P.innerHTML = '';
  const gx = el('input', { class: 'text', type: 'number', value: Math.round(app.map.cx), 'aria-label': 'X' });
  const gz = el('input', { class: 'text', type: 'number', value: Math.round(app.map.cz), 'aria-label': 'Z' });
  const go = () => { if (gx.value === '' || gz.value === '') return; const x = Math.round(+gx.value), z = Math.round(+gz.value); app.map.setView(x, z, Math.min(app.map.lv, 1)); app.onClick({ wx: x, wz: z, biome: app.map.biomeAt(x, z) }); };
  gx.onkeydown = gz.onkeydown = (e) => { if (e.key === 'Enter') go(); };
  P.append(el('div', { class: 'xz' }, el('span', {}, 'X'), gx, el('span', {}, 'Z'), gz), el('button', { class: 'btn primary wide', onclick: go }, 'Go to location'),
    el('p', { class: 'fine' }, 'You can also type or paste coordinates (or a /tp command) into the box on the map.'));
}

export { prettyBiome };
