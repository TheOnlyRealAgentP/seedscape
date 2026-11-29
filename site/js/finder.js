// Seed finder: constraint-based brute-force search.
import { STRUCTURES, BIOME_GROUPS, groupOfBiome, prettyBiome, BEDROCK_CONFIDENCE } from './data.js';
import { SearchRun, fmtNum } from './searchrun.js';
import { $, el, iconCanvas } from './app.js';

export function initFinder(app) {
  const P = $('finderPanel');
  const st = { edition: app.state.edition, constraints: [], source: 'random', seqFrom: '0', run: null, results: [] };
  let uid = 1;

  // default constraint so the panel is useful straight away
  st.constraints.push({ id: uid++, kind: 'structNear', stype: 5, x: 0, z: 0, r: 256, count: 1 });
  st.constraints.push({ id: uid++, kind: 'biomeNear', groups: ['plains'], biomes: [], x: 0, z: 0, r: 64 });

  function editions() { return st.edition === 'both' ? ['java', 'bedrock'] : [st.edition]; }
  function overworldBiomes() {
    const mc = app.state.mc;
    return app.meta.biomes.filter(b => b.dims[mc] === 0);
  }
  function idsFor(c) {
    const ids = new Set(c.biomes);
    for (const b of overworldBiomes()) if (c.groups.includes(groupOfBiome(b.name))) ids.add(b.id);
    return [...ids];
  }
  function availableStructs() {
    const mc = app.state.mc;
    return STRUCTURES.filter(d => d.dim === 0 && editions().every(e => (app.meta.avail[e === 'bedrock' ? 1 : 0][mc] || []).includes(d.t)));
  }
  function versionOK() { return st.edition === 'java' || app.state.mc >= app.mc118; }

  function render() {
    P.innerHTML = '';
    P.append(el('p', {}, 'Describe what you want near a point. Seedscape tests seeds on every CPU core until it finds matches.'));

    // edition
    const seg = el('div', { class: 'seg' });
    for (const [k, label] of [['java', 'Java'], ['bedrock', 'Bedrock'], ['both', 'Both editions']]) {
      const b = el('button', { class: st.edition === k ? 'on' : '' }, label);
      b.onclick = () => { st.edition = k; render(); };
      seg.append(b);
    }
    P.append(el('h3', {}, 'Edition'), seg);
    if (st.edition === 'both') P.append(el('div', { class: 'note' }, 'A seed only counts if it works in ', el('b', {}, 'both'), ' editions: same overworld biomes (1.18+), with structures where you asked in Java and in Bedrock.'));
    if (!versionOK()) P.append(el('div', { class: 'note warn' }, 'Bedrock searches need 1.18 or newer. Pick a newer version in the top bar.'));
    P.append(el('p', { class: 'fine' }, `Version: ${$('versionSel').selectedOptions[0]?.textContent || ''} (change it in the top bar)`));

    // constraints
    P.append(el('h3', {}, 'Requirements'));
    for (const c of st.constraints) P.append(card(c));
    const javaOnly = st.edition !== 'java';
    P.append(el('div', { class: 'inline' },
      el('button', { class: 'btn', onclick: () => { st.constraints.push({ id: uid++, kind: 'structNear', stype: availableStructs()[0]?.t ?? 5, x: 0, z: 0, r: 500, count: 1 }); render(); } }, '+ Structure'),
      el('button', { class: 'btn', onclick: () => { st.constraints.push({ id: uid++, kind: 'biomeNear', groups: [], biomes: [], x: 0, z: 0, r: 200 }); render(); } }, '+ Biome'),
      el('button', { class: 'btn', disabled: javaOnly, title: javaOnly ? 'Java only' : '', onclick: () => { st.constraints.push({ id: uid++, kind: 'spawnBiome', groups: ['plains'], biomes: [] }); render(); } }, '+ Spawn biome'),
      el('button', { class: 'btn', disabled: javaOnly, title: javaOnly ? 'Java only' : '', onclick: () => { st.constraints.push({ id: uid++, kind: 'strongholdNear', x: 0, z: 0, r: 1200 }); render(); } }, '+ Stronghold'),
    ));

    // source
    P.append(el('h3', {}, 'Seeds to try'));
    const src = el('div', { class: 'seg' });
    for (const [k, label] of [['random', 'Random'], ['seq', 'Counting up from']]) {
      const b = el('button', { class: st.source === k ? 'on' : '' }, label); b.onclick = () => { st.source = k; render(); }; src.append(b);
    }
    const from = el('input', { class: 'num', style: 'width:150px', value: st.seqFrom }); from.onchange = () => st.seqFrom = from.value.trim() || '0';
    P.append(el('div', { class: 'inline' }, src, st.source === 'seq' ? from : null));
    if (st.edition !== 'java') P.append(el('p', { class: 'fine' }, 'Random Bedrock seeds are 32-bit so they are easy to type. Bedrock accepts them as-is.'));

    // controls + results
    const running = st.run && st.run.running;
    const go = el('button', { class: 'btn ' + (running ? 'danger' : 'primary') + ' wide', disabled: !versionOK() || !st.constraints.length }, running ? 'Stop' : 'Find seeds');
    go.onclick = () => running ? stop() : start();
    P.append(el('div', { style: 'margin-top:12px' }, go));
    st.statsEl = el('div', { class: 'stats' }); P.append(st.statsEl); showStats();
    st.resEl = el('div', { class: 'results' }); P.append(st.resEl); renderResults();
  }

  function coordFields(c) {
    const f = (k, w = 72) => { const i = el('input', { type: 'number', class: 'num', style: `width:${w}px`, value: c[k] }); i.onchange = () => c[k] = +i.value || 0; return i; };
    const useView = el('button', { class: 'btn', title: 'Use the map centre', onclick: () => { c.x = Math.round(app.map.cx); c.z = Math.round(app.map.cz); render(); } }, '◎');
    return el('div', { class: 'inline' }, el('span', { class: 'lbl' }, 'within'), f('r', 70), el('span', { class: 'lbl' }, 'blocks of'), f('x', 70), f('z', 70), useView);
  }
  function biomePicker(c) {
    const chips = el('div', { class: 'chips' });
    for (const g of BIOME_GROUPS) {
      const on = c.groups.includes(g.key);
      const ch = el('span', { class: 'chip' + (on ? ' on' : '') }, el('span', { class: 'sw', style: `background:${g.color};width:10px;height:10px` }), g.name);
      ch.onclick = () => { c.groups = on ? c.groups.filter(x => x !== g.key) : [...c.groups, g.key]; render(); };
      chips.append(ch);
    }
    const sel = el('select', { class: 'select sm' }, el('option', { value: '' }, 'Add an exact biome…'));
    for (const b of overworldBiomes().slice().sort((a, b) => a.name.localeCompare(b.name))) sel.append(el('option', { value: b.id }, prettyBiome(b.name)));
    sel.onchange = () => { const id = +sel.value; if (sel.value !== '' && !c.biomes.includes(id)) c.biomes.push(id); render(); };
    const exact = c.biomes.map(id => { const ch = el('span', { class: 'chip on' }, prettyBiome(app.biomeName(id)), ' ×'); ch.onclick = () => { c.biomes = c.biomes.filter(x => x !== id); render(); }; return ch; });
    return el('div', {}, chips, el('div', { class: 'chips', style: 'margin-top:4px' }, exact, sel));
  }
  function card(c) {
    const x = el('button', { class: 'x', 'aria-label': 'Remove', onclick: () => { st.constraints = st.constraints.filter(k => k !== c); render(); } }, '×');
    if (c.kind === 'structNear') {
      const sel = el('select', { class: 'select sm' });
      for (const d of availableStructs()) sel.append(el('option', { value: d.t }, d.name));
      sel.value = c.stype; sel.onchange = () => { c.stype = +sel.value; render(); };
      const cnt = el('input', { type: 'number', class: 'num', min: 1, max: 9, style: 'width:52px', value: c.count }); cnt.onchange = () => c.count = Math.max(1, +cnt.value || 1);
      const def = STRUCTURES.find(d => d.t === c.stype);
      const conf = st.edition !== 'java' && def ? BEDROCK_CONFIDENCE[def.key] : null;
      return el('div', { class: 'card' }, x, el('div', { class: 'ttl inline' }, def ? iconCanvas(def, 16) : null, 'Structure'),
        el('div', { class: 'inline' }, el('span', { class: 'lbl' }, 'at least'), cnt, sel, conf ? el('span', { class: 'badge ' + conf }, conf) : null), coordFields(c));
    }
    if (c.kind === 'biomeNear') return el('div', { class: 'card' }, x, el('div', { class: 'ttl' }, 'Biome'), biomePicker(c), coordFields(c));
    if (c.kind === 'spawnBiome') return el('div', { class: 'card' }, x, el('div', { class: 'ttl' }, 'Spawn point is in (Java)'), biomePicker(c));
    if (c.kind === 'strongholdNear') return el('div', { class: 'card' }, x, el('div', { class: 'ttl' }, 'Stronghold (Java)'), coordFields(c));
  }

  function buildParams() {
    const cons = [];
    for (const c of st.constraints) {
      if (st.edition !== 'java' && (c.kind === 'spawnBiome' || c.kind === 'strongholdNear')) continue;
      if (c.kind === 'biomeNear' || c.kind === 'spawnBiome') {
        const biomes = idsFor(c); if (!biomes.length) continue;
        cons.push({ ...c, biomes });
      } else cons.push({ ...c });
    }
    return { mc: app.state.mc, large: st.edition === 'java' ? app.state.large : 0, edition: st.edition, bedrock: st.edition !== 'java', constraints: cons };
  }
  function start() {
    const params = buildParams();
    if (!params.constraints.length) { app.flash('Add at least one requirement (pick a biome for biome rows)'); return; }
    st.results = []; st.params = params;
    const seqFrom = st.source === 'seq' ? (st.seqFrom.match(/^-?\d+$/) ? st.seqFrom : '0') : null;
    st.run = new SearchRun(app, params, {
      sequentialFrom: seqFrom, maxHits: 200,
      onHits: (hits) => { st.results.push(...hits); renderResults(); },
      onStats: (s, done) => { showStats(s); if (done) { if (st.source === 'seq' && s.next) st.seqFrom = s.next; render(); } },
    });
    st.run.start(); render();
  }
  function stop() { st.run?.stop(); render(); }
  function showStats(s) {
    if (!st.statsEl) return;
    s = s || st.run?.stats();
    if (!s) { st.statsEl.textContent = ''; return; }
    st.statsEl.innerHTML = `<span>Tested <b>${fmtNum(s.tested)}</b></span><span><b>${fmtNum(s.rate)}</b>/s</span><span>Found <b>${s.hits}</b></span>`;
  }
  function renderResults() {
    if (!st.resEl) return;
    st.resEl.innerHTML = '';
    for (const h of st.results.slice(0, 200)) {
      const r = el('div', { class: 'result', title: 'Open this seed' }, h.seed, el('span', { class: 'sc' }, 'open →'));
      r.onclick = () => openResult(h);
      st.resEl.append(r);
    }
  }
  function openResult(h) {
    const focus = st.params.constraints.find(c => c.x != null) || { x: 0, z: 0, r: 500 };
    app.state.edition = st.edition === 'both' ? app.state.edition : st.edition;
    app.state.dim = 0;
    app.pin = [focus.x, focus.z];
    app.setSeed(h.seed);
    app.map.setView(focus.x, focus.z, Math.max(-1, Math.min(4, Math.log2(Math.max(64, focus.r || 256) * 2.4 / Math.min(app.map.W, app.map.H)))));
  }

  render();
  return { onWorldChange() { if (!(st.run && st.run.running)) render(); } };
}
