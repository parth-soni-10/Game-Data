// /assets/icon-192.png was removed with the old PWA. Answer every request so
// a stale cache copy is not served as an icon. /assets/icon-512.png is still
// used by the site and stays a static file.

import { removed } from '../lib/removed.js';

export function onRequest({ request } = {}) {
  return removed(request);
}
