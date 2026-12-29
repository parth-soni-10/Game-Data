// /js/hashed/pwa.cf02b89af5d4.js was removed with the old PWA. Answer every
// request so a stale cache copy is not served as a script.

import { removed } from '../../lib/removed.js';

export function onRequest({ request } = {}) {
  return removed(request);
}
