// GET /api/profile?name=<username or Player-xxxxxx>
//
// Public, read-only profile for one opted-in player. The database function
// checks leaderboard_opt_in = true, so a private profile or an unknown name
// returns no rows and this endpoint returns only { ok, public: false } with no
// stats. A public profile returns only that player's display name, total
// seconds, session count, top games and a small recent-activity list.
//
// Response: { ok: true, public: false }
//        or { ok: true, public: true,
//             profile: { displayName, totalSeconds, sessionCount,
//                        topGames: [{ name, seconds }],
//                        recentActivity: [{ game, startedAt, seconds }],
//                        playDays: [{ date, seconds }] } }
//
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY. Needs
// web/supabase/public-profile.sql.

const SCHEMA = 'gamehours';
const UPSTREAM_TIMEOUT_MS = 8000;
const NAME_MAX = 60;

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

function count(value) {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? Math.trunc(n) : 0;
}

function cleanGames(value) {
  if (!Array.isArray(value)) return [];
  return value
    .slice(0, 5)
    .map((row) => ({
      name: String((row && row.name) || '').slice(0, 200),
      seconds: seconds(row && row.seconds),
    }))
    .filter((row) => row.name && row.seconds > 0);
}

function cleanRecent(value) {
  if (!Array.isArray(value)) return [];
  const out = [];
  for (const row of value.slice(0, 5)) {
    const game = String((row && row.game) || '').slice(0, 200);
    const started = typeof (row && row.startedAt) === 'string' ? row.startedAt : '';
    const secs = seconds(row && row.seconds);
    if (!game || !started || secs <= 0) continue;
    out.push({ game, startedAt: started, seconds: secs });
  }
  return out;
}

function cleanDays(value) {
  if (!Array.isArray(value)) return [];
  const out = [];
  for (const row of value.slice(0, 371)) {
    const date = typeof (row && row.date) === 'string' ? row.date.trim() : '';
    const secs = seconds(row && row.seconds);
    if (!/^\d{4}-\d{2}-\d{2}$/.test(date) || secs <= 0) continue;
    out.push({ date, seconds: secs });
  }
  return out;
}

// Real play time in the last seven UTC days (today included), from the same
// play_days rows returned by the public profile function. Respects privacy:
// when hours or wrapped are off, play_days is empty and this is zero.
export function weekSecondsFor(playDays, nowMs = Date.now()) {
  const today = new Date(nowMs);
  const end = Date.UTC(today.getUTCFullYear(), today.getUTCMonth(), today.getUTCDate());
  const start = end - 6 * 86400000;
  let total = 0;
  for (const day of Array.isArray(playDays) ? playDays : []) {
    const date = typeof (day && day.date) === 'string' ? day.date.trim() : '';
    const secs = seconds(day && day.seconds);
    const ms = Date.parse(date + 'T00:00:00Z');
    if (!/^\d{4}-\d{2}-\d{2}$/.test(date) || !Number.isFinite(ms) || secs <= 0) continue;
    if (ms >= start && ms <= end) total += secs;
  }
  return Math.round(total);
}

function cleanProfile(row, playDays) {
  if (!row || typeof row !== 'object') return null;
  const displayName = String(row.display_name || '').trim().slice(0, NAME_MAX);
  if (!displayName) return null;
  const days = cleanDays(playDays);
  return {
    displayName,
    totalSeconds: seconds(row.total_seconds),
    sessionCount: count(row.session_count),
    topGames: cleanGames(row.top_games),
    recentActivity: cleanRecent(row.recent_activity),
    playDays: days,
    weekSeconds: weekSecondsFor(days),
  };
}

async function profileFor(env, name) {
  const res = await rest(env, 'rpc/public_player_profile', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ p_name: name }),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  return rows;
}

// Older live databases still have the first public_player_profile function,
// which has no play_days column. Find that public profile's id by the same
// display name the function matched, so its sessions can be grouped below.
async function profileIdFor(env, displayName) {
  const lower = String(displayName || '').trim().toLowerCase();
  if (!lower) return '';
  const neutral = /^player-([0-9a-f]{6})$/.exec(lower);
  if (!neutral) {
    const res = await rest(
      env,
      `profiles?select=id&leaderboard_opt_in=eq.true&username_key=eq.${encodeURIComponent(lower)}&limit=1`,
    );
    if (!res.ok) throw new Error(`supabase ${res.status}`);
    const rows = await res.json();
    if (!Array.isArray(rows)) throw new Error('supabase shape');
    return rows.length > 0 && rows[0] && typeof rows[0].id === 'string' ? rows[0].id : '';
  }
  for (let offset = 0; offset < 10000; offset += 1000) {
    const res = await rest(
      env,
      `profiles?select=id&leaderboard_opt_in=eq.true&username=is.null&limit=1000&offset=${offset}`,
    );
    if (!res.ok) throw new Error(`supabase ${res.status}`);
    const rows = await res.json();
    if (!Array.isArray(rows)) throw new Error('supabase shape');
    for (const row of rows) {
      const id = String((row && row.id) || '');
      if (`player-${id.replace(/-/g, '').slice(0, 6).toLowerCase()}` === lower) return id;
    }
    if (rows.length < 1000) break;
  }
  return '';
}

// Group the same real sessions that totalSeconds and sessionCount come from
// by UTC day, using the same 371-day window as public_player_profile.
async function daysFromSessions(env, displayName) {
  const id = await profileIdFor(env, displayName);
  if (!id) return [];
  const cutoff = new Date(Date.now() - 371 * 86400000).toISOString();
  const base = `sessions?select=id,started_at,seconds&profile_id=eq.${encodeURIComponent(id)}&seconds=gt.0&started_at=gte.${encodeURIComponent(cutoff)}&order=started_at.asc,id.asc&limit=1000`;
  const totals = new Map();
  for (let offset = 0; offset < 20000; offset += 1000) {
    const res = await rest(env, `${base}&offset=${offset}`);
    if (!res.ok) throw new Error(`supabase ${res.status}`);
    const page = await res.json();
    if (!Array.isArray(page)) throw new Error('supabase shape');
    for (const row of page) {
      const started = Date.parse(row && row.started_at);
      const secs = seconds(row && row.seconds);
      if (!Number.isFinite(started) || secs <= 0) continue;
      const date = new Date(started).toISOString().slice(0, 10);
      totals.set(date, (totals.get(date) || 0) + secs);
    }
    if (page.length < 1000) break;
  }
  return [...totals.entries()]
    .sort((a, b) => a[0].localeCompare(b[0]))
    .map(([date, secs]) => ({ date, seconds: secs }));
}

// Shared by /api/profile and the embeddable SVG cards. Caller validates the
// request method, environment and name. Returns the real public payload or a
// plain unavailable marker; private and unknown profiles return public:false.
export async function loadPublicProfile(env, name) {
  try {
    const rows = await profileFor(env, name);
    const row = rows.length > 0 ? rows[0] : null;
    if (!row || typeof row !== 'object' || !String(row.display_name || '').trim()) {
      return { ok: true, public: false };
    }
    const playDays = Array.isArray(row.play_days)
      ? row.play_days
      : await daysFromSessions(env, row.display_name);
    const profile = cleanProfile(row, playDays);
    if (!profile) return { ok: true, public: false };
    return { ok: true, public: true, profile };
  } catch {
    return null;
  }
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
  const result = await loadPublicProfile(env, name);
  if (!result) return json({ error: 'unavailable' }, 502);
  return json(result);
}
