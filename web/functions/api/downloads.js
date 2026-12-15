// GET  /api/downloads  reads the total number of downloads.
// POST /api/downloads  adds one download for today (UTC day) and returns the new total.
//
// Both answer { "downloads": <number> } and store nothing about the visitor.
// They use two Cloudflare Pages environment variables: SUPABASE_URL and
// SUPABASE_SERVICE_KEY. Run web/supabase/downloads.sql once in Supabase first.

const SCHEMA = 'gamehours';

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
      const total = Number(await res.json());
      if (!Number.isFinite(total) || total < 0) return json({ error: 'unavailable' }, 502);
      return json({ downloads: total });
    }

    if (request.method === 'GET') {
      const res = await rest(env, 'downloads?select=count&order=day.asc&limit=1000');
      if (!res.ok) return json({ error: 'unavailable' }, 502);
      const rows = await res.json();
      if (!Array.isArray(rows)) return json({ error: 'unavailable' }, 502);
      let total = 0;
      for (const row of rows) {
        const n = Number(row && row.count);
        if (Number.isFinite(n) && n > 0) total += n;
      }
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
