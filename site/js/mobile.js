// Mobile UX: draggable bottom sheet, native share, 3D panel collapse.
import { PERF } from './perf.js';

const small = () => matchMedia('(max-width: 860px)').matches;

export function initMobile(app) {
  const sheet = document.getElementById('sidebar');
  const handle = document.getElementById('sheetHandle');
  const tabs = sheet.querySelector('.tabs');
  const states = ['peek', 'half', 'full'];
  let state = 'peek';

  function set(s) {
    state = s; sheet.classList.toggle('half', s === 'half'); sheet.classList.toggle('full', s === 'full');
    sheet.style.transform = '';
  }
  app.sheet = { set, get state() { return state; }, collapse: () => small() && set('peek') };

  // tapping a tab while collapsed opens the sheet
  tabs.addEventListener('click', () => { if (small() && state === 'peek') set('half'); });

  // drag to resize (handle + tab strip)
  let drag = null;
  const start = (e) => {
    if (!small()) return;
    const r = sheet.getBoundingClientRect();
    drag = { y0: e.clientY, top0: r.top, h: r.height, moved: false, id: e.pointerId };
    sheet.classList.add('dragging');
  };
  const move = (e) => {
    if (!drag || e.pointerId !== drag.id) return;
    const dy = e.clientY - drag.y0;
    if (!drag.moved && Math.abs(dy) > 6) { drag.moved = true; e.currentTarget.setPointerCapture?.(e.pointerId); }
    if (!drag.moved) return;
    const top = Math.max(innerHeight - drag.h, Math.min(innerHeight - 40, drag.top0 + dy));
    sheet.style.transform = `translateY(${top - (innerHeight - drag.h)}px)`;
  };
  const end = (e) => {
    if (!drag || e.pointerId !== drag.id) return;
    sheet.classList.remove('dragging');
    if (drag.moved) {
      const top = sheet.getBoundingClientRect().top, vis = innerHeight - top, f = vis / innerHeight;
      const v = (e.clientY - drag.y0);
      // snap by position, nudged by flick direction
      let s = f > 0.7 ? 'full' : f > 0.3 ? 'half' : 'peek';
      if (v < -60 && s === 'peek') s = 'half';
      if (v > 60 && s === 'full') s = 'half';
      set(s);
    } else if (e.target === handle || handle.contains(e.target)) {
      set(states[(states.indexOf(state) + 1) % states.length]);
    }
    drag = null;
  };
  for (const elx of [handle, tabs]) {
    elx.addEventListener('pointerdown', start);
    elx.addEventListener('pointermove', move);
    elx.addEventListener('pointerup', end);
    elx.addEventListener('pointercancel', end);
  }
  // keep the map usable: pick a stage tap → collapse sheet if it covers the map
  document.getElementById('stage').addEventListener('pointerdown', () => { if (small() && state === 'full') set('half'); });

  // native share sheet where available
  const shareBtn = document.getElementById('shareBtn');
  if (navigator.share && PERF.touch) {
    shareBtn.onclick = async () => {
      app._syncHash(true);
      try { await navigator.share({ title: 'Seedscape — seed ' + (app.state.seedText ?? app.state.seed), url: location.href }); } catch { /* user cancelled */ }
    };
  }

  // 3D panel: collapsible on small screens so it doesn't cover the terrain
  const p3 = document.getElementById('panel3d');
  const tog = document.createElement('button');
  tog.className = 'p3-toggle'; tog.type = 'button';
  const setTog = () => { tog.textContent = p3.classList.contains('collapsed') ? '⚙ 3D settings ▾' : '⚙ 3D settings ▴'; };
  tog.onclick = () => { p3.classList.toggle('collapsed'); setTog(); };
  p3.prepend(tog);
  if (small()) p3.classList.add('collapsed');
  setTog();
}
