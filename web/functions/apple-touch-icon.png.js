// /apple-touch-icon.png was removed with the old PWA. Answer every request so
// a stale cache copy is not served as an icon.

import { removed } from './lib/removed.js';

export function onRequest({ request } = {}) {
  return removed(request);
}
