// Game Hours service worker: keeps the app shell available offline.
//
// VERSION is the build stamp. `node scripts/stamp-sw.mjs` writes it from the
// Cargo version plus a hash of every file in web/, so a web change gives the
// browser new sw.js bytes, installs this worker, removes the old cache and
// takes over open pages.

const VERSION = '2.19.0-116b940fe5c0';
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
  '/css/site.css',
  '/css/recap.css',
  '/css/leaderboard.css',
  '/js/site.js',
  '/js/footer-pixels.js',
  '/js/suggest.js',
  '/js/tooltip.js',
  '/js/login.js',
  '/js/dashboard.js',
  '/js/friends.js',
  '/js/recap-image.js',
  '/js/store-links.js',
  '/js/duration.js',
  '/js/stats.js',
  '/js/i18n.js',
  '/js/leaderboard.js',
  '/js/pwa.js',
  '/js/changelog.js',
  '/js/week-export.js',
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
  '/assets/icons/lucide.svg',
  '/assets/icons/phosphor.svg',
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
