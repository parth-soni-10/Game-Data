// POST /api/suggest sends a suggestion note to the shared Herbarium Google Form.
//
// The page posts the same form body Herbarium's app posts:
//   entry.1932994291=<encoded note + diagnostics>
// A browser cannot read Google Forms' cross-origin status, so this same-origin
// function forwards the body and reports whether the form accepted it. A 401
// or 403 answer means the form only takes signed-in people; the page then
// offers the pre-filled GitHub issue instead.

import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

export const FORM_ID = '1FAIpQLSc8Fl2pMr8MU01_jmqrjvhuI89sBXHnmMJLk-sS00uR9ErTiA';
export const ENTRY_ID = '1932994291';
export const FORM_URL = `https://docs.google.com/forms/d/e/${FORM_ID}/formResponse`;
const MAX_BODY_CHARS = 6000;
const UPSTREAM_TIMEOUT_MS = 15000;
const limiter = createRateLimiter(10);
const DEDUPE_MS = 30 * 1000;
const recent = new Map();

export function resetSuggestLimits() {
  limiter.reset();
  recent.clear();
}

function json(data, status = 200, extra = {}) {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      'content-type': 'application/json; charset=utf-8',
      'cache-control': 'no-store',
      'x-content-type-options': 'nosniff',
      ...extra,
    },
  });
}

export async function onRequest({ request }) {
  if (request.method !== 'POST') {
    return json({ ok: false, error: 'method_not_allowed' }, 405, { allow: 'POST' });
  }
  const limit = limiter.take(clientAddress(request));
  if (!limit.allowed) {
    return json(
      { ok: false, error: 'rate_limited' },
      429,
      { 'retry-after': String(limit.retryAfter) },
    );
  }
  const type = String(request.headers.get('content-type') || '').toLowerCase();
  if (!type.startsWith('application/x-www-form-urlencoded')) {
    return json({ ok: false, error: 'invalid_content_type' }, 415);
  }
  let body;
  try {
    body = await request.text();
  } catch (_) {
    return json({ ok: false, error: 'invalid_body' }, 400);
  }
  if (
    !body ||
    body.length > MAX_BODY_CHARS ||
    !body.startsWith(`entry.${ENTRY_ID}=`)
  ) {
    return json({ ok: false, error: 'invalid_body' }, 400);
  }

  // A double click or a retry of the same form content from the same client
  // shares one send. A failed send is not kept, so it can be tried again.
  const key = `${clientAddress(request)}\n${body}`;
  const now = Date.now();
  for (const [entryKey, entry] of recent) {
    if (now - entry.at > DEDUPE_MS) recent.delete(entryKey);
  }
  let entry = recent.get(key);
  if (!entry) {
    const promise = (async () => {
      let upstream;
      try {
        upstream = await fetch(FORM_URL, {
          method: 'POST',
          headers: {
            'content-type': 'application/x-www-form-urlencoded; charset=UTF-8',
            'user-agent': 'GameHours-Web',
          },
          body,
          redirect: 'follow',
          signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
        });
      } catch (_) {
        return { data: { ok: false, error: 'upstream_unreachable' }, status: 502, retryable: true };
      }
      if (upstream.status === 401 || upstream.status === 403) {
        return {
          data: { ok: false, formClosed: true, status: upstream.status },
          status: upstream.status,
          retryable: true,
        };
      }
      if (upstream.status < 200 || upstream.status >= 400) {
        return {
          data: { ok: false, error: 'upstream_rejected', status: upstream.status },
          status: 502,
          retryable: true,
        };
      }
      return { data: { ok: true }, status: 200 };
    })();
    entry = { at: now, promise };
    recent.set(key, entry);
    promise.then((result) => {
      if (result.retryable && recent.get(key) === entry) recent.delete(key);
    });
  }
  const result = await entry.promise;
  return json(result.data, result.status);
}
