// GET  /api/downloads  reads the total number of downloads.
// POST /api/downloads  adds one download for today (UTC day) and returns the new total.
//
// Both answer { "downloads": <number> } and store nothing about the visitor.
// They use two Cloudflare Pages environment variables: SUPABASE_URL and
// SUPABASE_SERVICE_KEY. Run web/supabase/downloads.sql once in Supabase first.

const SCHEMA = 'gamehours';
const PAGE_SIZE = 1000;
const MAX_PAGES = 40;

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
      const res = await rest(env, 'rpc/bump_download', {
        method: 'POST',
        headers: { 'content-type': 'application/json' },
        body: '{}',
      });
      if (!res.ok) return json({ error: 'unavailable' }, 502);
      // Read the total after the bump so the reply always includes this click.
      // The database function used to return the total from before the bump.
      const total = await readDownloads(env);
      if (total === null) return json({ error: 'unavailable' }, 502);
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
