// GET  /api/downloads  reads the total number of downloads.
// POST /api/downloads  adds one download for today (UTC day) and returns the new total.
//
// Both answer { "downloads": <number> } and store nothing about the visitor.
// They use two Cloudflare Pages environment variables: SUPABASE_URL and
// SUPABASE_SERVICE_KEY. Run web/supabase/downloads.sql once in Supabase first.

const SCHEMA = 'gamehours';
const PAGE_SIZE = 1000;
const MAX_PAGES = 40;
const UPSTREAM_TIMEOUT_MS = 8000;
const DOWNLOAD_WINDOW_MS = 60 * 1000;
const MAX_DOWNLOAD_POSTS_PER_WINDOW = 30;
const downloadLimits = new Map();
const BUMP_DEDUPE_MS = 5 * 1000;
const recentBumps = new Map();

// Tests call this between cases; each isolate keeps its own counters.
export function resetDownloadLimits() {
  downloadLimits.clear();
  recentBumps.clear();
}

function clientAddress(request) {
  const headers = request && request.headers;
  if (!headers || typeof headers.get !== 'function') return 'unknown';
  const raw = headers.get('cf-connecting-ip') || headers.get('x-forwarded-for') || '';
  return String(raw).split(',')[0].trim().slice(0, 80) || 'unknown';
}

function takeRateLimit(map, key, max, windowMs) {
  const now = Date.now();
  const cutoff = now - windowMs;
  const hits = (map.get(key) || []).filter((time) => time > cutoff);
  if (hits.length >= max) {
    const retryAfter = Math.max(1, Math.ceil((hits[0] + windowMs - now) / 1000));
    map.set(key, hits);
    return { allowed: false, retryAfter };
  }
  hits.push(now);
  map.set(key, hits);
  if (map.size > 500) {
    for (const [bucket, times] of map) {
      if (!times.some((time) => time > cutoff)) map.delete(bucket);
    }
  }
  return { allowed: true, retryAfter: 0 };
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

function rest(env, path, init = {}) {
  const base = String(env.SUPABASE_URL || '').replace(/\/+$/, '');
  return fetch(`${base}/rest/v1/${path}`, {
    ...init,
    signal: init.signal || AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    headers: {
      apikey: env.SUPABASE_SERVICE_KEY,
      authorization: `Bearer ${env.SUPABASE_SERVICE_KEY}`,
      accept: 'application/json',
      'accept-profile': SCHEMA,
      'content-profile': SCHEMA,
      ...(init.headers || {}),
    },
  });
}

async function readDownloads(env) {
  // Prefer the SQL total, so a homepage visit reads one number instead of
  // every day row. A database without the function yet falls back to pages.
  try {
    const res = await rest(env, 'rpc/download_total', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: '{}',
    });
    if (res.ok) {
      const value = await res.json();
      const n = typeof value === 'string' && value.trim() !== '' ? Number(value) : value;
      if (typeof n === 'number' && Number.isFinite(n) && n >= 0) return n;
      return null;
    }
    if (res.status !== 404 && res.status !== 400) return null;
  } catch {
    // Network error: try the page read below.
  }
  // Read every day row, 1000 at a time, so the total never stops at the first
  // page when the table has more than 1000 days. Returns null on a bad read.
  let total = 0;
  for (let page = 0; page < MAX_PAGES; page++) {
    const from = page * PAGE_SIZE;
    const res = await rest(env, 'downloads?select=count&order=day.asc', {
      headers: { range: `${from}-${from + PAGE_SIZE - 1}` },
    });
    if (!res.ok) return null;
    const rows = await res.json();
    if (!Array.isArray(rows)) return null;
    for (const row of rows) {
      const n = Number(row && row.count);
      if (Number.isFinite(n) && n > 0) total += n;
    }
    if (rows.length < PAGE_SIZE) break;
  }
  return total;
}

export async function onRequest(context) {
  const { request, env } = context;
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }

  try {
    if (request.method === 'POST') {
      const mediaType = String(request.headers.get('content-type') || '')
        .split(';')[0]
        .trim()
        .toLowerCase();
      if (mediaType !== 'application/json') {
        return json({ error: 'bad_request' }, 415);
      }
      const limit = takeRateLimit(
        downloadLimits,
        clientAddress(request),
        MAX_DOWNLOAD_POSTS_PER_WINDOW,
        DOWNLOAD_WINDOW_MS,
      );
      if (!limit.allowed) {
        return json({ error: 'rate_limited' }, 429, {
          'retry-after': String(limit.retryAfter),
        });
      }
      // One click can send the same empty POST twice at the same moment, or
      // retry after a lost reply. One client shares one bump for a short time,
      // so the stored count moves once; a failure is not kept.
      const key = clientAddress(request);
      const now = Date.now();
      for (const [entryKey, entry] of recentBumps) {
        if (now - entry.at > BUMP_DEDUPE_MS) recentBumps.delete(entryKey);
      }
      let entry = recentBumps.get(key);
      if (!entry) {
        const promise = (async () => {
          const res = await rest(env, 'rpc/bump_download', {
            method: 'POST',
            headers: { 'content-type': 'application/json' },
            body: '{}',
          });
          if (!res.ok) throw new Error(`bump ${res.status}`);
          // Read the total after the bump so the reply always includes this click.
          // The database function used to return the total from before the bump.
          const total = await readDownloads(env);
          if (total === null) throw new Error('total unavailable');
          return total;
        })();
        entry = { at: now, promise };
        recentBumps.set(key, entry);
        promise.catch(() => {
          if (recentBumps.get(key) === entry) recentBumps.delete(key);
        });
      }
      let total;
      try {
        total = await entry.promise;
      } catch (_) {
        return json({ error: 'unavailable' }, 502);
      }
      return json({ downloads: total });
    }

    if (request.method === 'GET') {
      const total = await readDownloads(env);
      if (total === null) return json({ error: 'unavailable' }, 502);
      return json({ downloads: total });
    }

    return json({ error: 'method_not_allowed' }, 405, { allow: 'GET, POST' });
  } catch {
    return json({ error: 'unavailable' }, 502);
  }
}

export async function onRequestGet(context) {
  return onRequest(context);
}

export async function onRequestPost(context) {
  return onRequest(context);
}
