// Offline cache: app shell is cache-first (versioned); the page itself is network-first.
const VERSION = 'seedscape-v12';
// The 2D map works offline from the first visit. The 3D engine (three.js, engine.wasm and friends,
// ~1.5 MB) is cached the first time 3D is actually used, so a quick look doesn't download it.
const SHELL = [
  './', 'index.html', 'css/style.css', 'css/mc.css', 'fonts/seedscape-pixel.ttf', 'seedmap.wasm', 'manifest.webmanifest',
  'js/app.js', 'js/panels.js', 'js/theme.js', 'js/engine.js', 'js/worker.js', 'js/map2d.js', 'js/data.js', 'js/perf.js', 'js/mobile.js',
  'js/finder.js', 'js/sandbox.js', 'js/searchrun.js', 'icons/icon-192.png', 'icons/icon-512.png',
];
self.addEventListener('install', (e) => {
  e.waitUntil(caches.open(VERSION).then(c => c.addAll(SHELL)).then(() => self.skipWaiting()));
});
self.addEventListener('activate', (e) => {
  e.waitUntil(caches.keys().then(keys => Promise.all(keys.filter(k => k !== VERSION).map(k => caches.delete(k)))).then(() => self.clients.claim()));
});
self.addEventListener('fetch', (e) => {
  const req = e.request;
  if (req.method !== 'GET' || new URL(req.url).origin !== location.origin) return;
  if (req.mode === 'navigate') {
    e.respondWith(fetch(req).then(r => { const copy = r.clone(); caches.open(VERSION).then(c => c.put('index.html', copy)); return r; })
      .catch(() => caches.match('index.html')));
    return;
  }
  e.respondWith(caches.match(req, { ignoreSearch: true }).then(hit => hit || fetch(req).then(r => {
    if (r.ok) { const copy = r.clone(); caches.open(VERSION).then(c => c.put(req, copy)); }
    return r;
  })));
});
