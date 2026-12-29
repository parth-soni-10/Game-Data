// /sw.js was removed from the site. This function answers every request so no
// browser can install an old or cached copy as a service worker. A 404 with a
// text/plain body is not a valid worker script, and no-store keeps the answer
// out of caches after a purge.

export function onRequest({ request } = {}) {
  const head = Boolean(request && request.method === 'HEAD');
  return new Response(head ? null : 'Not found\n', {
    status: 404,
    headers: {
      'content-type': 'text/plain; charset=utf-8',
      'cache-control': 'no-store, max-age=0, must-revalidate',
      'x-content-type-options': 'nosniff',
    },
  });
}
