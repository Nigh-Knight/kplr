// Only these application files may enter Cache Storage. Never cache a vault request.
// Build replaces this source template with a content-derived release key and exact asset list.
const CACHE = 'kplr-shell-v2';
const ASSETS = [
  './index.html', './styles.css', './app.js', './safety.js', './icon-map.js', './manifest.webmanifest',
  './materials/app-192.png', './pkg/kplr_wasm.js', './pkg/kplr_wasm_bg.wasm'
];
const ROOT = new URL('./', self.location.href);
const ALLOWED = new Set(ASSETS.map((path) => new URL(path, ROOT).href));
const INDEX = new URL('./index.html', ROOT).href;

let userSafeUpgrade = false;
self.addEventListener('message', event => {
  if (event.data?.type !== 'KPLR_ACTIVATE_WHEN_IDLE') return;
  event.waitUntil((async () => {
    const windows = await self.clients.matchAll({type:'window',includeUncontrolled:true});
    const safe = await Promise.all(windows.map(client => new Promise(resolve => {
      const channel = new MessageChannel();
      const timer = setTimeout(() => {channel.port1.close();resolve(false);},3000);
      channel.port1.onmessage = message => {clearTimeout(timer);channel.port1.close();resolve(message.data?.safe===true);};
      client.postMessage({type:'KPLR_UPDATE_IDLE_QUERY'},[channel.port2]);
    })));
    const activating = windows.length > 0 && safe.every(Boolean);
    event.ports[0]?.postMessage({activating});
    if (activating) { userSafeUpgrade = true; await self.skipWaiting(); }
  })());
});
self.addEventListener('install', (event) => {
  // An incomplete build must not replace a previously usable offline shell.
  event.waitUntil(caches.open(CACHE).then((cache) => cache.addAll(ASSETS)));
});
self.addEventListener('activate', (event) => {
  event.waitUntil(caches.keys().then((keys) => Promise.all(keys.filter((key) => (key.startsWith('kplr-shell-') || key.startsWith('kepler-shell-')) && key !== CACHE).map((key) => caches.delete(key)))).then(() => userSafeUpgrade ? self.clients.claim() : undefined));
});
self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== ROOT.origin || url.search || request.headers.has('Authorization') || request.headers.has('Range')) return;
  // Chromium can retain navigation fragments in service-worker request URLs.
  url.hash = '';
  const key = url.href === ROOT.href ? INDEX : url.href;
  if (!ALLOWED.has(key)) return;
  event.respondWith(caches.open(CACHE).then(async (cache) => {
    const hit = await cache.match(key);
    // Pages redirects /index.html to /. A cached followed-redirect response
    // cannot satisfy a navigation request whose redirect mode is manual.
    // Re-wrap the cached body/headers without the fetch redirect provenance.
    if (hit) return hit.redirected ? new Response(hit.body, {
      status: hit.status, statusText: hit.statusText, headers: hit.headers
    }) : hit;
    // No opportunistic cache writes: only install's named assets can be stored.
    return fetch(request);
  }));
});
