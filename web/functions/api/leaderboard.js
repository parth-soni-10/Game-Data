// GET /api/leaderboard
//
// Public, read-only global leaderboard for all time. The page needs no key.
// The two database functions return only opted-in usernames/game totals; they
// never return sessions, key hashes or profile ids. Both are limited to 50
// rows here and clamp their own limit to 100.
//
// Optional ?period=week|month|all picks the time window (default all). Week
// and month use the period functions in leaderboard-periods.sql. If those
// functions are not deployed yet, the same totals are grouped here from the
// opted-in profiles, sessions and games tables.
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
const FALLBACK_PAGE = 1000;
const FALLBACK_MAX_ROWS = 20000;
const FALLBACK_CHUNK = 40;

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

// Exact known non-game titles that can still sit in old synced game rows.
// This mirrors the title rules in src/nongames.rs so the public Top games
// list does not show tools, VPNs, remote desktops or media apps. It is an
// exact match only: unusual real game names stay in the list.
const NON_GAME_TITLES = new Set([
  'vodka',
  'spotifast',
  'parsec',
  'windscribe',
  'mspcmanager',
  'microsoft pc manager',
]);

function isNonGameTitle(name) {
  return NON_GAME_TITLES.has(String(name || '').trim().toLowerCase().replace(/\s+/g, ' '));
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
    .filter((row) => row.name && row.seconds > 0 && !isNonGameTitle(row.name))
    .map((row, index) => ({ ...row, rank: index + 1 }));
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

// The period SQL functions may not be deployed on older databases. These
// reads follow the same rules as leaderboard-periods.sql: only opted-in
// profiles, sessions inside the window, positive totals, grouped game names.
async function getRows(env, path) {
  const res = await rest(env, path);
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  return rows;
}

function inFilter(ids) {
  return encodeURIComponent(`in.(${ids.join(',')})`);
}

function compareText(a, b) {
  if (a < b) return -1;
  if (a > b) return 1;
  return 0;
}

async function publicProfiles(env) {
  const profiles = [];
  for (let offset = 0; offset < 10000; offset += FALLBACK_PAGE) {
    const rows = await getRows(
      env,
      `profiles?select=id,username&leaderboard_opt_in=eq.true&order=id.asc&limit=${FALLBACK_PAGE}&offset=${offset}`,
    );
    for (const row of rows) {
      const id = String((row && row.id) || '');
      if (!id) continue;
      profiles.push({ id, username: String((row && row.username) || '').trim() });
    }
    if (rows.length < FALLBACK_PAGE) break;
  }
  return profiles;
}

async function sessionsFor(env, profileIds, cutoff) {
  const sessions = [];
  for (let start = 0; start < profileIds.length; start += FALLBACK_CHUNK) {
    const chunk = profileIds.slice(start, start + FALLBACK_CHUNK);
    for (let offset = 0; offset < FALLBACK_MAX_ROWS; offset += FALLBACK_PAGE) {
      const rows = await getRows(
        env,
        `sessions?select=profile_id,game_id,seconds&profile_id=${inFilter(chunk)}&started_at=gte.${encodeURIComponent(cutoff)}&seconds=gt.0&limit=${FALLBACK_PAGE}&offset=${offset}`,
      );
      sessions.push(...rows);
      if (rows.length < FALLBACK_PAGE) break;
    }
  }
  return sessions;
}

async function gamesFor(env, gameIds) {
  const games = new Map();
  for (let start = 0; start < gameIds.length; start += FALLBACK_CHUNK) {
    const chunk = gameIds.slice(start, start + FALLBACK_CHUNK);
    const rows = await getRows(
      env,
      `games?select=id,profile_id,name&id=${inFilter(chunk)}&limit=${FALLBACK_PAGE}`,
    );
    for (const row of rows) {
      const id = String((row && row.id) || '');
      if (!id) continue;
      games.set(id, {
        profileId: String((row && row.profile_id) || ''),
        name: String((row && row.name) || ''),
      });
    }
  }
  return games;
}

async function periodFallback(env, period) {
  const days = period === 'week' ? 7 : 30;
  const cutoff = new Date(Date.now() - days * 86400000).toISOString();
  const profiles = await publicProfiles(env);
  if (profiles.length === 0) return { games: [], players: [] };
  const playersById = new Map(profiles.map((profile) => [profile.id, profile.username]));
  const sessions = await sessionsFor(env, profiles.map((profile) => profile.id), cutoff);

  const playerSeconds = new Map();
  const gameIds = new Set();
  for (const row of sessions) {
    const profileId = String((row && row.profile_id) || '');
    const secs = Number(row && row.seconds);
    if (!playersById.has(profileId) || !Number.isFinite(secs) || secs <= 0) continue;
    playerSeconds.set(profileId, (playerSeconds.get(profileId) || 0) + secs);
    const gameId = String((row && row.game_id) || '');
    if (gameId) gameIds.add(gameId);
  }
  const playerRows = [...playerSeconds.entries()]
    .map(([id, total]) => ({
      id,
      name: playersById.get(id) || `Player-${id.replace(/-/g, '').slice(0, 6)}`,
      seconds: Math.round(total),
    }))
    .filter((row) => row.seconds > 0)
    .sort((a, b) => b.seconds - a.seconds || compareText(a.name, b.name) || compareText(a.id, b.id))
    .slice(0, LIMIT)
    .map((row, index) => ({ rank_no: index + 1, username: row.name, seconds: row.seconds }));

  const games = gameIds.size > 0 ? await gamesFor(env, [...gameIds]) : new Map();
  const gameTotals = new Map();
  for (const row of sessions) {
    const profileId = String((row && row.profile_id) || '');
    const gameId = String((row && row.game_id) || '');
    const secs = Number(row && row.seconds);
    if (!gameId || !playersById.has(profileId) || !Number.isFinite(secs) || secs <= 0) continue;
    const game = games.get(gameId);
    if (!game || game.profileId !== profileId) continue;
    const name = game.name.trim();
    if (!name) continue;
    const key = name.toLowerCase();
    const entry = gameTotals.get(key);
    if (entry) {
      entry.seconds += secs;
      if (compareText(name, entry.name) < 0) entry.name = name;
    } else {
      gameTotals.set(key, { name, seconds: secs });
    }
  }
  const gameRows = [...gameTotals.values()]
    .map((row) => ({ name: row.name.slice(0, 200), seconds: Math.round(row.seconds) }))
    .filter((row) => row.name && row.seconds > 0)
    .sort((a, b) => b.seconds - a.seconds || compareText(a.name, b.name))
    .slice(0, LIMIT)
    .map((row, index) => ({ rank_no: index + 1, name: row.name, seconds: row.seconds }));

  return { games: gameRows, players: playerRows };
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
  const periodScoped = period !== 'all';
  let games;
  let players;
  try {
    [games, players] = await Promise.all([
      periodScoped
        ? rpc(env, 'public_leaderboard_games_period', { p_limit: LIMIT, p_period: period })
        : rpc(env, 'public_leaderboard_games', { p_limit: LIMIT }),
      periodScoped
        ? rpc(env, 'public_leaderboard_players_period', { p_limit: LIMIT, p_period: period })
        : rpc(env, 'public_leaderboard_players', { p_limit: LIMIT }),
    ]);
  } catch (error) {
    if (!periodScoped) return json({ error: 'unavailable' }, 502);
    try {
      ({ games, players } = await periodFallback(env, period));
    } catch {
      return json({ error: 'unavailable' }, 502);
    }
  }
  return json({
    ok: true,
    range: period,
    rangeLabel: PERIODS[period],
    limit: LIMIT,
    games: cleanGames(games),
    players: cleanPlayers(players),
  });
}
