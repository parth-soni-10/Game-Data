// Game Hours service worker: keeps the app shell available offline.
//
// VERSION is the build stamp. `node scripts/stamp-sw.mjs` writes it from the
// Cargo version plus a hash of every file in web/, so a web change gives the
// browser new sw.js bytes, installs this worker, removes the old cache and
// takes over open pages.

const VERSION = '2.21.0-178d44ccaa4e';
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
  '/how-detection-works.html',
  '/head-to-head.html',
  '/roadmap.html',
  '/open-source.html',
  '/steam-backlog-calculator.html',
  '/burn-rate-calculator.html',
  '/compare.html',
  '/css/hashed/site.cd93e7aaa67e.css',
  '/css/hashed/recap.3ba5056c1ea8.css',
  '/css/hashed/extras.8eb9238ba074.css',
  '/css/hashed/leaderboard.430a2ba730df.css',
  '/js/hashed/css-async.183143fbcaf4.js',
  '/js/hashed/dashboard-guard.e7c65f47efdb.js',
  '/js/hashed/site.7e9a1b1a338a.js',
  '/js/hashed/suggest.ef85e1d22f97.js',
  '/js/hashed/tooltip.1fc5f00fd846.js',
  '/js/hashed/login.21cce4ccde7c.js',
  '/js/hashed/dashboard.f4c1a0d16786.js',
  '/js/hashed/insights.4cbf0ae6b108.js',
  '/js/hashed/friends.8028066c7112.js',
  '/js/hashed/recap-image.592bde5a1410.js',
  '/js/hashed/store-links.f17643344c02.js',
  '/js/hashed/duration.18a63bbcc42f.js',
  '/js/hashed/stats.3d5e80c13a60.js',
  '/js/hashed/i18n.d86f42622c09.js',
  '/js/hashed/leaderboard.ef73bbf0eb73.js',
  '/js/hashed/head-to-head.950bf5f2c292.js',
  '/js/hashed/roadmap.28aa6fd030d7.js',
  '/js/hashed/burn-rate-calculator.ac1cb8a54a44.js',
  '/js/hashed/steam-backlog-calculator.ca49c4247348.js',
  '/js/hashed/detection-demo.d152a4d7f936.js',
  '/js/hashed/pwa.cf02b89af5d4.js',
  '/js/hashed/changelog.29fdb72102e1.js',
  '/js/hashed/week-export.97a4b62be875.js',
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
  '/how-detection-works': '/how-detection-works.html',
  '/head-to-head': '/head-to-head.html',
  '/roadmap': '/roadmap.html',
  '/open-source': '/open-source.html',
  '/steam-backlog-calculator': '/steam-backlog-calculator.html',
  '/burn-rate-calculator': '/burn-rate-calculator.html',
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
