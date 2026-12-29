// Response for URLs removed from the site. A Pages Function route answers
// these paths before a stale Cloudflare cache copy can be served. A 404 with
// a text/plain body is not a usable manifest, icon, script or stylesheet, and
// no-store keeps the answer out of caches.

export const REMOVED_HEADERS = {
  'content-type': 'text/plain; charset=utf-8',
  'cache-control': 'no-store, max-age=0, must-revalidate',
  'x-content-type-options': 'nosniff',
};

export function removed(request) {
  const head = Boolean(request && request.method === 'HEAD');
  return new Response(head ? null : 'Not found\n', {
    status: 404,
    headers: REMOVED_HEADERS,
  });
}
