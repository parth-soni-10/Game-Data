// GET /api/leaderboard
//
// Public, read-only global leaderboard for all time. The page needs no key.
// The two database functions return only opted-in usernames/game totals; they
// never return sessions, key hashes or profile ids. Both are limited to 50
// rows here and clamp their own limit to 100.
//
// Optional ?period=week|month|all picks the time window (default all). Week
// and month use the period functions in leaderboard-periods.sql.
//
// Optional ?q=<name> searches public players by name. The match list returns
// only rank, username and total seconds for up to 10 public players.
//
// Response: { ok, range: 'all', rangeLabel: 'All time', limit: 50,
//             games: [{ rank, name, seconds }],
//             players: [{ rank, username, seconds }] }
// Search:   { ok, query, matches: [{ rank, username, seconds }] }
//
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY. Needs web/supabase/leaderboard.sql
// and web/supabase/public-profile.sql.

const SCHEMA = 'gamehours';
const UPSTREAM_TIMEOUT_MS = 8000;
const LIMIT = 50;
const SEARCH_LIMIT = 10;
const QUERY_MAX = 60;
const PERIODS = { all: 'All time', week: 'This week', month: 'This month' };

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

function seconds(value) {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? Math.round(n) : 0;
}

function cleanGames(rows) {
  if (!Array.isArray(rows)) return [];
  return rows
    .slice(0, LIMIT)
    .map((row) => ({
      rank: Math.max(1, Math.trunc(Number(row && row.rank_no)) || 0),
      name: String((row && row.name) || '').slice(0, 200),
      seconds: seconds(row && row.seconds),
    }))
    .filter((row) => row.name && row.seconds > 0);
}

function cleanPlayers(rows) {
  if (!Array.isArray(rows)) return [];
  return rows
    .slice(0, LIMIT)
    .map((row) => ({
      rank: Math.max(1, Math.trunc(Number(row && row.rank_no)) || 0),
      username: String((row && row.username) || '').slice(0, 60),
      seconds: seconds(row && row.seconds),
    }))
    .filter((row) => row.username && row.seconds > 0);
}

async function rpc(env, name, args) {
  const res = await rest(env, `rpc/${name}`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify(args),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  return rows;
}

function cleanMatches(rows) {
  if (!Array.isArray(rows)) return [];
  return rows
    .slice(0, SEARCH_LIMIT)
    .map((row) => ({
      rank: Math.max(1, Math.trunc(Number(row && row.rank_no)) || 0),
      username: String((row && row.username) || '').slice(0, 60),
      seconds: seconds(row && row.seconds),
    }))
    .filter((row) => row.username && row.seconds > 0);
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'GET' });
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }
  let query = null;
  let period = 'all';
  try {
    const params = new URL(request.url).searchParams;
    const raw = params.get('q');
    if (raw !== null) {
      query = raw.trim();
      if (query.length > QUERY_MAX) return json({ error: 'bad_request' }, 400);
    }
    const rawPeriod = params.get('period');
    if (rawPeriod !== null) {
      period = rawPeriod.trim().toLowerCase();
      if (!Object.prototype.hasOwnProperty.call(PERIODS, period)) {
        return json({ error: 'bad_request' }, 400);
      }
    }
  } catch (_) {
    query = null;
    period = 'all';
  }
  if (query !== null) {
    if (!query) return json({ ok: true, query: '', matches: [] });
    try {
      const rows = await rpc(env, 'public_search_players', { p_query: query, p_limit: SEARCH_LIMIT });
      return json({ ok: true, query, matches: cleanMatches(rows) });
    } catch {
      return json({ error: 'unavailable' }, 502);
    }
  }
  try {
    const periodScoped = period !== 'all';
    const [games, players] = await Promise.all([
      periodScoped
        ? rpc(env, 'public_leaderboard_games_period', { p_limit: LIMIT, p_period: period })
        : rpc(env, 'public_leaderboard_games', { p_limit: LIMIT }),
      periodScoped
        ? rpc(env, 'public_leaderboard_players_period', { p_limit: LIMIT, p_period: period })
        : rpc(env, 'public_leaderboard_players', { p_limit: LIMIT }),
    ]);
    return json({
      ok: true,
      range: period,
      rangeLabel: PERIODS[period],
      limit: LIMIT,
      games: cleanGames(games),
      players: cleanPlayers(players),
    });
  } catch {
    return json({ error: 'unavailable' }, 502);
  }
}
