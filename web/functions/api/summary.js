// POST /api/summary   body: { "key": "<key or short phrase>", "tzOffset": <minutes>, "anchor": "YYYY-MM-DD" }
//
// Takes the key, finds the profile that owns it and returns that profile's
// dashboard data. The old weekly fields stay for the weekly export and older
// clients. `recap` adds Week, Month and Year recaps around `anchor`.
//
// The key goes in the body, never in the URL, and is never logged or echoed.
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY from the environment.

import { buildRecap } from '../lib/recap.js';

const SCHEMA = 'gamehours';
const PAGE_SIZE = 1000;
const MAX_PAGES = 40;
const DAY_MS = 86400000;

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

// Reads every row of a PostgREST query, 1000 at a time, because Supabase caps
// one response at 1000 rows by default.
async function fetchAll(env, path) {
  const rows = [];
  for (let page = 0; page < MAX_PAGES; page++) {
    const from = page * PAGE_SIZE;
    const res = await rest(env, path, { headers: { range: `${from}-${from + PAGE_SIZE - 1}` } });
    if (!res.ok) throw new Error(`supabase ${res.status}`);
    const batch = await res.json();
    if (!Array.isArray(batch)) throw new Error('supabase shape');
    for (const row of batch) rows.push(row);
    if (batch.length < PAGE_SIZE) break;
  }
  return rows;
}

function normalizeKey(value) {
  return value.normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
}

async function hashKey(key) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key));
  let hex = '';
  for (const byte of new Uint8Array(digest)) hex += byte.toString(16).padStart(2, '0');
  return hex;
}

function pad2(n) {
  return String(n).padStart(2, '0');
}

// tzOffset is Date.prototype.getTimezoneOffset(): minutes from local to UTC.
function localDate(ms, tzOffset) {
  return new Date(ms - tzOffset * 60000);
}

function dayNumber(date) {
  return Math.floor(Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate()) / DAY_MS);
}

function dateFromNumber(num) {
  const d = new Date(num * DAY_MS);
  return `${d.getUTCFullYear()}-${pad2(d.getUTCMonth() + 1)}-${pad2(d.getUTCDate())}`;
}

function sessionSeconds(row) {
  const raw = Number(row.seconds);
  if (row.seconds !== null && row.seconds !== undefined && Number.isFinite(raw) && raw >= 0) {
    return Math.round(raw);
  }
  const start = Date.parse(row.started_at);
  const end = Date.parse(row.ended_at);
  if (Number.isFinite(start) && Number.isFinite(end) && end > start) {
    return Math.round((end - start) / 1000);
  }
  return 0;
}

// Split one session into pieces at local midnights, so a session that runs
// past midnight counts on both days and the week total clips at Monday.
function splitByLocalDay(startMs, seconds, tzOffset) {
  const chunks = [];
  let cursor = Math.floor(startMs / 1000) * 1000;
  let remainingMs = seconds * 1000;
  for (let guard = 0; remainingMs > 0 && guard < 4000; guard++) {
    const day = dayNumber(localDate(cursor, tzOffset));
    const boundary = (day + 1) * DAY_MS + tzOffset * 60000;
    const take = Math.min(remainingMs, boundary - cursor);
    if (take <= 0) break;
    chunks.push({ day, seconds: take / 1000 });
    cursor += take;
    remainingMs -= take;
  }
  return chunks;
}

function safeUrl(value, allowData) {
  const text = typeof value === 'string' ? value.trim() : '';
  if (!text) return '';
  if (/^https:\/\//i.test(text)) return text;
  if (allowData && /^data:image\/(?:jpeg|png|webp);base64,[a-z0-9+/=]+$/i.test(text)) return text;
  return '';
}

function numberOrNull(value) {
  const n = Number(value);
  return value !== null && value !== undefined && value !== '' && Number.isFinite(n) ? n : null;
}

// The original seven-day summary and weekly export. Existing clients depend on
// these exact fields.
export function buildSummary(profile, games, sessions, tzOffset, nowMs, anchorDate) {
  const todayLocal = localDate(nowMs, tzOffset);
  const todayNum = dayNumber(todayLocal);

  const days = [];
  for (let i = 6; i >= 0; i--) {
    const num = todayNum - i;
    days.push({ num, date: dateFromNumber(num), seconds: 0 });
  }
  const dayIndex = new Map(days.map((d, i) => [d.num, i]));

  // Week starts on Monday, in the visitor's local time.
  const weekday = (todayLocal.getUTCDay() + 6) % 7;
  const weekStartNum = todayNum - weekday;

  let totalSeconds = 0;
  let weekSeconds = 0;
  const weekStartMs = weekStartNum * DAY_MS + tzOffset * 60000;
  const weekEndMs = (todayNum + 1) * DAY_MS + tzOffset * 60000;
  const weekSessions = [];

  const byGame = new Map();
  for (const g of games) {
    const id = g.id === null || g.id === undefined ? '' : String(g.id);
    byGame.set(id, {
      id: g.id ?? null,
      name: String(g.name || 'Unnamed game'),
      source: String(g.source || ''),
      posterUrl: safeUrl(g.poster_url ?? g.posterUrl, true),
      artworkUrl: safeUrl(g.artwork_url ?? g.artworkUrl, false),
      igdbId: numberOrNull(g.igdb_id ?? g.igdbId),
      seconds: 0,
      days: [0, 0, 0, 0, 0, 0, 0],
    });
  }

  for (const s of sessions) {
    const start = Date.parse(s.started_at);
    if (!Number.isFinite(start)) continue;
    const secs = sessionSeconds(s);
    if (secs <= 0) continue;

    const gameId = s.game_id === null || s.game_id === undefined ? '' : String(s.game_id);
    let bucket = byGame.get(gameId);
    if (!bucket) {
      // A session whose game row is gone still counts toward the totals.
      bucket = {
        id: s.game_id ?? null,
        name: 'Removed game',
        source: '',
        posterUrl: '',
        artworkUrl: '',
        igdbId: null,
        seconds: 0,
        days: [0, 0, 0, 0, 0, 0, 0],
      };
      byGame.set(gameId, bucket);
    }

    for (const chunk of splitByLocalDay(start, secs, tzOffset)) {
      totalSeconds += chunk.seconds;
      if (chunk.day >= weekStartNum && chunk.day <= todayNum) weekSeconds += chunk.seconds;
      const idx = dayIndex.get(chunk.day);
      if (idx !== undefined) days[idx].seconds += chunk.seconds;
      bucket.seconds += chunk.seconds;
      if (idx !== undefined) bucket.days[idx] += chunk.seconds;
    }

    // The export keeps the part of the session inside this week, so a session
    // that starts before Monday is clipped at the week start.
    const from = Math.max(start, weekStartMs);
    const to = Math.min(start + secs * 1000, weekEndMs);
    if (to > from) {
      const inWeek = Math.round((to - from) / 1000);
      if (inWeek > 0) {
        weekSessions.push({
          game: bucket.name,
          source: bucket.source,
          startedAt: new Date(from).toISOString(),
          endedAt: new Date(to).toISOString(),
          seconds: inWeek,
        });
      }
    }
  }

  const gameList = [...byGame.values()].sort((a, b) => b.seconds - a.seconds || a.name.localeCompare(b.name));
  weekSessions.sort((a, b) => a.startedAt.localeCompare(b.startedAt) || a.game.localeCompare(b.game));

  const recap = buildRecap(games, sessions, tzOffset, nowMs, anchorDate);

  return {
    app: 'Game Hours',
    profile: { name: String(profile.name || '') },
    today: dateFromNumber(todayNum),
    weekStart: dateFromNumber(weekStartNum),
    totalSeconds,
    weekSeconds,
    days: days.map((d) => ({ date: d.date, seconds: d.seconds })),
    games: gameList,
    weekSessions,
    recap,
  };
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'POST') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'POST' });
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }

  let body;
  try {
    body = await request.json();
  } catch {
    return json({ error: 'bad_request' }, 400);
  }

  const rawKey = body && typeof body.key === 'string' ? body.key : '';
  const key = normalizeKey(rawKey);
  if (!key || key.length > 200) return json({ error: 'invalid_key' }, 401);

  let tzOffset = Number(body && body.tzOffset);
  if (!Number.isFinite(tzOffset) || Math.abs(tzOffset) > 900) tzOffset = 0;
  const anchor = typeof body.anchor === 'string' ? body.anchor.trim() : '';

  try {
    const hash = await hashKey(key);
    const profileRes = await rest(env, `profiles?select=id,name&key_hash=eq.${encodeURIComponent(hash)}&limit=1`);
    if (!profileRes.ok) return json({ error: 'unavailable' }, 502);
    const profiles = await profileRes.json();
    if (!Array.isArray(profiles) || profiles.length === 0) return json({ error: 'invalid_key' }, 401);
    const profile = profiles[0];

    const pid = encodeURIComponent(String(profile.id));
    // select=* keeps old databases working before the optional poster and
    // entry columns are added. Missing columns simply stay undefined.
    const [games, sessions] = await Promise.all([
      fetchAll(env, `games?select=*&profile_id=eq.${pid}&order=id.asc`),
      fetchAll(env, `sessions?select=*&profile_id=eq.${pid}&order=id.asc`),
    ]);

    return json(buildSummary(profile, games, sessions, tzOffset, Date.now(), anchor));
  } catch {
    return json({ error: 'unavailable' }, 502);
  }
}

export async function onRequestPost(context) {
  return onRequest(context);
}
