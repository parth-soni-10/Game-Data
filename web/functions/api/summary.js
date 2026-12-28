// POST /api/summary   body: { "key": "<key or short phrase>", "tzOffset": <minutes>,
//                            "timeZone": "<IANA time zone>", "anchor": "YYYY-MM-DD" }
//
// Takes the key, finds the profile that owns it and returns that profile's
// dashboard data. The old weekly fields stay for the weekly export and older
// clients. `recap` adds Week, Month and Year recaps around `anchor`.
//
// The key goes in the body, never in the URL, and is never logged or echoed.
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY from the environment.

import { buildRecap, gameStoreInfo, steamIconFromPoster } from '../lib/recap.js';
import { findCover } from './posters.js';
import { cleanLayout, defaultTiers } from '../lib/layout.js';

const SCHEMA = 'gamehours';
const PAGE_SIZE = 1000;
const MAX_PAGES = 40;
import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const DAY_MS = 86400000;
const UPSTREAM_TIMEOUT_MS = 8000;
const summaryLimiter = createRateLimiter(120);

export function resetSummaryLimits() {
  summaryLimiter.reset();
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

// Reads every row of a PostgREST query, 1000 at a time, because Supabase caps
// one response at 1000 rows by default. `truncated` is true when there are
// more rows than the 40,000-row cap.
export async function fetchAll(env, path) {
  const rows = [];
  for (let page = 0; page < MAX_PAGES; page++) {
    const from = page * PAGE_SIZE;
    const res = await rest(env, path, { headers: { range: `${from}-${from + PAGE_SIZE - 1}` } });
    if (!res.ok) throw new Error(`supabase ${res.status}`);
    const batch = await res.json();
    if (!Array.isArray(batch)) throw new Error('supabase shape');
    for (const row of batch) rows.push(row);
    if (batch.length < PAGE_SIZE) return { rows, truncated: false };
  }
  // All 40,000 slots are full. Check one more row instead of stopping
  // silently.
  let truncated = false;
  try {
    const from = MAX_PAGES * PAGE_SIZE;
    const probe = await rest(env, path, { headers: { range: `${from}-${from}` } });
    if (probe.ok) {
      const extra = await probe.json();
      if (Array.isArray(extra) && extra.length > 0) truncated = true;
    }
  } catch {
    truncated = true;
  }
  return { rows, truncated };
}

// Older databases may lack the exe/path_pattern columns or the ignored_apps
// table. Fall back to the old shape instead of failing the dashboard.
async function fetchGames(env, pid) {
  // select=* keeps old databases working before the optional poster, entry and
  // app-rule columns are added. Missing columns simply stay undefined.
  try {
    return await fetchAll(env, `games?select=*&profile_id=eq.${pid}&order=id.asc`);
  } catch {
    return fetchAll(env, `games?select=id,name,source&profile_id=eq.${pid}&order=id.asc`);
  }
}

// Fill missing covers from a real source (IGDB when configured, else Steam)
// at fetch time. The result is saved on the game row, so the next request is
// served from the database. A missing cover leaves the plain placeholder.
async function enrichCovers(env, pid, games) {
  const missing = (Array.isArray(games) ? games : []).filter((game) => (
    game &&
    game.id !== null &&
    game.id !== undefined &&
    !safeUrl(game.poster_url ?? game.posterUrl, true)
  ));
  if (missing.length === 0 || !env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) return games;
  let index = 0;
  async function worker() {
    while (index < missing.length) {
      const game = missing[index];
      index += 1;
      try {
        const cover = await findCover(String(game.name || ''), env);
        if (!cover) continue;
        game.poster_url = cover.posterUrl;
        if (!safeUrl(game.artwork_url ?? game.artworkUrl, false)) game.artwork_url = cover.artworkUrl;
        if (game.igdb_id === null || game.igdb_id === undefined) game.igdb_id = cover.igdbId;
        await rest(
          env,
          `games?id=eq.${encodeURIComponent(String(game.id))}&profile_id=eq.${encodeURIComponent(String(pid))}&poster_url=is.null`,
          {
            method: 'PATCH',
            headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
            body: JSON.stringify({
              poster_url: cover.posterUrl,
              artwork_url: cover.artworkUrl,
              igdb_id: cover.igdbId,
            }),
          },
        );
      } catch (_) {
        // A cover lookup or cache write failure never breaks the summary.
      }
    }
  }
  await Promise.all(Array.from({ length: Math.min(4, missing.length) }, () => worker()));
  return games;
}

async function fetchIgnoredApps(env, pid) {
  try {
    return await fetchAll(
      env,
      `ignored_apps?select=exe,path_pattern,name,deleted,updated&profile_id=eq.${pid}&order=exe.asc`,
    );
  } catch {
    return { rows: [], truncated: false };
  }
}

// Active input seconds live in an optional table (session-active.sql). Older
// databases without it simply return an empty map.
async function fetchActive(env, pid) {
  try {
    const rows = await fetchAll(
      env,
      `session_active?select=session_id,active_seconds&profile_id=eq.${encodeURIComponent(pid)}&order=session_id.asc`,
    );
    const map = new Map();
    for (const row of rows.rows) {
      const id = String((row && row.session_id) || '');
      const seconds = Number(row && row.active_seconds);
      if (id && Number.isFinite(seconds) && seconds >= 0) map.set(id, seconds);
    }
    return { map, truncated: false };
  } catch {
    return { map: new Map(), truncated: false };
  }
}

// Custom shelves and tier list live in an optional table (shelves.sql).
async function fetchLayout(env, pid) {
  try {
    const rows = await fetchAll(
      env,
      `profile_layout?select=shelves,tiers&profile_id=eq.${encodeURIComponent(pid)}&limit=1`,
    );
    const row = rows.rows[0];
    if (!row) return { shelves: [], tiers: defaultTiers() };
    return cleanLayout(row.shelves, row.tiers);
  } catch {
    return { shelves: [], tiers: defaultTiers() };
  }
}

const GAME_STATUSES = new Set(['backlog', 'playing', 'on_hold', 'finished', 'completed', 'dropped']);

function gameMeta(row) {
  const status = String((row && row.status) || '').trim().toLowerCase();
  const date = (value) => {
    const text = String(value || '').trim();
    return /^\d{4}-\d{2}-\d{2}$/.test(text) ? text : '';
  };
  const rawHalf = Number(row && (row.half_stars ?? row.halfStars));
  const halfStars = Number.isFinite(rawHalf) ? Math.max(0, Math.min(10, Math.round(rawHalf))) : 0;
  return {
    status: GAME_STATUSES.has(status) ? status : '',
    startedOn: date(row && (row.started_on ?? row.startedOn)),
    finishedOn: date(row && (row.finished_on ?? row.finishedOn)),
    halfStars,
    verdict: String((row && row.verdict) || '').trim().slice(0, 120),
    notes: String((row && row.notes) || '').trim().slice(0, 2000),
  };
}

// Optional game_details table (game-details.sql): status, dates and review
// per game. A missing table returns an empty map so the summary still loads.
async function fetchGameDetails(env, pid) {
  try {
    const rows = await fetchAll(
      env,
      `game_details?select=game_id,status,started_on,finished_on,half_stars,verdict,notes&profile_id=eq.${encodeURIComponent(pid)}&order=game_id.asc`,
    );
    const map = new Map();
    for (const row of rows.rows) {
      const id = String((row && row.game_id) || '');
      if (id) map.set(id, row);
    }
    return { map, truncated: rows.truncated };
  } catch {
    return { map: new Map(), truncated: false };
  }
}

function localWeekdayHour(ms, tz) {
  if (tz.timeZone) {
    const p = zonedParts(ms, tz.timeZone);
    const jsDay = new Date(Date.UTC(p.year, p.month - 1, p.day)).getUTCDay();
    return { day: (jsDay + 6) % 7, hour: p.hour };
  }
  const local = new Date(ms - tz.tzOffset * 60000);
  return { day: (local.getUTCDay() + 6) % 7, hour: local.getUTCHours() };
}

function nextLocalHourMs(ms, tz) {
  if (tz.timeZone) {
    const offset = zoneOffset(ms, tz.timeZone);
    const localWall = ms - offset * 60000;
    const nextWall = (Math.floor(localWall / 3600000) + 1) * 3600000;
    let boundary = nextWall + offset * 60000;
    const refined = zoneOffset(boundary, tz.timeZone);
    if (refined !== offset) boundary = nextWall + refined * 60000;
    return boundary > ms ? boundary : ms + 3600000;
  }
  const local = ms - tz.tzOffset * 60000;
  return (Math.floor(local / 3600000) + 1) * 3600000 + tz.tzOffset * 60000;
}

// Seven Monday-first weekday rows by 24 local-hour cells, in seconds. Uses
// every real session for the profile and respects the visitor's time zone.
export function buildHeatmap(sessions, tz, ignoredIds = new Set()) {
  const grid = Array.from({ length: 7 }, () => Array(24).fill(0));
  for (const s of Array.isArray(sessions) ? sessions : []) {
    const gameId = s && s.game_id !== null && s.game_id !== undefined ? String(s.game_id) : '';
    if (ignoredIds.has(gameId)) continue;
    const start = Date.parse(s && s.started_at);
    const secs = sessionSeconds(s || {});
    if (!Number.isFinite(start) || secs <= 0) continue;
    let cursor = Math.floor(start / 1000) * 1000;
    let remaining = secs * 1000;
    for (let guard = 0; remaining > 0 && guard < 20000; guard++) {
      const boundary = nextLocalHourMs(cursor, tz);
      const take = Math.min(remaining, Math.max(1000, boundary - cursor));
      const slot = localWeekdayHour(cursor, tz);
      grid[slot.day][slot.hour] += take / 1000;
      cursor += take;
      remaining -= take;
    }
  }
  return grid.map((row) => row.map((value) => Math.round(value)));
}

function isoOrNull(value) {
  if (typeof value !== 'string' || !value.trim()) return null;
  const ms = Date.parse(value);
  return Number.isFinite(ms) ? new Date(ms).toISOString() : null;
}

// `devices.last_seen` is refreshed by every upload and by web manual sessions.
// Older databases may not have the table or name column, so a missing value
// never breaks the dashboard. Any row created by the website is named
// "Game Hours Web" by ensureWebDevice; all other rows are desktop PCs.
export function cleanDeviceList(value) {
  if (!Array.isArray(value)) return [];
  const out = [];
  for (const row of value.slice(0, 100)) {
    if (!row || typeof row !== 'object') continue;
    const name = String(row.name || '').trim().slice(0, 80) || 'PC';
    const lastSeen = isoOrNull(row.lastSeen ?? row.last_seen);
    if (!lastSeen) continue;
    out.push({
      name,
      kind: name === 'Game Hours Web' ? 'web' : 'pc',
      lastSeen,
    });
  }
  out.sort((a, b) => b.lastSeen.localeCompare(a.lastSeen) || a.name.localeCompare(b.name));
  return out.slice(0, 50);
}

async function fetchDevices(env, pid) {
  try {
    const res = await rest(
      env,
      `devices?select=id,name,last_seen&profile_id=eq.${encodeURIComponent(pid)}&last_seen=not.is.null&order=last_seen.desc&limit=100`,
    );
    if (!res.ok) return [];
    const rows = await res.json();
    if (!Array.isArray(rows)) return [];
    return cleanDeviceList(rows);
  } catch {
    return [];
  }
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

function normalizeTimeZone(value) {
  if (typeof value !== 'string' || !value.trim()) return '';
  const zone = value.trim();
  try {
    new Intl.DateTimeFormat('en-US', { timeZone: zone });
    return zone;
  } catch {
    return '';
  }
}

const ZONE_FORMATTERS = new Map();

function zoneFormatter(timeZone) {
  let formatter = ZONE_FORMATTERS.get(timeZone);
  if (!formatter) {
    formatter = new Intl.DateTimeFormat('en-US', {
      timeZone,
      hourCycle: 'h23',
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });
    ZONE_FORMATTERS.set(timeZone, formatter);
  }
  return formatter;
}

function zonedParts(ms, timeZone) {
  const formatter = zoneFormatter(timeZone);
  const parts = {};
  for (const part of formatter.formatToParts(new Date(ms))) parts[part.type] = part.value;
  return {
    year: Number(parts.year),
    month: Number(parts.month),
    day: Number(parts.day),
    hour: Number(parts.hour) % 24,
    minute: Number(parts.minute),
    second: Number(parts.second),
  };
}

function zoneDay(ms, timeZone) {
  const p = zonedParts(ms, timeZone);
  return Math.floor(Date.UTC(p.year, p.month - 1, p.day) / DAY_MS);
}

// getTimezoneOffset-style minutes at this instant in the given time zone.
function zoneOffset(ms, timeZone) {
  const p = zonedParts(ms, timeZone);
  const asUtc = Date.UTC(p.year, p.month - 1, p.day, p.hour, p.minute, p.second);
  return Math.round((Math.floor(ms / 1000) * 1000 - asUtc) / 60000);
}

// UTC instant when a local day starts. With a time zone, each day gets its
// own offset, so DST changes do not move sessions to the wrong day or week.
function dayStartMs(dayNum, tz) {
  if (!tz.timeZone) return dayNum * DAY_MS + tz.tzOffset * 60000;
  const utcMidnight = dayNum * DAY_MS;
  const offset = zoneOffset(utcMidnight, tz.timeZone);
  let start = utcMidnight + offset * 60000;
  const refined = zoneOffset(start, tz.timeZone);
  if (refined !== offset) start = utcMidnight + refined * 60000;
  return start;
}

function localDayNumber(ms, tz) {
  if (tz.timeZone) return zoneDay(ms, tz.timeZone);
  return dayNumber(localDate(ms, tz.tzOffset));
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
function splitByLocalDay(startMs, seconds, tz) {
  const chunks = [];
  let cursor = Math.floor(startMs / 1000) * 1000;
  let remainingMs = seconds * 1000;
  for (let guard = 0; remainingMs > 0 && guard < 4000; guard++) {
    const day = localDayNumber(cursor, tz);
    let boundary = dayStartMs(day + 1, tz);
    if (!(boundary > cursor)) boundary = cursor + DAY_MS;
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

function normalizeRuleName(value) {
  return String(value || '')
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9+#]+/g, ' ')
    .trim();
}

function wildcardMatch(pattern, text) {
  const p = String(pattern || '').toLowerCase();
  const t = String(text || '').toLowerCase();
  let pi = 0;
  let ti = 0;
  let star = -1;
  let mark = 0;
  while (ti < t.length) {
    if (pi < p.length && (p[pi] === '?' || p[pi] === t[ti])) {
      pi += 1;
      ti += 1;
    } else if (pi < p.length && p[pi] === '*') {
      star = pi;
      pi += 1;
      mark = ti;
    } else if (star !== -1) {
      pi = star + 1;
      mark += 1;
      ti = mark;
    } else {
      return false;
    }
  }
  while (pi < p.length && p[pi] === '*') pi += 1;
  return pi === p.length;
}

// One rule hides an app by display name, or by executable name plus path
// pattern. Missing identity still matches by name.
function ruleMatches(rule, name, exe, pathPattern) {
  if (!rule || rule.deleted) return false;
  const ruleName = normalizeRuleName(rule.name);
  const gameName = normalizeRuleName(name);
  if (ruleName && gameName && ruleName === gameName) return true;
  const ruleExe = String(rule.exe || '').trim().toLowerCase();
  const gameExe = String(exe || '').trim().toLowerCase();
  if (!ruleExe || !gameExe || ruleExe !== gameExe) return false;
  const pattern = String(rule.pathPattern || rule.path || '').trim().toLowerCase();
  if (!pattern) return true;
  const saved = String(pathPattern || '').trim().toLowerCase();
  return Boolean(saved) && wildcardMatch(pattern, saved);
}

function ignoredRuleList(ignoredApps) {
  return (Array.isArray(ignoredApps) ? ignoredApps : [])
    .filter((rule) => rule && typeof rule === 'object' && rule.deleted !== true)
    .map((rule) => ({
      name: String(rule.name || ''),
      exe: String(rule.exe || ''),
      pathPattern: String(rule.pathPattern !== undefined ? rule.pathPattern : rule.path || ''),
      deleted: false,
    }));
}

// The original seven-day summary and weekly export. Existing clients depend on
// these exact fields. `anchorDate` adds the Week, Month and Year recap.
export function buildSummary(
  profile,
  games,
  sessions,
  tzOffset,
  nowMs,
  ignoredApps = [],
  timeZone = '',
  anchorDate = undefined,
  lastUpdated = null,
  activeBySession = null,
  layout = null,
) {
  const tz = { tzOffset, timeZone: normalizeTimeZone(timeZone) };
  const gamesWithMeta = (Array.isArray(games) ? games : []).map((game) => {
    if (!game || typeof game !== 'object') return game;
    const meta = gameMeta(game);
    return {
      ...game,
      status: meta.status,
      started_on: meta.startedOn,
      finished_on: meta.finishedOn,
      half_stars: meta.halfStars,
      verdict: meta.verdict,
      notes: meta.notes,
    };
  });
  const todayNum = localDayNumber(nowMs, tz);
  const todayLocal = new Date(todayNum * DAY_MS);
  const activeRules = ignoredRuleList(ignoredApps);
  const ignoredIds = new Set();
  for (const g of gamesWithMeta) {
    if (activeRules.some((rule) => ruleMatches(rule, g.name, g.exe, g.path_pattern))) {
      const id = g.id === null || g.id === undefined ? '' : String(g.id);
      if (id) ignoredIds.add(id);
    }
  }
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
  let totalActiveSeconds = 0;
  let weekActiveSeconds = 0;
  let activeSessions = 0;
  const weekStartMs = dayStartMs(weekStartNum, tz);
  const weekEndMs = dayStartMs(todayNum + 1, tz);
  const weekSessions = [];

  const byGame = new Map();
  for (const g of gamesWithMeta) {
    const id = g.id === null || g.id === undefined ? '' : String(g.id);
    if (ignoredIds.has(id)) continue;
    const posterUrl = safeUrl(g.poster_url ?? g.posterUrl, true);
    const iconUrl = safeUrl(g.icon_url ?? g.iconUrl, true) || steamIconFromPoster(posterUrl);
    const store = gameStoreInfo(g, posterUrl, iconUrl);
    const meta = gameMeta(g);
    byGame.set(id, {
      id: g.id ?? null,
      name: String(g.name || 'Unnamed game'),
      source: String(g.source || ''),
      posterUrl,
      artworkUrl: safeUrl(g.artwork_url ?? g.artworkUrl, false),
      iconUrl,
      igdbId: numberOrNull(g.igdb_id ?? g.igdbId),
      storeUrl: store.storeUrl,
      steamAppId: store.steamAppId,
      status: meta.status,
      startedOn: meta.startedOn,
      finishedOn: meta.finishedOn,
      halfStars: meta.halfStars,
      verdict: meta.verdict,
      notes: meta.notes,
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
    if (ignoredIds.has(gameId)) continue;
    const sessionKey = s.id === null || s.id === undefined ? '' : String(s.id);
    const recordedActive = activeBySession ? Number(activeBySession.get(sessionKey)) : 0;
    const active = Number.isFinite(recordedActive) && recordedActive > 0
      ? Math.min(secs, Math.round(recordedActive))
      : 0;
    if (active > 0) activeSessions += 1;
    let bucket = byGame.get(gameId);
    if (!bucket) {
      // A session whose game row is gone still counts toward the totals.
      bucket = {
        id: s.game_id ?? null,
        name: 'Removed game',
        source: '',
        posterUrl: '',
        artworkUrl: '',
        iconUrl: '',
        igdbId: null,
        storeUrl: '',
        steamAppId: null,
        status: '',
        startedOn: '',
        finishedOn: '',
        halfStars: 0,
        verdict: '',
        notes: '',
        seconds: 0,
        days: [0, 0, 0, 0, 0, 0, 0],
      };
      if (activeRules.some((rule) => ruleMatches(rule, bucket.name, '', ''))) {
        byGame.set(gameId, bucket);
        continue;
      }
      byGame.set(gameId, bucket);
    }

    for (const chunk of splitByLocalDay(start, secs, tz)) {
      totalSeconds += chunk.seconds;
      if (chunk.day >= weekStartNum && chunk.day <= todayNum) weekSeconds += chunk.seconds;
      const idx = dayIndex.get(chunk.day);
      if (idx !== undefined) days[idx].seconds += chunk.seconds;
      bucket.seconds += chunk.seconds;
      if (idx !== undefined) bucket.days[idx] += chunk.seconds;
      if (active > 0) {
        const activeChunk = (active * chunk.seconds) / secs;
        totalActiveSeconds += activeChunk;
        if (chunk.day >= weekStartNum && chunk.day <= todayNum) weekActiveSeconds += activeChunk;
      }
    }

    // The export keeps the part of the session inside this week, so a session
    // that starts before Monday is clipped at the week start.
    const from = Math.max(start, weekStartMs);
    const to = Math.min(start + secs * 1000, weekEndMs);
    if (to > from) {
      const inWeek = Math.round((to - from) / 1000);
      if (inWeek > 0) {
        const row = {
          game: bucket.name,
          source: bucket.source,
          startedAt: new Date(from).toISOString(),
          endedAt: new Date(to).toISOString(),
          seconds: inWeek,
        };
        const inWeekActive = active > 0 ? Math.round((active * inWeek) / secs) : 0;
        if (inWeekActive > 0) row.activeSeconds = inWeekActive;
        weekSessions.push(row);
      }
    }
  }

  const gameList = [...byGame.values()].sort((a, b) => b.seconds - a.seconds || a.name.localeCompare(b.name));
  weekSessions.sort((a, b) => a.startedAt.localeCompare(b.startedAt) || a.game.localeCompare(b.game));

  const recapGames = gamesWithMeta.filter((g) => {
    const id = g.id === null || g.id === undefined ? '' : String(g.id);
    return !ignoredIds.has(id);
  });
  const recapSessions = sessions.filter((s) => {
    const id = s.game_id === null || s.game_id === undefined ? '' : String(s.game_id);
    return !ignoredIds.has(id);
  });
  const recap = buildRecap(recapGames, recapSessions, tzOffset, nowMs, anchorDate, tz.timeZone);
  const heatmap = buildHeatmap(recapSessions, tz, ignoredIds);
  const goalNumber = Number(profile && profile.daily_goal_minutes);
  const dailyGoalMinutes = Number.isFinite(goalNumber)
    ? Math.max(0, Math.min(1440, Math.round(goalNumber)))
    : 0;

  return {
    app: 'Game Hours',
    profile: { name: String(profile.name || ''), dailyGoalMinutes },
    dailyGoalMinutes,
    today: dateFromNumber(todayNum),
    weekStart: dateFromNumber(weekStartNum),
    totalSeconds,
    weekSeconds,
    totalActiveSeconds: Math.round(totalActiveSeconds),
    weekActiveSeconds: Math.round(weekActiveSeconds),
    activeSessionCount: activeSessions,
    days: days.map((d) => ({ date: d.date, seconds: d.seconds })),
    games: gameList,
    weekSessions,
    recap,
    heatmap,
    shelves: layout && Array.isArray(layout.shelves) ? layout.shelves : [],
    tiers: layout && layout.tiers ? layout.tiers : defaultTiers(),
    lastUpdated: isoOrNull(lastUpdated),
    truncated: false,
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
  const limit = summaryLimiter.take(clientAddress(request));
  if (!limit.allowed) {
    return json({ error: 'rate_limited' }, 429, {
      'retry-after': String(limit.retryAfter),
    });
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
  const timeZone = normalizeTimeZone(body && body.timeZone);

  try {
    const hash = await hashKey(key);
    const profileRes = await rest(env, `profiles?select=id,name,daily_goal_minutes&key_hash=eq.${encodeURIComponent(hash)}&limit=1`);
    if (!profileRes.ok) return json({ error: 'unavailable' }, 502);
    const profiles = await profileRes.json();
    if (!Array.isArray(profiles) || profiles.length === 0) return json({ error: 'invalid_key' }, 401);
    const profile = profiles[0];

    const pid = encodeURIComponent(String(profile.id));
    const [games, sessions, ignoredApps, deviceRows, active, layout, gameDetails] = await Promise.all([
      fetchGames(env, pid),
      fetchAll(env, `sessions?select=*&profile_id=eq.${pid}&order=id.asc`),
      fetchIgnoredApps(env, pid),
      fetchDevices(env, pid),
      fetchActive(env, pid),
      fetchLayout(env, pid),
      fetchGameDetails(env, pid),
    ]);
    const devices = cleanDeviceList(deviceRows);
    const lastUpdated = devices.length > 0 ? devices[0].lastSeen : null;
    for (const game of games.rows) {
      const detail = gameDetails.map.get(String(game.id));
      if (detail) Object.assign(game, detail);
    }
    await enrichCovers(env, profile.id, games.rows);
    const summary = buildSummary(
      profile,
      games.rows,
      sessions.rows,
      tzOffset,
      Date.now(),
      ignoredApps.rows,
      timeZone,
      anchor,
      lastUpdated,
      active.map,
      layout,
    );
    summary.devices = devices;
    summary.truncated = sessions.truncated || games.truncated || ignoredApps.truncated || gameDetails.truncated;
    return json(summary);
  } catch {
    return json({ error: 'unavailable' }, 502);
  }
}

export async function onRequestPost(context) {
  return onRequest(context);
}
