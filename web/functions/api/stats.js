// GET /api/stats
//
// Two site-wide counts for the public pages: accounts with at least one
// session in the last 7 days, and the total number of accounts. The database
// function returns two numbers only. The answer is cached in memory for a few
// minutes and the response carries a short public cache lifetime, so the page
// stays fast. On failure this endpoint returns an error and no numbers, so the
// page can show nothing instead of a wrong count.
//
// Response: { ok: true, activeThisWeek, totalAccounts }
//
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY. Needs
// web/supabase/public-profile.sql.

const SCHEMA = 'gamehours';
const UPSTREAM_TIMEOUT_MS = 8000;
const CACHE_MS = 3 * 60 * 1000;
const CACHE_CONTROL = 'public, max-age=180';

let cached = null;

export function resetStatsCache() {
  cached = null;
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

function count(value) {
  const n = Number(value);
  return Number.isFinite(n) && n >= 0 ? Math.trunc(n) : null;
}

async function readCounts(env) {
  const res = await rest(env, 'rpc/public_activity_counts', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({}),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows) || rows.length === 0) throw new Error('supabase shape');
  const activeThisWeek = count(rows[0] && rows[0].active_this_week);
  const totalAccounts = count(rows[0] && rows[0].total_accounts);
  if (activeThisWeek === null || totalAccounts === null) throw new Error('supabase shape');
  return { activeThisWeek, totalAccounts };
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'GET' });
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }
  const now = Date.now();
  if (cached && now - cached.at < CACHE_MS) {
    return json(cached.data, 200, { 'cache-control': CACHE_CONTROL });
  }
  try {
    const counts = await readCounts(env);
    const data = { ok: true, activeThisWeek: counts.activeThisWeek, totalAccounts: counts.totalAccounts };
    cached = { at: now, data };
    return json(data, 200, { 'cache-control': CACHE_CONTROL });
  } catch {
    return json({ error: 'unavailable' }, 502);
  }
}
