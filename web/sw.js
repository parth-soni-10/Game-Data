// Game Hours service worker: keeps the app shell available offline.
//
// VERSION is the build stamp. `node scripts/stamp-sw.mjs` writes it from the
// Cargo version plus a hash of every file in web/, so a web change gives the
// browser new sw.js bytes, installs this worker, removes the old cache and
// takes over open pages.

const VERSION = '2.20.0-e3c57826faba';
const CACHE = `gamehours-shell-${VERSION}`;
const SHELL = [
  '/index.html',
  '/login.html',
  '/dashboard.html',
  '/leaderboard.html',
  '/privacy.html',
  '/about.html',
  '/contact.html',
  '/changelog.html',
  '/compare.html',
  '/css/hashed/site.b0ab026f5575.css',
  '/css/hashed/recap.3183af879667.css',
  '/css/hashed/extras.f65722052714.css',
  '/css/hashed/leaderboard.f1db16a8ec4a.css',
  '/js/hashed/site.5fcca4a8fa8b.js',
  '/js/hashed/suggest.0c8ecf699cc2.js',
  '/js/hashed/tooltip.6bf1af5e540f.js',
  '/js/hashed/login.7d3dd5cac71a.js',
  '/js/hashed/dashboard.1e5d7d228dac.js',
  '/js/hashed/insights.53b2e5d4d6ab.js',
  '/js/hashed/friends.9fe9ea523277.js',
  '/js/hashed/recap-image.c1bae8f8419b.js',
  '/js/hashed/store-links.573d55457561.js',
  '/js/hashed/duration.77b66e4131f8.js',
  '/js/hashed/stats.ebfe05d0fe1f.js',
  '/js/hashed/i18n.006b45bcc063.js',
  '/js/hashed/leaderboard.55a932f03ff8.js',
  '/js/hashed/pwa.592c9f5a5429.js',
  '/js/hashed/changelog.5d138b5d4664.js',
  '/js/hashed/week-export.d7805339301e.js',
  '/i18n/en.json',
  '/manifest.webmanifest',
  '/assets/icon-192.png',
  '/assets/icon-512.png',
  '/assets/icon.svg',
  '/favicon.ico',
  '/apple-touch-icon.png',
  '/assets/icon-256.png',
  '/assets/video/gamehours-film-poster-720.webp',
  '/assets/video/gamehours-film-poster.webp',
  '/assets/fonts/space-grotesk.woff2',
  '/assets/fonts/plex-mono-400.woff2',
  '/assets/fonts/plex-mono-500.woff2',
  '/assets/icons/hugeicons.svg',
  '/assets/icons/solar.svg',
];

// Clean page URLs used in links and the manifest map to cached HTML files
// when the network is offline.
const NAV_ALIASES = {
  '/dashboard': '/dashboard.html',
  '/dashboard/recap': '/dashboard.html',
  '/dashboard/overview': '/dashboard.html',
  '/dashboard/rhythm': '/dashboard.html',
  '/dashboard/games': '/dashboard.html',
  '/dashboard/insights': '/dashboard.html',
  '/dashboard/leaderboard': '/dashboard.html',
  '/dashboard/friends': '/dashboard.html',
  '/dashboard/manage': '/dashboard.html',
  '/login': '/login.html',
  '/leaderboard': '/leaderboard.html',
  '/privacy': '/privacy.html',
  '/about': '/about.html',
  '/contact': '/contact.html',
  '/changelog': '/changelog.html',
  '/compare': '/compare.html',
};

self.addEventListener('install', (event) => {
  event.waitUntil(
    caches
      .open(CACHE)
      .then((cache) => cache.addAll(SHELL))
      .then(() => self.skipWaiting()),
  );
});

self.addEventListener('activate', (event) => {
  event.waitUntil(
    caches
      .keys()
      .then((keys) =>
        Promise.all(
          keys
            .filter((key) => key.startsWith('gamehours-shell-') && key !== CACHE)
            .map((key) => caches.delete(key)),
        ),
      )
      .then(() => self.clients.claim()),
  );
});

self.addEventListener('message', (event) => {
  if (event.data && event.data.type === 'SKIP_WAITING') self.skipWaiting();
});

self.addEventListener('fetch', (event) => {
  const request = event.request;
  if (request.method !== 'GET') return;
  const url = new URL(request.url);
  if (url.origin !== self.location.origin) return;
  // API answers are live data and are never cached.
  if (url.pathname.startsWith('/api/')) return;

  if (request.mode === 'navigate') {
    event.respondWith(
      fetch(request)
        .then((response) => {
          if (response && response.ok) {
            const copy = response.clone();
            caches.open(CACHE).then((cache) => cache.put(request, copy));
          }
          return response;
        })
        .catch(async () => {
          const cached = await caches.match(request, { ignoreSearch: true });
          if (cached) return cached;
          const alias = NAV_ALIASES[url.pathname]
            || (url.pathname.startsWith('/dashboard/') ? '/dashboard.html' : '');
          if (alias) {
            const aliased = await caches.match(alias);
            if (aliased) return aliased.clone();
          }
          return caches.match('/index.html');
        }),
    );
    return;
  }

  // Cache static files fetched after the worker takes control (responsive
  // images, fonts, later-page styles), so a second visit works offline too.
  // Video stays out of the cache: it streams with range requests and is large.
  const cacheable = !url.pathname.startsWith('/assets/video/');
  event.respondWith(
    caches.match(request).then((cached) => {
      if (cached) return cached;
      return fetch(request).then((response) => {
        if (cacheable && response && response.status === 200) {
          const copy = response.clone();
          caches.open(CACHE).then((cache) => cache.put(request, copy));
        }
        return response;
      });
    }),
  );
});
