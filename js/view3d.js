// 3D terrain view (three.js). Builds a patchwork heightfield around a centre point.
import * as THREE from 'three';
import { OrbitControls } from '../vendor/OrbitControls.js';
import { STRUCTURES } from './data.js';
import { drawIcon } from './map2d.js';
import { PERF } from './perf.js';

const PATCHES = 4;      // PATCHES x PATCHES meshes, generated in parallel
const PV = 65;          // vertices per patch side

export class View3D {
  constructor(container, app) {
    this.app = app; this.el = container;
    this.renderer = new THREE.WebGLRenderer({ antialias: true, powerPreference: 'high-performance' });
    this.renderer.setPixelRatio(Math.min(PERF.pixelRatio3d, window.devicePixelRatio || 1));
    this.renderer.shadowMap.enabled = PERF.shadowMap > 0; this.renderer.shadowMap.type = THREE.PCFSoftShadowMap;
    this.renderer.toneMapping = THREE.ACESFilmicToneMapping; this.renderer.toneMappingExposure = 1.05;
    container.appendChild(this.renderer.domElement);
    this.scene = new THREE.Scene();
    this.camera = new THREE.PerspectiveCamera(55, 1, 2, 40000);
    this.controls = new OrbitControls(this.camera, this.renderer.domElement);
    this.controls.enableDamping = true; this.controls.dampingFactor = 0.08; this.controls.maxPolarAngle = Math.PI * 0.495;
    this.controls.screenSpacePanning = false;
    this.hemi = new THREE.HemisphereLight(0xcfe8ff, 0x3a3020, 0.9); this.scene.add(this.hemi);
    this.sun = new THREE.DirectionalLight(0xfff1d6, 2.2); this.sun.castShadow = true;
    this.sun.shadow.mapSize.set(PERF.shadowMap || 512, PERF.shadowMap || 512); this.sun.shadow.bias = -0.0004; this.sun.shadow.normalBias = 1.5;
    this.scene.add(this.sun); this.scene.add(this.sun.target);
    this.group = new THREE.Group(); this.scene.add(this.group);
    this.markers = new THREE.Group(); this.scene.add(this.markers);
    this.raycaster = new THREE.Raycaster();
    this.active = false; this.buildId = 0;
    new ResizeObserver(() => this.resize()).observe(container);
    this.resize();
    this.renderer.domElement.addEventListener('pointermove', e => this._hover(e));
    // render only while something changes (saves battery on phones)
    this.needsRender = true;
    this.controls.addEventListener('change', () => { this.needsRender = true; });
    const tick = () => { requestAnimationFrame(tick); if (!this.active || document.hidden) return; const moving = this.controls.update(); if (!moving && !this.needsRender) return; this.needsRender = false; this.renderer.render(this.scene, this.camera); };
    tick();
  }
  resize() {
    const r = this.el.getBoundingClientRect(); if (!r.width) return;
    this.needsRender = true; this.renderer.setSize(r.width, r.height); this.camera.aspect = r.width / r.height; this.camera.updateProjectionMatrix();
  }
  setActive(a) { this.active = a; this.needsRender = true; if (a) this.resize(); }

  clear() {
    for (const g of [this.group, this.markers]) {
      for (const o of [...g.children]) { g.remove(o); o.geometry?.dispose(); if (o.material) { o.material.map?.dispose(); o.material.dispose(); } }
    }
    this.patches = [];
  }

  /** Build terrain centred on (cx, cz). opts: step4 (1:4 cells per vertex), exag, detail, water */
  async build(cx, cz, opts) {
    const id = ++this.buildId, app = this.app, dim = app.state.dim;
    this.clear(); this.opts = opts; this.dim = dim;
    const step = opts.step4 * 4;                       // blocks between vertices
    const patchBlocks = (PV - 1) * step, total = patchBlocks * PATCHES;
    const x0 = Math.round((cx - total / 2) / 16) * 16, z0 = Math.round((cz - total / 2) / 16) * 16;
    this.origin = [x0, z0]; this.total = total; this.step = step;
    this.center = new THREE.Vector3(x0 + total / 2, 0, z0 + total / 2);
    this.seedNoise = makeNoise(hashStr(app.state.seed + '|' + dim));
    this._setupAtmosphere(dim, total);
    this.patches = [];
    app.set3DStatus(`Generating terrain… 0/${PATCHES * PATCHES}`);
    let done = 0;
    const jobs = [];
    for (let pz = 0; pz < PATCHES; pz++) for (let px = 0; px < PATCHES; px++) {
      const job = { ...app.genParams(), x0: x0 + px * patchBlocks, z0: z0 + pz * patchBlocks, n: PV, step4: opts.step4 };
      const prio = Math.hypot(px - 1.5, pz - 1.5) - 10;
      jobs.push(app.engine.run('heights', job, { priority: prio, alive: () => id === this.buildId }).then(res => {
        if (id !== this.buildId) return;
        const patch = this._makePatch(job, res); this.patches.push(patch);
        done++; app.set3DStatus(done < PATCHES * PATCHES ? `Generating terrain… ${done}/${PATCHES * PATCHES}` : '');
      }));
    }
    // frame the camera immediately so the user sees patches arrive
    if (!opts.keepCamera || !this._framed) this._frame(total);
    await Promise.allSettled(jobs);
    if (id !== this.buildId) return;
    this._water(dim, x0, z0, total);
    this._buildMarkers(id);
  }

  _frame(total) {
    const c = this.center, h = this.dim === 0 ? 90 : this.dim === 1 ? 60 : 70;
    this.controls.target.set(c.x, h, c.z);
    this.camera.position.set(c.x + total * 0.35, h + total * 0.38, c.z + total * 0.55);
    this.camera.far = total * 6; this.camera.updateProjectionMatrix(); this.controls.update(); this._framed = true;
  }

  _setupAtmosphere(dim, total) {
    const sky = dim === 0 ? 0x9cc8f0 : dim === -1 ? 0x3a0d08 : 0x0c0814;
    this.scene.background = new THREE.Color(sky);
    this.scene.fog = new THREE.Fog(sky, total * 0.9, total * 2.6);
    this.hemi.color.set(dim === 0 ? 0xcfe8ff : dim === -1 ? 0xff9a6a : 0xb9a6ff);
    this.hemi.groundColor.set(dim === 0 ? 0x3a3020 : dim === -1 ? 0x400a00 : 0x100820);
    this.hemi.intensity = dim === 0 ? 0.9 : 1.1;
    this.sun.intensity = dim === 0 ? 2.2 : dim === -1 ? 0.9 : 1.0;
    this.sun.color.set(dim === -1 ? 0xffb07a : 0xfff1d6);
    const c = this.center; this.sun.position.set(c.x - total * 0.4, total * 0.7, c.z - total * 0.25); this.sun.target.position.copy(c);
    const sc = this.sun.shadow.camera; const half = total * 0.65;
    sc.left = -half; sc.right = half; sc.top = half; sc.bottom = -half; sc.near = 1; sc.far = total * 2.5; sc.updateProjectionMatrix();
  }

  heightOf(raw, x, z) {
    const o = this.opts, dim = this.dim;
    if (dim === 0) {
      let h = raw;
      if (o.detail) {
        const above = Math.max(0, h - 62);
        const amp = 1.5 + Math.min(1, above / 60) * 9;
        h += (fbm(this.seedNoise, x / 90, z / 90, 4) - 0.5) * amp * 2 + (fbm(this.seedNoise, x / 22, z / 22, 2) - 0.5) * amp * 0.5;
      }
      return 63 + (h - 63) * o.exag;
    }
    if (dim === 1) {
      if (raw <= 0) return -60;
      let h = raw; if (o.detail) h += (fbm(this.seedNoise, x / 40, z / 40, 3) - 0.5) * 6;
      return h * o.exag * 0.6;
    }
    // Nether: synthesised (cubiomes has no Nether surface model)
    const n1 = fbm(this.seedNoise, x / 140, z / 140, 4), n2 = fbm(this.seedNoise, x / 35 + 99, z / 35, 3);
    const h = 31 + Math.max(0, (n1 - 0.38)) * 150 + n2 * 18 - 6;
    return 31 + (h - 31) * o.exag;
  }

  _makePatch(job, res) {
    const n = job.n, step = this.step, app = this.app, dim = this.dim;
    const H = res.heights ? new Float32Array(res.heights) : null, ids = new Int32Array(res.ids);
    const geo = new THREE.PlaneGeometry((n - 1) * step, (n - 1) * step, n - 1, n - 1);
    geo.rotateX(-Math.PI / 2);
    const pos = geo.attributes.position, col = new Float32Array(pos.count * 3);
    const hs = new Float32Array(n * n);
    for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) {
      const x = job.x0 + i * step, z = job.z0 + j * step;
      hs[j * n + i] = this.heightOf(H ? H[j * n + i] : 0, x, z);
    }
    const c = new THREE.Color(), stone = new THREE.Color(0x7d7f80), snow = new THREE.Color(0xf4f7fb), sand = new THREE.Color(0xc9b98a);
    for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) {
      const k = j * n + i, y = hs[k];
      pos.setXYZ(k, job.x0 + i * step + (n - 1) * step / 2 - (n - 1) * step / 2, y, job.z0 + j * step);
      const id = ids[k]; const rgb = app.biomeColor(id);
      c.setRGB(rgb[0] / 255, rgb[1] / 255, rgb[2] / 255, THREE.SRGBColorSpace);
      // slope from neighbours
      const hl = hs[j * n + Math.max(0, i - 1)], hr = hs[j * n + Math.min(n - 1, i + 1)], hu = hs[Math.max(0, j - 1) * n + i], hd = hs[Math.min(n - 1, j + 1) * n + i];
      const slope = Math.hypot(hr - hl, hd - hu) / (2 * step);
      if (dim === 0) {
        const raw = H ? H[k] : 63;
        if (raw < 62) c.lerp(sand, 0.35).multiplyScalar(0.8);
        if (slope > 0.9) c.lerp(stone, Math.min(0.85, (slope - 0.9) * 1.2));
        if (raw > 175) c.lerp(snow, Math.min(0.9, (raw - 175) / 50));
      } else if (dim === 1) {
        if ((H ? H[k] : 0) <= 0) c.setRGB(0.02, 0.02, 0.04);
        else c.lerp(new THREE.Color(0xdcdca0), 0.55);
      } else {
        if (slope > 0.8) c.lerp(new THREE.Color(0x5a1a1a), 0.5);
      }
      col[k * 3] = c.r; col[k * 3 + 1] = c.g; col[k * 3 + 2] = c.b;
    }
    // PlaneGeometry centred at 0: position vertices absolutely instead
    for (let j = 0; j < n; j++) for (let i = 0; i < n; i++) { const k = j * n + i; pos.setX(k, job.x0 + i * step); pos.setZ(k, job.z0 + j * step); }
    geo.setAttribute('color', new THREE.BufferAttribute(col, 3));
    geo.computeVertexNormals(); geo.computeBoundingSphere(); geo.computeBoundingBox();
    const blocks = this.opts.blocks;
    const mat = new THREE.MeshStandardMaterial({ vertexColors: true, roughness: 0.95, metalness: 0, flatShading: this.opts.flat || blocks, side: blocks ? THREE.DoubleSide : THREE.FrontSide });
    const mesh = new THREE.Mesh(blocks ? this._blockGeometry(job, hs, col) : geo, mat); mesh.castShadow = true; mesh.receiveShadow = true;
    if (blocks) geo.dispose();
    mesh.userData = { job, ids, hs, n };
    this.group.add(mesh); this.needsRender = true;
    return mesh;
  }

  /** Block layer: each sample becomes a cube column (one cell wide, heights stepped by the
   *  same size), with walls where neighbours differ and a skirt round the edge of the area. */
  _blockGeometry(job, hs, col) {
    const n = job.n, step = this.step, [ox, oz] = this.origin, total = this.total;
    const unit = step, base = this.dim === 0 ? 63 : 0;
    const q = (h) => base + Math.round((h - base) / unit) * unit;
    const hq = new Float32Array(n * n); for (let k = 0; k < n * n; k++) hq[k] = q(hs[k]);
    const floor = (this.dim === 0 ? 63 - 48 * this.opts.exag : -8);
    const P = [], N = [], C = [], half = step / 2;
    const quad = (a, b, c, d, nx, ny, nz, r, g, bl) => {
      for (const v of [a, b, c, a, c, d]) { P.push(v[0], v[1], v[2]); N.push(nx, ny, nz); C.push(r, g, bl); }
    };
    const lastX = job.x0 + (n - 1) * step >= ox + total, lastZ = job.z0 + (n - 1) * step >= oz + total;
    const ni = lastX ? n : n - 1, nj = lastZ ? n : n - 1;
    for (let j = 0; j < nj; j++) for (let i = 0; i < ni; i++) {
      const k = j * n + i, y = hq[k], x = job.x0 + i * step, z = job.z0 + j * step;
      const r = col[k * 3], g = col[k * 3 + 1], b = col[k * 3 + 2], sr = r * 0.72, sg = g * 0.72, sb = b * 0.72;
      const x0 = x - half, x1 = x + half, z0 = z - half, z1 = z + half;
      quad([x0, y, z0], [x0, y, z1], [x1, y, z1], [x1, y, z0], 0, 1, 0, r, g, b);
      // wall to the +x neighbour (or the area's edge)
      const yx = i + 1 < n && !(lastX && i === n - 1) ? hq[k + 1] : floor;
      if (yx < y) quad([x1, y, z0], [x1, y, z1], [x1, yx, z1], [x1, yx, z0], 1, 0, 0, sr, sg, sb);
      else if (yx > y) { const k2 = k + 1; quad([x1, yx, z1], [x1, yx, z0], [x1, y, z0], [x1, y, z1], -1, 0, 0, col[k2 * 3] * 0.72, col[k2 * 3 + 1] * 0.72, col[k2 * 3 + 2] * 0.72); }
      const yz = j + 1 < n && !(lastZ && j === n - 1) ? hq[k + n] : floor;
      if (yz < y) quad([x1, y, z1], [x0, y, z1], [x0, yz, z1], [x1, yz, z1], 0, 0, 1, sr * 0.9, sg * 0.9, sb * 0.9);
      else if (yz > y) { const k2 = k + n; quad([x0, yz, z1], [x1, yz, z1], [x1, y, z1], [x0, y, z1], 0, 0, -1, col[k2 * 3] * 0.65, col[k2 * 3 + 1] * 0.65, col[k2 * 3 + 2] * 0.65); }
      // skirt on the area's -x / -z edges
      if (i === 0 && job.x0 <= ox) quad([x0, y, z1], [x0, y, z0], [x0, floor, z0], [x0, floor, z1], -1, 0, 0, sr, sg, sb);
      if (j === 0 && job.z0 <= oz) quad([x0, y, z0], [x1, y, z0], [x1, floor, z0], [x0, floor, z0], 0, 0, -1, sr * 0.9, sg * 0.9, sb * 0.9);
    }
    const g = new THREE.BufferGeometry();
    g.setAttribute('position', new THREE.Float32BufferAttribute(P, 3));
    g.setAttribute('normal', new THREE.Float32BufferAttribute(N, 3));
    g.setAttribute('color', new THREE.Float32BufferAttribute(C, 3));
    g.computeBoundingSphere(); g.computeBoundingBox();
    return g;
  }

  _water(dim, x0, z0, total) {
    if (!this.opts.water) return;
    let y, color, opacity, emissive = 0x000000;
    if (dim === 0) { y = 62.6; color = 0x2d6fc2; opacity = 0.78; }
    else if (dim === -1) { y = 31.2; color = 0xff5a00; opacity = 0.95; emissive = 0xff3a00; }
    else return;
    const geo = new THREE.PlaneGeometry(total, total); geo.rotateX(-Math.PI / 2);
    const mat = new THREE.MeshStandardMaterial({ color, transparent: true, opacity, roughness: 0.25, metalness: 0.1, emissive, emissiveIntensity: dim === -1 ? 0.7 : 0 });
    const m = new THREE.Mesh(geo, mat); m.position.set(x0 + total / 2, y, z0 + total / 2); m.receiveShadow = true;
    this.group.add(m); this.needsRender = true;
  }

  sampleHeight(x, z) {
    for (const p of this.patches) {
      const { job, hs, n } = p.userData; const span = (n - 1) * this.step;
      if (x < job.x0 || z < job.z0 || x > job.x0 + span || z > job.z0 + span) continue;
      const fi = (x - job.x0) / this.step, fj = (z - job.z0) / this.step;
      const i = Math.min(n - 2, Math.floor(fi)), j = Math.min(n - 2, Math.floor(fj)), u = fi - i, v = fj - j;
      return (hs[j * n + i] * (1 - u) + hs[j * n + i + 1] * u) * (1 - v) + (hs[(j + 1) * n + i] * (1 - u) + hs[(j + 1) * n + i + 1] * u) * v;
    }
    return 64;
  }

  async _buildMarkers(id) {
    const app = this.app, s = app.state, [x0, z0] = this.origin, total = this.total;
    const items = [];
    if (app.structuresAllowed()) {
      const defs = STRUCTURES.filter(d => d.dim === s.dim && s.structs[d.key] && app.structAvailable(d));
      const res = await Promise.allSettled(defs.map(d => app.engine.run('structs', { ...app.genParams(), stype: d.t, x0, z0, size: total }, { priority: -5 }).then(r => r.list.map(p => ({ def: d, x: p[0] + 8, z: p[1] + 8, extra: p[2] })))));
      for (const r of res) if (r.status === 'fulfilled') items.push(...r.value);
    }
    const wp = app.map.worldPts.get(app.worldKey);
    if (wp && wp !== 'loading') {
      const { WORLD_POINTS } = await import('./data.js');
      const inside = ([x, z]) => x >= x0 && z >= z0 && x < x0 + total && z < z0 + total;
      if (s.dim === 0 && wp.spawn && s.points.spawn && inside(wp.spawn)) items.push({ def: WORLD_POINTS[0], x: wp.spawn[0], z: wp.spawn[1] });
      if (s.dim === 0 && wp.strongholds && s.points.stronghold && app.structuresAllowed()) for (const p of wp.strongholds) if (inside(p)) items.push({ def: WORLD_POINTS[1], x: p[0], z: p[1] });
      if (s.dim === 1 && wp.gateways && s.points.gateway_ring && app.structuresAllowed()) for (const p of wp.gateways) if (inside(p)) items.push({ def: WORLD_POINTS[2], x: p[0], z: p[1] });
    }
    if (id !== this.buildId) return;
    const texCache = new Map();
    const scale = Math.max(24, total / 55);
    for (const it of items) {
      const key = it.def.key + (it.extra ? 'z' : '');
      let tex = texCache.get(key);
      if (!tex) {
        const cv = document.createElement('canvas'); cv.width = cv.height = 96;
        const ctx = cv.getContext('2d'); drawIcon(ctx, it.def, 48, 40, 60, it.extra ? '#7d8b6a' : null);
        ctx.strokeStyle = 'rgba(255,255,255,0.9)'; ctx.lineWidth = 3; ctx.beginPath(); ctx.moveTo(48, 72); ctx.lineTo(48, 94); ctx.stroke();
        tex = new THREE.CanvasTexture(cv); tex.colorSpace = THREE.SRGBColorSpace; texCache.set(key, tex);
      }
      const sp = new THREE.Sprite(new THREE.SpriteMaterial({ map: tex, depthTest: true, sizeAttenuation: true, fog: false }));
      const y = this.sampleHeight(it.x, it.z);
      sp.position.set(it.x, Math.max(y, this.dim === 0 ? 63 : y) + scale * 0.5, it.z); sp.scale.set(scale, scale, 1);
      sp.center.set(0.5, 0.02);
      sp.userData = it;
      this.markers.add(sp);
    }
    this.needsRender = true;
  }

  _hover(e) {
    if (!this.patches?.length) return;
    const r = this.renderer.domElement.getBoundingClientRect();
    const v = new THREE.Vector2(((e.clientX - r.left) / r.width) * 2 - 1, -((e.clientY - r.top) / r.height) * 2 + 1);
    this.raycaster.setFromCamera(v, this.camera);
    const mh = this.raycaster.intersectObjects(this.markers.children, false)[0];
    if (mh) { const it = mh.object.userData; this.app.on3DHover({ wx: it.x, wz: it.z, marker: it }); return; }
    const hit = this.raycaster.intersectObjects(this.group.children.filter(o => o.userData.ids), false)[0];
    if (!hit) { this.app.on3DHover(null); return; }
    const { job, ids, n } = hit.object.userData;
    const i = Math.round((hit.point.x - job.x0) / this.step), j = Math.round((hit.point.z - job.z0) / this.step);
    const id = ids[Math.max(0, Math.min(n - 1, j)) * n + Math.max(0, Math.min(n - 1, i))];
    this.app.on3DHover({ wx: Math.floor(hit.point.x), wz: Math.floor(hit.point.z), biome: id, y: this._rawY(hit.point.y) });
  }
  _rawY(y) { const o = this.opts; if (this.dim === 0) return Math.round(63 + (y - 63) / o.exag); if (this.dim === 1) return Math.round(y / (o.exag * 0.6)); return Math.round(31 + (y - 31) / o.exag); }
}

// --- tiny seeded value noise for visual detail ---
function hashStr(s) { let h = 2166136261; for (let i = 0; i < s.length; i++) { h ^= s.charCodeAt(i); h = Math.imul(h, 16777619); } return h >>> 0; }
function makeNoise(seed) {
  const p = new Uint8Array(512); const perm = [...Array(256).keys()];
  let s = seed || 1; const rnd = () => (s = Math.imul(s ^ (s >>> 15), 2246822519) ^ Math.imul(s ^ (s >>> 13), 3266489917), (s >>> 0) / 4294967296);
  for (let i = 255; i > 0; i--) { const j = Math.floor(rnd() * (i + 1)); [perm[i], perm[j]] = [perm[j], perm[i]]; }
  for (let i = 0; i < 512; i++) p[i] = perm[i & 255];
  return p;
}
function vnoise(p, x, y) {
  const xi = Math.floor(x), yi = Math.floor(y), xf = x - xi, yf = y - yi;
  const h = (a, b) => p[(p[a & 255] + b) & 511] / 255;
  const u = xf * xf * (3 - 2 * xf), v = yf * yf * (3 - 2 * yf);
  const a = h(xi, yi), b = h(xi + 1, yi), c = h(xi, yi + 1), d = h(xi + 1, yi + 1);
  return (a * (1 - u) + b * u) * (1 - v) + (c * (1 - u) + d * u) * v;
}
function fbm(p, x, y, oct) { let s = 0, a = 0.5, f = 1, t = 0; for (let i = 0; i < oct; i++) { s += vnoise(p, x * f, y * f) * a; t += a; a *= 0.5; f *= 2.03; } return s / t; }
