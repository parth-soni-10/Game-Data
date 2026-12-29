// /css/hashed/extras.8eb9238ba074.css was removed when the stylesheet hash
// changed. Answer every request so a stale cache copy is not served as a
// stylesheet.

import { removed } from '../../lib/removed.js';

export function onRequest({ request } = {}) {
  return removed(request);
}
