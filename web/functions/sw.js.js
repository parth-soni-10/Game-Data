// /sw.js was removed from the site. This function answers every request so no
// browser can install an old or cached copy as a service worker. A 404 with a
// text/plain body is not a valid worker script, and no-store keeps the answer
// out of caches after a purge.

import { removed } from './lib/removed.js';

export function onRequest({ request } = {}) {
  return removed(request);
}
