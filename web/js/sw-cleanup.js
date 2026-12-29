// The site has no service worker (removed on 27 Dec 2026). A browser that
// visited earlier can still have the old worker and its offline cache. Remove
// both on every page load. Nothing reloads, so the page stays usable.

(() => {
  'use strict';

  try {
    const sw = typeof navigator !== 'undefined' ? navigator.serviceWorker : null;
    if (sw && typeof sw.getRegistrations === 'function') {
      sw.getRegistrations()
        .then((list) => Promise.all((Array.isArray(list) ? list : []).map((registration) => {
          try {
            if (!registration || typeof registration.unregister !== 'function') return false;
            return Promise.resolve(registration.unregister()).catch(() => false);
          } catch (_) {
            return false;
          }
        })))
        .catch(() => {});
    }
  } catch (_) {
    // No service worker support: nothing to remove.
  }

  try {
    if (typeof caches !== 'undefined' && caches && typeof caches.keys === 'function' && typeof caches.delete === 'function') {
      caches.keys()
        .then((keys) => Promise.all((Array.isArray(keys) ? keys : [])
          .filter((key) => String(key).startsWith('gamehours-shell-'))
          .map((key) => Promise.resolve(caches.delete(key)).catch(() => false))))
        .catch(() => {});
    }
  } catch (_) {
    // No Cache Storage: nothing to remove.
  }
})();
