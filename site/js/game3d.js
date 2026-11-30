// In-game style 3D: real Minecraft terrain (generated in workers from Mojang's data),
// streamed chunk by chunk around a free-flying camera, with the game's own block textures.
import * as THREE from 'three';
import { loadGameData, biomeInfo, biomeTints, buildAtlas, engineBundle } from './mojang.js';
import { STRUCTURES, WORLD_POINTS } from './data.js';
import { drawIcon } from './map2d.js';
import { PERF } from './perf.js';

const JIGSAW = new Set(['village', 'outpost', 'ancient_city', 'trail_ruins', 'trial_chambers', 'bastion']);
const el = (tag, cls, html) => { const e = document.createElement(tag); if (cls) e.className = cls; if (html != null) e.innerHTML = html; return e; };

export class Game3D {
  constructor(container, app) {
    this.app = app; this.el = container;
    this.renderer = new THREE.WebGLRenderer({ antialias: !PERF.touch, alpha: true, powerPreference: 'high-performance' });
    this.renderer.setPixelRatio(Math.min(PERF.pixelRatio3d, window.devicePixelRatio || 1));
    this.renderer.outputColorSpace = THREE.SRGBColorSpace;
    container.appendChild(this.renderer.domElement);
    this.canvas = this.renderer.domElement; this.canvas.tabIndex = 0; this.canvas.style.outline = 'none';
    this.scene = new THREE.Scene();
    this.camera = new THREE.PerspectiveCamera(70, 1, 0.1, 2000);
    this.camera.rotation.order = 'YXZ';
    this.world = new THREE.Group(); this.scene.add(this.world);
    this.markerGroup = new THREE.Group(); this.scene.add(this.markerGroup);
    this.chunks = new Map(); this.inflight = new Map(); this.layouts = new Map(); this.chunkRev = new Map();
    this.cutY = null; this.xray = 0;
    this.yaw = 0; this.pitch = -0.35; this.keys = new Set(); this.speed = 20;
    this.renderDist = PERF.touch ? (PERF.low ? 5 : 7) : 10;
    this.active = false; this.ready = false; this.epoch = 0;
    this._ui(); this._input();
    new ResizeObserver(() => this.resize()).observe(container); this.resize();
    let last = performance.now();
    this._lastM = new THREE.Matrix4(); this._lastP = new THREE.Matrix4(); this._lastDraw = 0; this._force = true;
    const tick = (t) => {
      requestAnimationFrame(tick);
      const dt = Math.min(0.1, (t - last) / 1000); last = t;
      if ((!this.active && !this.overhead) || document.hidden) return;
      if (this.overhead) {
        // top-down layer over the 2D map: the map drives the camera
        if (!this.followMap(this.app.map)) return;
        if (this.ready && this.worldKey) this._stream();
      } else { this._move(dt); if (this.ready && this.worldKey) this._stream(); this._animate(t); }
      // a still view only needs a refresh now and then (chunks arriving, beams pulsing):
      // full frame rate while the camera moves, ~10 fps otherwise, which saves a lot of battery
      const cam = this.camera; cam.updateMatrixWorld();
      const still = !this._force && this._lastM.equals(cam.matrixWorld) && this._lastP.equals(cam.projectionMatrix) && this._lastN === this.world.children.length;
      if (still && t - this._lastDraw < 100) return;
      this._force = false; this._lastDraw = t; this._lastN = this.world.children.length;
      this._lastM.copy(cam.matrixWorld); this._lastP.copy(cam.projectionMatrix);
      this.renderer.render(this.scene, this.camera);
    };
    requestAnimationFrame(tick);
  }

  resize() { const r = this.el.getBoundingClientRect(); if (!r.width) return; this._force = true; this.renderer.setSize(r.width, r.height); this.camera.aspect = r.width / r.height; this.camera.updateProjectionMatrix(); }
  setActive(a) { this.active = a; this.hud.classList.toggle('hidden', !a); if (a) this.resize(); else if (document.pointerLockElement === this.canvas) document.exitPointerLock(); }

  // ---------- data ----------
  async init() {
    if (this.ready) return true;
    if (this._initP) return this._initP;
    this._initP = (async () => {
      this.status('Preparing Minecraft data…');
      try {
        this.data = await loadGameData((s) => this.status(s));
        this.tints = await biomeTints(this.data, biomeInfo(this.data));
        this.status('Preparing block textures…');
        const atlas = await buildAtlas(this.data);
        this._makeMaterials(atlas.canvas);
        this.status('Starting the world engine…');
        const module = await WebAssembly.compileStreaming(fetch('engine.wasm')).catch(async () => WebAssembly.compile(await (await fetch('engine.wasm')).arrayBuffer()));
        const { bundle, files } = engineBundle(this.data, this.tints, atlas.models);
        await this.app.engine.broadcast('wgInit', { module, version: this.data.version, bundle, files }, { priority: -1000 });
        this.version = this.data.version; this.ready = true; this.status('');
        return true;
      } catch (e) {
        console.error(e); this.error = e; this.status('');
        return false;
      }
    })();
    return this._initP;
  }

  _makeMaterials(canvas) {
    const t = new THREE.CanvasTexture(canvas);
    t.magFilter = THREE.NearestFilter; t.minFilter = THREE.NearestMipmapLinearFilter; t.colorSpace = THREE.SRGBColorSpace;
    t.flipY = false; t.anisotropy = PERF.touch ? 2 : 8; t.generateMipmaps = true;
    this.atlas = t;
    this.mats = [
      new THREE.MeshBasicMaterial({ map: t, vertexColors: true }),
      new THREE.MeshBasicMaterial({ map: t, vertexColors: true, alphaTest: 0.5 }),
      new THREE.MeshBasicMaterial({ map: t, vertexColors: true, transparent: true, depthWrite: false, side: THREE.DoubleSide }),
      // X-ray: natural ground as a faint see-through skin
      new THREE.MeshBasicMaterial({ map: t, vertexColors: true, transparent: true, opacity: 0.14, depthWrite: false }),
    ];
  }

  // ---------- world lifecycle ----------
  async enter(cx, cz, opts = {}) {
    const ok = await this.init();
    if (!ok) return false;
    this.setOverhead(null);
    this.syncWorld();
    this.teleport(cx, cz, opts);
    this._markersAt = null;
    return true;
  }
  /** Match the app's world (seed, version, dimension): clears chunks when it changed. */
  syncWorld() {
    const key = this.app.worldKey + '|' + this.version;
    if (key !== this.worldKey) { this.clear(); this.worldKey = key; }
    const s = this.app.state;
    this.dim = s.dim;
    const sky = s.dim === 0 ? 0x78a7ff : s.dim === -1 ? 0x330808 : 0x0b0614;
    this.skyColor = new THREE.Color(sky);
    this.scene.background = this.skyColor.clone();
    this.fogColor = new THREE.Color(s.dim === 0 ? 0xc0d8ff : sky);
    this.scene.fog = new THREE.Fog(this.fogColor.clone(), this.renderDist * 16 * 0.55, this.renderDist * 16 * 0.98);
    this._xraySky();
    if (this.overhead) { this.scene.background = null; this.scene.fog = null; }
    this.camera.far = this.renderDist * 16 * 1.2; this.camera.updateProjectionMatrix();
    if (this.dim !== this._cutDim) { this._cutDim = this.dim; this._syncCutUI(); }
  }

  // ---------- overhead: a top-down 3D layer that follows the 2D map ----------
  /** Dock the canvas over the map (after `under`, transparent where nothing is loaded yet), or undock (null). */
  setOverhead(host, under) {
    if (!!host === !!this.overhead) return;
    this._force = true;
    const c = this.canvas;
    if (host) {
      this.overhead = true;
      this._gameDist = this.renderDist; this._gameCut = this.cutY; this._gameX = this.xray;
      (under || host.firstChild).after(c);
      Object.assign(c.style, { position: 'absolute', left: '0', top: '0', pointerEvents: 'none', opacity: '0' });
      this.scene.background = null; this.scene.fog = null; this.markerGroup.visible = false;
      this.hud.classList.add('hidden'); this._ow = 0; this._ground = null;
      if (this.xray) this.setXray(0);
    } else {
      this.overhead = false;
      this.el.appendChild(c);
      Object.assign(c.style, { position: '', left: '', top: '', pointerEvents: '', opacity: '' });
      this.markerGroup.visible = true;
      this.renderDist = this._gameDist || this.renderDist;
      if (this.cutY !== this._gameCut) this.setCut(this._gameCut ?? null);
      if (this._gameX) this.setXray(this._gameX);
      if (this.skyColor) { this.scene.background = this.skyColor.clone(); this.scene.fog = new THREE.Fog(this.fogColor.clone(), this.renderDist * 16 * 0.55, this.renderDist * 16 * 0.98); this._xraySky(); }
      this.camera.fov = 70; this.resize();
    }
  }
  setOverheadOpacity(f) { if (this.overhead) this.canvas.style.opacity = String(f); }
  /** Camera straight down over the map's centre, scaled so the ground matches the map's zoom. */
  followMap(m) {
    if (!m.W || !m.H) return false;
    if (this._ow !== m.W || this._oh !== m.H) { this._ow = m.W; this._oh = m.H; this._force = true; this.renderer.setSize(m.W, m.H); this.camera.aspect = m.W / m.H; }
    const fov = 30, b = m.bpp;
    let g = this.surfaceAt(m.cx, m.cz);
    if (g == null) g = this.dim === 0 ? 64 : this.dim === -1 ? 32 : 60;
    if (this.cutY != null) g = Math.min(g, this.cutY);
    this._ground = this._ground == null ? g : this._ground + (g - this._ground) * 0.12;
    const hd = (m.H * b) / (2 * Math.tan(fov * Math.PI / 360));
    const cam = this.camera;
    cam.fov = fov; cam.near = Math.max(0.3, hd * 0.02); cam.far = hd + 520; cam.updateProjectionMatrix();
    cam.position.set(m.cx, this._ground + hd, m.cz);
    this.pitch = -Math.PI / 2; this.yaw = 0; this._applyLook();
    this.renderDist = Math.max(4, Math.min(16, Math.ceil(Math.hypot(m.W, m.H) / 2 * b / 16) + 1));
    return true;
  }
  clear() {
    this.epoch++;
    for (const c of this.chunks.values()) this._dispose(c.group);
    this.chunks.clear(); this.inflight.clear(); this.layouts.clear(); this.chunkRev.clear();
    for (const o of [...this.markerGroup.children]) { this.markerGroup.remove(o); o.material?.dispose(); o.geometry?.dispose(); }
    this.markers = [];
  }
  _dispose(g) { this.world.remove(g); g.traverse(o => { if (o.geometry) o.geometry.dispose(); }); }

  teleport(x, z, opts = {}) {
    this.camera.position.set(x, 140, z);
    this._pendingDrop = true; // drop to a nice height once the centre chunk arrives
    this._dropHeight = opts.birds ? 70 : 35;
    this.pitch = opts.birds ? -1.05 : -0.45; this.yaw = this.yaw || 0;
    this._applyLook();
    this._markersAt = null;
  }

  surfaceAt(x, z) {
    const c = this.chunks.get(`${Math.floor(x / 16)},${Math.floor(z / 16)}`);
    if (!c) return null;
    return c.heights[((Math.floor(z) & 15) << 4) | (Math.floor(x) & 15)];
  }

  _stream() {
    const now = performance.now();
    if (now - (this._lastStream || 0) < 150) return;
    this._lastStream = now;
    const R = this.renderDist, p = this.camera.position;
    const ccx = Math.floor(p.x / 16), ccz = Math.floor(p.z / 16);
    // unload far chunks
    const keep = R + (this.overhead ? 8 : 2);
    for (const [k, c] of this.chunks) if (Math.hypot(c.cx - ccx, c.cz - ccz) > keep) { this._dispose(c.group); this.chunks.delete(k); }
    // request missing or out-of-date chunks, nearest first, favouring the view direction
    const fwd = new THREE.Vector3(); this.camera.getWorldDirection(fwd);
    const want = [];
    let missing = 0;
    for (let dz = -R; dz <= R; dz++) for (let dx = -R; dx <= R; dx++) {
      const d = Math.hypot(dx, dz); if (d > R) continue;
      const cx = ccx + dx, cz = ccz + dz, k = `${cx},${cz}`;
      const c = this.chunks.get(k), rev = this.chunkRev.get(k) || 0;
      if (!c) missing++;
      if (c && c.cut === this.cutY && (c.xr || 0) === this.xray && c.rev >= rev) continue;
      const f = this.inflight.get(k);
      if (f && f.cut === this.cutY && (f.xr || 0) === this.xray && f.rev >= rev) continue;
      if (!c && this._nearPendingLayout(cx, cz)) continue; // wait for the building plan instead of generating twice
      const dot = d > 0 ? (dx * fwd.x + dz * fwd.z) / (d * Math.hypot(fwd.x, fwd.z) || 1) : 1;
      want.push({ cx, cz, k, rev, score: d - dot * 2.5 + (c ? 3 : 0) });
    }
    want.sort((a, b) => a.score - b.score);
    const pool = this.app.engine, n = pool.size, limit = n * 2;
    const ep = this.epoch, base = this.app.genParams();
    // Each worker owns scattered 4x4-chunk regions: decorating a chunk reads the terrain of the
    // chunks around it, which a worker caches, so neighbours should go to the same worker.
    const owner = (cx, cz) => n < 2 ? -1 : ((Math.imul(cx >> 2, 73856093) ^ Math.imul(cz >> 2, 19349663)) >>> 0) % n;
    const per = new Array(n).fill(0);
    for (const f of this.inflight.values()) if (f.w >= 0) per[f.w]++;
    const picked = [];
    for (const w of want) {
      if (this.inflight.size + picked.length >= limit) break;
      const o = owner(w.cx, w.cz);
      if (o >= 0 && per[o] >= 2) continue;
      if (o >= 0) per[o]++;
      picked.push([w, o]);
    }
    // idle workers with nothing of their own take the nearest leftovers
    for (const w of want) {
      if (this.inflight.size + picked.length >= limit) break;
      if (picked.some(([x]) => x === w)) continue;
      const free = per.findIndex(c => c === 0);
      if (free < 0) break;
      per[free]++;
      picked.push([w, free]);
    }
    for (const [w, o] of picked) {
      const job = { ...base, cx: w.cx, cz: w.cz, cutY: this.cutY, xray: this.xray, rev: w.rev, pieces: this._piecesFor(w.cx, w.cz) };
      this.inflight.set(w.k, { cut: this.cutY, xr: this.xray, rev: w.rev, w: o });
      pool.run('chunk', job, {
        target: o >= 0 ? pool.workers[o] : undefined,
        priority: -200 + w.score,
        alive: () => ep === this.epoch && Math.hypot(w.cx - Math.floor(this.camera.position.x / 16), w.cz - Math.floor(this.camera.position.z / 16)) <= R + 1,
      }).then(r => { this.inflight.delete(w.k); if (ep === this.epoch) this._addChunk(r); })
        .catch(e => { this.inflight.delete(w.k); if (!e.cancelled) console.warn('chunk', e); });
    }
    const total = Math.round(Math.PI * R * R);
    this.loadEl.textContent = missing > total * 0.1 ? `Loading terrain ${Math.round(100 * (1 - missing / total))}%` : '';
    this._updateMarkers();
  }

  _addChunk(r) {
    const g = new THREE.Group(); g.position.set(r.cx * 16, 0, r.cz * 16);
    r.meshes.forEach((m, layer) => {
      if (!m) return;
      const geo = new THREE.BufferGeometry();
      geo.setAttribute('position', new THREE.BufferAttribute(new Float32Array(m.p), 3));
      geo.setAttribute('uv', new THREE.BufferAttribute(new Float32Array(m.uv), 2));
      geo.setAttribute('color', new THREE.BufferAttribute(new Float32Array(m.c), 3));
      geo.setIndex(new THREE.BufferAttribute(m.i32 ? new Uint32Array(m.i) : new Uint16Array(m.i), 1));
      geo.computeBoundingSphere();
      const mesh = new THREE.Mesh(geo, this.mats[layer]);
      if (layer === 2) mesh.renderOrder = 1;
      if (layer === 3) mesh.renderOrder = 2;
      g.add(mesh);
    });
    const heights = new Int16Array(r.heights);
    const k = `${r.cx},${r.cz}`;
    const old = this.chunks.get(k);
    const cur = (x) => x.cut === this.cutY && (x.xr || 0) === this.xray;
    if (old && (old.rev > r.rev || (cur(old) && !cur(r)))) { this._dispose(g); return; } // a newer version is already shown
    if (old) this._dispose(old.group);
    this.chunks.set(k, { group: g, heights, cx: r.cx, cz: r.cz, cut: r.cut, xr: r.xray || 0, rev: r.rev });
    this.world.add(g);
    if (this._pendingDrop) {
      const p = this.camera.position, h = this.surfaceAt(p.x, p.z);
      if (h != null) { p.y = Math.max(h, this.dim === 0 ? 63 : h) + (this._dropHeight || 35); this._pendingDrop = false; }
    }
    for (const m of this.markers || []) if (!m.grounded) this._groundMarker(m);
  }

  // ---------- structure buildings (jigsaw layouts built in the workers) ----------
  _requestLayouts(items) {
    const p = this.camera.position, reach = this.renderDist * 16 + 160, ep = this.epoch;
    for (const it of items) {
      if (!JIGSAW.has(it.def.key)) continue;
      const k = `${it.def.key}|${it.x}|${it.z}`;
      if (this.layouts.has(k) || Math.hypot(it.x - p.x, it.z - p.z) > reach) continue;
      const entry = { key: it.def.key, x: it.x, z: it.z, pending: true, pieces: [] };
      this.layouts.set(k, entry);
      this.app.engine.run('layout', { ...this.app.genParams(), key: it.def.key, x: it.x - 8, z: it.z - 8 }, { priority: -900 })
        .then(res => {
          if (ep !== this.epoch) return;
          entry.pending = false;
          entry.pieces = (res.pieces || []).map(pc => ({ ...pc, adapt: res.adapt }));
          if (!entry.pieces.length) return;
          let bb = null;
          for (const pc of entry.pieces) { const q = pc.bb; bb = bb ? [Math.min(bb[0], q[0]), Math.min(bb[1], q[2]), Math.max(bb[2], q[3]), Math.max(bb[3], q[5])] : [q[0], q[2], q[3], q[5]]; }
          entry.bb = [bb[0] - 3, bb[1] - 3, bb[2] + 3, bb[3] + 3];
          // chunks already generated under this structure need rebuilding
          for (let cx = Math.floor((entry.bb[0] - 1) / 16); cx <= Math.floor((entry.bb[2] + 1) / 16); cx++)
            for (let cz = Math.floor((entry.bb[1] - 1) / 16); cz <= Math.floor((entry.bb[3] + 1) / 16); cz++) {
              const ck = `${cx},${cz}`;
              this.chunkRev.set(ck, (this.chunkRev.get(ck) || 0) + 1);
            }
          this._lastStream = 0;
        })
        .catch(e => { entry.pending = false; console.warn('layout', e); });
    }
  }
  _nearPendingLayout(cx, cz) {
    const x = cx * 16 + 8, z = cz * 16 + 8;
    for (const L of this.layouts.values()) if (L.pending && Math.abs(L.x - x) < 136 && Math.abs(L.z - z) < 136) return true;
    return false;
  }
  _piecesFor(cx, cz) {
    const x0 = cx * 16 - 1, x1 = cx * 16 + 16, z0 = cz * 16 - 1, z1 = cz * 16 + 16, out = [];
    for (const L of this.layouts.values()) {
      if (!L.bb || L.bb[0] > x1 || L.bb[2] < x0 || L.bb[1] > z1 || L.bb[3] < z0) continue;
      for (const pc of L.pieces) if (pc.bb[0] - 3 <= x1 && pc.bb[3] + 3 >= x0 && pc.bb[2] - 3 <= z1 && pc.bb[5] + 3 >= z0) out.push(pc);
    }
    return out;
  }

  setCut(y) {
    this._force = true;
    this.cutY = y;
    this._lastStream = 0;
  }
  /** X-ray: natural ground becomes a faint skin so what's buried shows: 0 off, 1 ores and
   *  structures, 2 structures only. */
  setXray(mode) {
    this._force = true;
    this.xray = Math.max(0, Math.min(2, +mode || 0));
    if (this.xrayEl) this.xrayEl.value = String(this.xray);
    this.hud?.classList.toggle('xray', this.xray > 0);
    this._lastStream = 0;
    this._xraySky();
  }
  _xraySky() {
    if (!this.skyColor || !this.scene.fog) return;
    const dark = new THREE.Color(0x0d1218);
    this.scene.background.copy(this.xray ? dark : this.skyColor);
    this.scene.fog.color.copy(this.xray ? dark : this.fogColor);
  }

  // ---------- structures as beacons ----------
  _updateMarkers() {
    const p = this.camera.position, R = this.renderDist * 16;
    if (this._markersAt && Math.hypot(p.x - this._markersAt[0], p.z - this._markersAt[1]) < R * 0.4) return;
    this._markersAt = [p.x, p.z];
    const app = this.app, s = app.state, ep = this.epoch;
    const size = Math.ceil(R * 2.4 / 512) * 512 + 512, x0 = Math.floor((p.x - size / 2) / 512) * 512, z0 = Math.floor((p.z - size / 2) / 512) * 512;
    const defs = STRUCTURES.filter(d => d.dim === s.dim && s.structs[d.key] && app.structAvailable(d));
    Promise.allSettled(defs.map(d => app.engine.run('structs', { ...app.genParams(), stype: d.t, x0, z0, size }, { priority: -1000 })
      .then(r => r.list.map(q => ({ def: d, x: q[0] + 8, z: q[1] + 8, extra: q[2] })))))
      .then(res => {
        if (ep !== this.epoch) return;
        const items = res.flatMap(r => r.status === 'fulfilled' ? r.value : []);
        const wp = app.map.worldPts.get(app.worldKey);
        if (wp && wp !== 'loading') {
          if (s.dim === 0 && wp.spawn && s.points.spawn) items.push({ def: WORLD_POINTS[0], x: wp.spawn[0], z: wp.spawn[1] });
          if (s.dim === 0 && wp.strongholds && s.points.stronghold) for (const q of wp.strongholds) items.push({ def: WORLD_POINTS[1], x: q[0], z: q[1] });
        }
        this._setMarkers(items);
        this._requestLayouts(items);
      });
  }
  _setMarkers(items) {
    for (const o of [...this.markerGroup.children]) { this.markerGroup.remove(o); o.geometry?.dispose(); }
    this.markers = [];
    const icons = new Map();
    for (const it of items) {
      const key = it.def.key + (it.extra ? 'z' : '');
      let mat = icons.get(key);
      if (!mat) {
        const cv = document.createElement('canvas'); cv.width = cv.height = 64;
        drawIcon(cv.getContext('2d'), it.def, 32, 32, 50, it.extra ? '#7d8b6a' : null);
        const t = new THREE.CanvasTexture(cv); t.colorSpace = THREE.SRGBColorSpace;
        mat = { icon: new THREE.SpriteMaterial({ map: t, depthTest: false, fog: false, sizeAttenuation: false }),
          beam: new THREE.MeshBasicMaterial({ color: new THREE.Color(it.def.color), transparent: true, opacity: 0.45, depthWrite: false, fog: false, blending: THREE.AdditiveBlending }) };
        icons.set(key, mat);
      }
      const sp = new THREE.Sprite(mat.icon); sp.scale.set(0.045, 0.045, 1); sp.renderOrder = 10;
      const beam = new THREE.Mesh(new THREE.BoxGeometry(0.6, 1, 0.6), mat.beam);
      const m = { ...it, sp, beam, grounded: false };
      sp.userData.marker = m; beam.userData.marker = m;
      this.markerGroup.add(sp, beam);
      this._groundMarker(m);
      this.markers.push(m);
    }
  }
  _groundMarker(m) {
    const h = this.surfaceAt(m.x, m.z);
    const y0 = h != null ? h + 1 : (this.dim === 0 ? 64 : 40);
    m.grounded = h != null;
    const top = y0 + 48;
    m.beam.position.set(m.x, (y0 + top) / 2, m.z); m.beam.scale.set(1, top - y0, 1);
    m.sp.position.set(m.x, top + 2, m.z);
  }

  _animate(t) {
    // gently pulse beams; show what the crosshair points at
    const pulse = 0.35 + 0.15 * Math.sin(t / 400);
    for (const m of this.markers || []) m.beam.material.opacity = pulse;
    if (t - (this._lastPick || 0) > 120) { this._lastPick = t; this._pickCenter(); }
    const p = this.camera.position;
    // camera looks along (-sin yaw, -cos yaw); Minecraft north is -Z
    const a = Math.atan2(-Math.sin(this.yaw), Math.cos(this.yaw));
    const dir = ['N', 'NE', 'E', 'SE', 'S', 'SW', 'W', 'NW'][((Math.round(a / (Math.PI / 4)) % 8) + 8) % 8];
    this.posEl.textContent = `X ${Math.floor(p.x)} · Y ${Math.floor(p.y)} · Z ${Math.floor(p.z)} · facing ${dir} · ${this.speed} b/s`;
  }
  _pickCenter() {
    if (!this.markers?.length) { this.targetEl.textContent = ''; return; }
    // nearest marker to the screen centre
    let best = null, bd = 0.06;
    const v = new THREE.Vector3();
    for (const m of this.markers) {
      v.copy(m.sp.position).project(this.camera);
      if (v.z > 1) continue;
      const d = Math.hypot(v.x, v.y * (1 / this.camera.aspect));
      if (d < bd) { bd = d; best = m; }
    }
    this.target = best;
    this.targetEl.innerHTML = best ? `<b>${best.def.name}${best.extra ? ' (zombie)' : ''}</b> ${best.x}, ${best.z} · ${Math.round(Math.hypot(best.x - this.camera.position.x, best.z - this.camera.position.z))} blocks` : '';
  }

  // ---------- movement & input ----------
  _applyLook() { this.camera.rotation.set(this.pitch, this.yaw, 0); }
  _move(dt) {
    const k = this.keys, f = (k.has('KeyW') || k.has('ArrowUp') ? 1 : 0) - (k.has('KeyS') || k.has('ArrowDown') ? 1 : 0) + this.joy.y;
    const r = (k.has('KeyD') || k.has('ArrowRight') ? 1 : 0) - (k.has('KeyA') || k.has('ArrowLeft') ? 1 : 0) + this.joy.x;
    const u = (k.has('Space') || this.btnUp ? 1 : 0) - (k.has('ShiftLeft') || k.has('ShiftRight') || this.btnDown ? 1 : 0);
    if (!f && !r && !u) return;
    const sp = this.speed * (k.has('ControlLeft') || k.has('ControlRight') ? 2.5 : 1) * dt;
    const sy = Math.sin(this.yaw), cy = Math.cos(this.yaw);
    const p = this.camera.position;
    p.x += (-sy * f + cy * r) * sp; p.z += (-cy * f - sy * r) * sp; p.y += u * sp;
    p.y = Math.max(-70, Math.min(420, p.y));
    this._pendingDrop = false;
  }
  _input() {
    const c = this.canvas;
    c.addEventListener('click', () => { if (!PERF.touch && document.pointerLockElement !== c) c.requestPointerLock?.()?.catch?.(() => {}); c.focus(); });
    document.addEventListener('pointerlockchange', () => { this.hint.classList.toggle('hidden', document.pointerLockElement === c); });
    document.addEventListener('mousemove', (e) => {
      if (document.pointerLockElement !== c) return;
      this.yaw -= e.movementX * 0.0025; this.pitch = Math.max(-1.55, Math.min(1.55, this.pitch - e.movementY * 0.0025)); this._applyLook();
    });
    // drag-to-look without pointer lock (desktop fallback)
    let drag = null;
    c.addEventListener('pointerdown', (e) => { if (e.pointerType === 'mouse' && document.pointerLockElement !== c) drag = { x: e.clientX, y: e.clientY }; });
    window.addEventListener('pointermove', (e) => { if (!drag) return; this.yaw -= (e.clientX - drag.x) * 0.004; this.pitch = Math.max(-1.55, Math.min(1.55, this.pitch - (e.clientY - drag.y) * 0.004)); drag = { x: e.clientX, y: e.clientY }; this._applyLook(); });
    window.addEventListener('pointerup', () => { drag = null; });
    window.addEventListener('keydown', (e) => {
      if (!this.active || e.target.closest?.('input, select, textarea')) return;
      if (['KeyW', 'KeyA', 'KeyS', 'KeyD', 'Space', 'ShiftLeft', 'ShiftRight', 'ControlLeft', 'ControlRight', 'ArrowUp', 'ArrowDown', 'ArrowLeft', 'ArrowRight'].includes(e.code)) { this.keys.add(e.code); e.preventDefault(); }
      if (e.code === 'KeyF') this.flyToTarget();
      if (e.code === 'KeyM') this.app.exitGameToMap();
      if (e.code === 'KeyX') this.setXray((this.xray + 1) % 3);
    });
    window.addEventListener('keyup', (e) => this.keys.delete(e.code));
    window.addEventListener('blur', () => this.keys.clear());
    c.addEventListener('wheel', (e) => { e.preventDefault(); this.speed = Math.max(4, Math.min(120, Math.round(this.speed * (e.deltaY > 0 ? 0.85 : 1.18)))); }, { passive: false });
    // touch: left half = move joystick, right half = look
    this.joy = { x: 0, y: 0 };
    const touches = new Map();
    c.addEventListener('touchstart', (e) => {
      for (const t of e.changedTouches) touches.set(t.identifier, { x0: t.clientX, y0: t.clientY, x: t.clientX, y: t.clientY, left: t.clientX < c.getBoundingClientRect().left + c.clientWidth / 2 });
      e.preventDefault();
    }, { passive: false });
    c.addEventListener('touchmove', (e) => {
      for (const t of e.changedTouches) {
        const s = touches.get(t.identifier); if (!s) continue;
        if (s.left) { this.joy.x = Math.max(-1, Math.min(1, (t.clientX - s.x0) / 60)); this.joy.y = Math.max(-1, Math.min(1, -(t.clientY - s.y0) / 60)); this._joyDot(s, t); }
        else { this.yaw -= (t.clientX - s.x) * 0.006; this.pitch = Math.max(-1.55, Math.min(1.55, this.pitch - (t.clientY - s.y) * 0.006)); this._applyLook(); }
        s.x = t.clientX; s.y = t.clientY;
      }
      e.preventDefault();
    }, { passive: false });
    const end = (e) => { for (const t of e.changedTouches) { const s = touches.get(t.identifier); if (s?.left) { this.joy.x = this.joy.y = 0; this.joyEl.classList.add('hidden'); } touches.delete(t.identifier); } };
    c.addEventListener('touchend', end); c.addEventListener('touchcancel', end);
  }
  _joyDot(s, t) {
    const r = this.el.getBoundingClientRect();
    this.joyEl.classList.remove('hidden');
    this.joyEl.style.left = (s.x0 - r.left - 50) + 'px'; this.joyEl.style.top = (s.y0 - r.top - 50) + 'px';
    this.joyEl.firstChild.style.transform = `translate(${this.joy.x * 30}px, ${-this.joy.y * 30}px)`;
  }
  flyToTarget() {
    const m = this.target; if (!m) return;
    const p = this.camera.position, h = this.surfaceAt(m.x, m.z) ?? 64;
    const dx = m.x - p.x, dz = m.z - p.z, d = Math.hypot(dx, dz) || 1;
    p.set(m.x - dx / d * 40, h + 30, m.z - dz / d * 40);
    this.yaw = Math.atan2(-dx, -dz); this.pitch = -0.5; this._applyLook();
  }

  _syncCutUI() {
    if (!this.cutR) return;
    const [lo, hi] = this.dim === -1 ? [0, 127] : this.dim === 1 ? [0, 255] : [-64, 319];
    this.cutR.min = lo; this.cutR.max = hi;
    if (+this.cutR.value < lo || +this.cutR.value > hi || !this._cutTouched) this.cutR.value = this.dim === 0 ? 40 : 60;
    this.cutV.textContent = this.cutR.value;
    if (this.cutY != null) this.setCut(this.cutOn.checked ? Math.min(hi, Math.max(lo, +this.cutR.value)) : null);
  }

  // ---------- HUD ----------
  status(t) { if (this.loadEl) this.loadEl.textContent = t; }
  _ui() {
    const hud = this.hud = el('div', 'g3d-hud hidden');
    hud.innerHTML = `
      <div class="g3d-cross"></div>
      <div class="g3d-target" data-r="target"></div>
      <div class="g3d-load" data-r="load"></div>
      <div class="g3d-pos" data-r="pos"></div>
      <div class="g3d-hint" data-r="hint">${PERF.touch ? 'Left thumb: move · right thumb: look · ▲▼ fly up/down' : 'Click to look around · <kbd>W</kbd><kbd>A</kbd><kbd>S</kbd><kbd>D</kbd> move · <kbd>Space</kbd>/<kbd>Shift</kbd> up/down · <kbd>Ctrl</kbd> faster · scroll = speed · <kbd>F</kbd> fly to the structure in your sights · <kbd>X</kbd> X-ray · <kbd>M</kbd> map · <kbd>Esc</kbd> release'}</div>
      <div class="g3d-btns">
        <button data-r="up" aria-label="Fly up">▲</button><button data-r="down" aria-label="Fly down">▼</button>
      </div>
      <div class="g3d-joy hidden" data-r="joy"><span></span></div>
      <div class="g3d-panel">
        <button class="g3d-toggle" type="button" data-r="tog">⚙ Options ▾</button>
        <label>View distance <select data-r="dist"></select></label>
        <button class="btn" data-r="birds">Bird's-eye</button>
        <button class="btn" data-r="center">Map centre</button>
        <button class="btn" data-r="go" title="Fly to the structure in your sights (F)">Go to target</button>
        <label class="g3d-xray" title="See through the ground: ores, lava, caves and buried structures (X cycles)">X-ray <select data-r="xray"><option value="0">Off</option><option value="1">Ores &amp; structures</option><option value="2">Structures only</option></select></label>
        <label class="g3d-cut"><span><input type="checkbox" data-r="cutOn"> Cut away above Y <b data-r="cutV"></b></span><input type="range" data-r="cut" step="1"></label>
        <button class="btn" data-r="map" title="Back to the map at this spot (M)">Map</button>
      </div>`;
    this.el.appendChild(hud);
    const q = (r) => hud.querySelector(`[data-r="${r}"]`);
    this.targetEl = q('target'); this.loadEl = q('load'); this.posEl = q('pos'); this.hint = q('hint'); this.joyEl = q('joy');
    // on phones the options fold away so they don't cover the world
    const panel = hud.querySelector('.g3d-panel'), tog = q('tog');
    const setTog = () => { tog.textContent = panel.classList.contains('collapsed') ? '⚙ Options ▾' : '⚙ Options ▴'; };
    tog.onclick = () => { panel.classList.toggle('collapsed'); setTog(); };
    if (matchMedia('(max-width: 860px)').matches) panel.classList.add('collapsed');
    setTog();
    const dist = q('dist');
    for (const d of [4, 6, 8, 10, 12, 16, 20]) { const o = document.createElement('option'); o.value = d; o.textContent = `${d} chunks`; dist.append(o); }
    dist.value = this.renderDist;
    dist.onchange = () => { this.renderDist = +dist.value; this.scene.fog.near = this.renderDist * 16 * 0.55; this.scene.fog.far = this.renderDist * 16 * 0.98; this.camera.far = this.renderDist * 16 * 1.2; this.camera.updateProjectionMatrix(); this._markersAt = null; };
    q('birds').onclick = () => { this.camera.position.y = Math.max(this.camera.position.y, this.dim === 0 ? 230 : 150); this.pitch = -1.1; this._applyLook(); };
    q('center').onclick = () => this.teleport(this.app.map.cx, this.app.map.cz);
    q('go').onclick = () => this.flyToTarget();
    q('map').onclick = () => this.app.exitGameToMap();
    this.xrayEl = q('xray'); this.xrayEl.onchange = () => this.setXray(+this.xrayEl.value);
    this.cutOn = q('cutOn'); this.cutR = q('cut'); this.cutV = q('cutV');
    let ct = 0;
    const applyCut = () => { this.cutV.textContent = this.cutR.value; clearTimeout(ct); ct = setTimeout(() => this.setCut(this.cutOn.checked ? +this.cutR.value : null), 250); };
    this.cutR.oninput = () => { if (!this.cutOn.checked) { this.cutOn.checked = true; } applyCut(); };
    this.cutOn.onchange = () => {
      if (this.cutOn.checked && !this._cutTouched) { const h = this.surfaceAt(this.camera.position.x, this.camera.position.z); if (h != null) this.cutR.value = Math.round(h - 12); }
      this._cutTouched = true; applyCut();
    };
    this._syncCutUI();
    const hold = (b, prop) => { b.addEventListener('pointerdown', (e) => { this[prop] = true; e.preventDefault(); }); for (const ev of ['pointerup', 'pointerleave', 'pointercancel']) b.addEventListener(ev, () => { this[prop] = false; }); };
    hold(q('up'), 'btnUp'); hold(q('down'), 'btnDown');
  }
}
