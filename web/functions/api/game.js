// GET /api/game?name=<game name>
//
// Public, read-only per-game leaderboard. Shows the top opted-in players by
// tracked play time on one game, all time. It reads the same tables and applies
// the same rules as web/supabase/leaderboard.sql:
//   - only profiles with leaderboard_opt_in = true
//   - game names are matched without regard to case or outer spaces
//   - only positive session totals count, and a session counts only for the
//     profile that owns its game row
//   - only rank, username and total seconds leave the API
// No new SQL function is needed, so it keeps working when optional period SQL
// functions are not deployed yet. If those functions are missing, this endpoint
// still reads the tables directly (the same fallback as /api/leaderboard).
//
// Response: { ok: true, game, limit: 50,
//             players: [{ rank, username, seconds }] }
//
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY. Needs
// web/supabase/leaderboard.sql.

const SCHEMA = 'gamehours';
const UPSTREAM_TIMEOUT_MS = 8000;
const LIMIT = 50;
const NAME_MAX = 200;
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

function compareText(a, b) {
  if (a < b) return -1;
  if (a > b) return 1;
  return 0;
}

function inFilter(ids) {
  return encodeURIComponent(`in.(${ids.join(',')})`);
}

function gameKey(value) {
  return String(value || '').trim().toLowerCase();
}

async function getRows(env, path) {
  const res = await rest(env, path);
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  return rows;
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

// Find game rows with this exact name (case and outer spaces ignored) that
// belong to an opted-in profile. Only rows from the public profile list count.
async function matchingGames(env, profileIds, wantedKey) {
  const matches = [];
  for (let start = 0; start < profileIds.length; start += FALLBACK_CHUNK) {
    const chunk = profileIds.slice(start, start + FALLBACK_CHUNK);
    for (let offset = 0; offset < FALLBACK_MAX_ROWS; offset += FALLBACK_PAGE) {
      const rows = await getRows(
        env,
        `games?select=id,profile_id,name&profile_id=${inFilter(chunk)}&order=id.asc&limit=${FALLBACK_PAGE}&offset=${offset}`,
      );
      for (const row of rows) {
        const id = String((row && row.id) || '');
        const profileId = String((row && row.profile_id) || '');
        const name = String((row && row.name) || '').trim();
        if (!id || !profileId || !name) continue;
        if (gameKey(name) !== wantedKey) continue;
        matches.push({ id, profileId, name });
      }
      if (rows.length < FALLBACK_PAGE) break;
    }
  }
  return matches;
}

// Sum positive session seconds per switched-on profile for the matched game.
// A session counts only when its game row belongs to the same profile.
async function gameTotals(env, profilesById, matching) {
  const byProfile = new Map();
  let canonicalName = '';
  const gameIds = matching.map((game) => game.id);
  const ownerByGame = new Map(matching.map((game) => [game.id, game.profileId]));
  if (!canonicalName) {
    const named = matching.find((game) => game.name);
    canonicalName = named ? named.name : '';
  }
  for (let start = 0; start < gameIds.length; start += FALLBACK_CHUNK) {
    const chunk = gameIds.slice(start, start + FALLBACK_CHUNK);
    const owners = [...new Set(chunk.map((id) => ownerByGame.get(id)).filter(Boolean))];
    const profileFilter = owners.length > 0 ? `&profile_id=${inFilter(owners)}` : '';
    for (let offset = 0; offset < FALLBACK_MAX_ROWS; offset += FALLBACK_PAGE) {
      const rows = await getRows(
        env,
        `sessions?select=id,profile_id,game_id,seconds&game_id=${inFilter(chunk)}${profileFilter}&seconds=gt.0&order=id.asc&limit=${FALLBACK_PAGE}&offset=${offset}`,
      );
      for (const row of rows) {
        const profileId = String((row && row.profile_id) || '');
        const gameId = String((row && row.game_id) || '');
        const secs = seconds(row && row.seconds);
        if (!profileId || !gameId || secs <= 0) continue;
        if (!profilesById.has(profileId)) continue;
        if (ownerByGame.get(gameId) !== profileId) continue;
        byProfile.set(profileId, (byProfile.get(profileId) || 0) + secs);
      }
      if (rows.length < FALLBACK_PAGE) break;
    }
  }
  const players = [...byProfile.entries()]
    .map(([id, total]) => {
      const profile = profilesById.get(id);
      const username = profile.username || `Player-${id.replace(/-/g, '').slice(0, 6)}`;
      return { id, username, seconds: Math.round(total) };
    })
    .filter((row) => row.username && row.seconds > 0)
    .sort((a, b) => b.seconds - a.seconds || compareText(a.username, b.username) || compareText(a.id, b.id))
    .slice(0, LIMIT)
    .map((row, index) => ({ rank: index + 1, username: row.username, seconds: row.seconds }));
  return { canonicalName, players };
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'GET' });
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }
  let name = '';
  try {
    name = String(new URL(request.url).searchParams.get('name') || '').trim();
  } catch (_) {
    name = '';
  }
  if (!name || name.length > NAME_MAX) return json({ error: 'bad_request' }, 400);
  try {
    const profiles = await publicProfiles(env);
    const profilesById = new Map(profiles.map((profile) => [profile.id, profile]));
    const matching = profilesById.size > 0
      ? await matchingGames(env, profiles.map((profile) => profile.id), gameKey(name))
      : [];
    const { canonicalName, players } = matching.length > 0
      ? await gameTotals(env, profilesById, matching)
      : { canonicalName: '', players: [] };
    return json({
      ok: true,
      game: (canonicalName || name).slice(0, NAME_MAX),
      limit: LIMIT,
      players,
    });
  } catch {
    return json({ error: 'unavailable' }, 502);
  }
}
