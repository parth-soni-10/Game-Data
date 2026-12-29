// POST /api/upload   body: {
//   "keyHash": "<64 lower-case hex>",
//   "device": { "id": "<uuid>", "name": "<computer name>" },
//   "games": [{ "name": "...", "source": "...",
//               "exe": "vlc.exe", "pathPattern": "*\\...\\vlc.exe",
//               "posterUrl": "https://images.igdb.com/...", "artworkUrl": "...", "igdbId": 123,
//               "steamAppId": 730, "iconUrl": "data:image/png;base64,..." }],
//   "sessions": [{ "id": "<local id>", "game": "...", "source": "...",
//                 "startedAt": "<ISO time>", "endedAt": "<ISO time>", "seconds": 3600,
//                 "rating": 4, "finished": true }],
//   "deletedSessions": ["<local id>"],
//   "deletedGames": ["<game name>"],
//   "ignoredApps": [{ "exe": "vlc.exe", "pathPattern": "*\\...", "name": "VLC",
//                     "deleted": false, "updated": 1700000000000 }]
// }
//
// Poster fields, app-rule metadata and the rating and finished entry are
// optional. Games without them keep the metadata already stored. The reply
// carries the full merged ignoredApps rule list for the account, so every
// laptop and the phone dashboard agree.
//
// The desktop app hashes its key the same way as summary.js (trim, lower
// case, single spaces, SHA-256, lower-case hex) and sends only that hash.
// This Function finds the profile for the hash and makes it on first upload.
// The device, its games and its sessions all carry that profile id, so a
// phone that signs in with the key sees what the laptop sent.
//
// Games are matched by (profile_id, name) and sessions by their id, so the
// same session sent twice lands once (upsert, not insert). A session id here
// is a UUID made from the profile id and the laptop's local session id. The
// same local session always maps to the same row, and two accounts can never
// land on each other's row.
//
// A reinstall or a fresh key keeps the local sessions.db but makes a new
// profile id. Without a guard, every old local session would land in the new
// profile as a second row of the same play time. So a new row is not stored
// when another profile already holds a session with the same game name,
// started_at, ended_at and seconds. Existing rows of this profile still
// update in place (edits, ratings, retries), so a full sync stays fast and an
// account key reset (same profile id) keeps its history.
//
// The downloads counter is not touched here. It counts button clicks only.
//
// Uses the same two Cloudflare Pages environment variables as the other
// Functions: SUPABASE_URL and SUPABASE_SERVICE_KEY.

const SCHEMA = 'gamehours';
import { cleanShelves, cleanTiers, defaultTiers } from '../lib/layout.js';
const PAGE_SIZE = 1000;
const MAX_GAMES = 2000;
const MAX_SESSIONS = 20000;
const MAX_DELETES = 5000;
const MAX_RULES = 500;
const MAX_GAME_DETAILS = 5000;
const GAME_STATUSES = new Set(['backlog', 'playing', 'on_hold', 'finished', 'completed', 'dropped']);
const PROFILE_NAME = 'Player';
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
const MAX_POSTER_URL = 2000000;
const MAX_BODY_BYTES = 16 * 1024 * 1024;
const UPSTREAM_TIMEOUT_MS = 8000;
const UPLOAD_WINDOW_MS = 60 * 1000;
const MAX_UPLOADS_PER_WINDOW = 60;
const PROFILE_WINDOW_MS = 60 * 60 * 1000;
const MAX_NEW_PROFILES_PER_WINDOW = 5;
const uploadLimits = new Map();
const profileLimits = new Map();

// Tests call this between cases; each isolate keeps its own counters.
export function resetUploadLimits() {
  uploadLimits.clear();
  profileLimits.clear();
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

class HttpError extends Error {
  constructor(status) {
    super(String(status));
    this.status = status;
  }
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

function cleanText(value, max) {
  if (typeof value !== 'string') return '';
  // Drop control characters, trim, and keep the text within the column size.
  let out = '';
  for (const ch of value) {
    const code = ch.codePointAt(0);
    if (code < 32 || code === 127) continue;
    out += ch;
  }
  return out.trim().slice(0, max);
}

function cleanRating(value) {
  const n = Number(value);
  if (!Number.isFinite(n)) return null;
  const rating = Math.round(n);
  return rating >= 1 && rating <= 5 ? rating : null;
}

function cleanSteamAppId(value) {
  if (typeof value === 'string' && !/^\d+$/.test(value.trim())) return null;
  const n = Number(value);
  if (!Number.isSafeInteger(n) || n <= 0 || n > 4294967295) return null;
  return n;
}

function safePosterUrl(value, allowData) {
  if (typeof value !== 'string') return null;
  const text = value.trim();
  if (!text) return null;
  if (text.length > MAX_POSTER_URL) return null;
  if (/^https:\/\//i.test(text)) return text;
  if (allowData && /^data:image\/(?:jpeg|png|webp);base64,[a-z0-9+/=]+$/i.test(text)) return text;
  return null;
}

// Only send poster columns that the laptop actually named. An older payload
// has no poster keys and keeps the poster already stored on the game row.
function posterFields(item) {
  const fields = {};
  const has = (key) => Object.prototype.hasOwnProperty.call(item, key);
  if (has('posterUrl') || has('poster_url')) {
    fields.poster_url = safePosterUrl(item.posterUrl ?? item.poster_url, true);
  }
  if (has('artworkUrl') || has('artwork_url')) {
    fields.artwork_url = safePosterUrl(item.artworkUrl ?? item.artwork_url, false);
  }
  if (has('iconUrl') || has('icon_url')) {
    fields.icon_url = safePosterUrl(item.iconUrl ?? item.icon_url, true);
  }
  const hasIgdb = has('igdbId') || has('igdb_id');
  const hasSteam = has('steamAppId') || has('steam_app_id');
  // The app now sends the Steam app id it resolved for the cover. When there
  // is no manual IGDB id, store that id in the shared igdb_id column, the
  // same column /api/posters already uses for Steam ids.
  if (hasIgdb) {
    const n = Number(item.igdbId ?? item.igdb_id);
    fields.igdb_id = Number.isFinite(n) && n > 0 ? Math.round(n) : null;
  }
  if (hasSteam && (!fields.igdb_id || !hasIgdb)) {
    const steamId = cleanSteamAppId(item.steamAppId ?? item.steam_app_id);
    if (steamId) fields.igdb_id = steamId;
    else if (!hasIgdb) fields.igdb_id = null;
  }
  return fields;
}

// Returns the dashed lower-case UUID for a dashed or 32-hex id, or null.
function canonicalUuid(value) {
  if (typeof value !== 'string') return null;
  const text = value.trim().toLowerCase();
  const hex = text.replace(/-/g, '');
  if (!/^[0-9a-f]{32}$/.test(hex)) return null;
  if (text.length !== 32 && !UUID_RE.test(text)) return null;
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

async function sessionUuid(profileId, localId) {
  const digest = await crypto.subtle.digest(
    'SHA-256',
    new TextEncoder().encode(`${profileId}:${localId}`),
  );
  const bytes = new Uint8Array(digest).slice(0, 16);
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

// Account fields the desktop app caches so its Settings show the same
// username and leaderboard opt-in as the web profile. Never includes the key hash.
function cleanGoalMinutes(value) {
  if (value === undefined || value === null || value === '') return null;
  const n = Number(value);
  if (!Number.isFinite(n)) return null;
  return Math.max(0, Math.min(1440, Math.round(n)));
}

function accountFromProfile(profile) {
  const id = String((profile && profile.id) || '');
  const username = typeof (profile && profile.username) === 'string'
    ? profile.username.trim()
    : '';
  const fallback = `Player-${id.replace(/-/g, '').toLowerCase().slice(0, 6)}`;
  return {
    username,
    displayName: username || fallback,
    leaderboardOptIn: Boolean(profile && profile.leaderboard_opt_in === true),
  };
}

async function findProfile(env, keyHash) {
  const res = await rest(
    env,
    `profiles?select=id,name,username,leaderboard_opt_in,daily_goal_minutes&key_hash=eq.${encodeURIComponent(keyHash)}&limit=1`,
  );
  if (!res.ok) throw new HttpError(502);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new HttpError(502);
  return rows[0] || null;
}

async function ensureProfile(env, keyHash) {
  const found = await findProfile(env, keyHash);
  if (found) return found;

  const created = await rest(env, 'profiles?on_conflict=key_hash&select=id,name,username,leaderboard_opt_in,daily_goal_minutes', {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      prefer: 'resolution=ignore-duplicates,return=representation',
    },
    body: JSON.stringify([{ key_hash: keyHash, name: PROFILE_NAME }]),
  });
  if (!created.ok) throw new HttpError(502);
  const rows = await created.json();
  if (Array.isArray(rows) && rows[0]) return rows[0];

  // Another request may have made the profile between the read and the insert.
  const again = await findProfile(env, keyHash);
  if (again) return again;
  throw new HttpError(502);
}

async function ensureDevice(env, profileId, raw) {
  const name = cleanText(raw && raw.name, 80) || 'PC';
  const wanted = canonicalUuid(raw && raw.id);
  const now = new Date().toISOString();

  if (wanted) {
    const found = await rest(
      env,
      `devices?select=id&id=eq.${wanted}&profile_id=eq.${profileId}&limit=1`,
    );
    if (!found.ok) throw new HttpError(502);
    const rows = await found.json();
    if (Array.isArray(rows) && rows.length > 0) {
      const update = await rest(env, `devices?id=eq.${wanted}&profile_id=eq.${profileId}`, {
        method: 'PATCH',
        headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
        body: JSON.stringify({ name, last_seen: now }),
      });
      if (!update.ok) throw new HttpError(502);
      return wanted;
    }
    const insert = await rest(env, 'devices', {
      method: 'POST',
      headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
      body: JSON.stringify({ id: wanted, profile_id: profileId, name, last_seen: now }),
    });
    if (insert.ok) return wanted;
    if (insert.status !== 409) throw new HttpError(502);
    // A duplicate upload at the same moment can insert this device first.
    // Re-read before falling back, so the same device never gets a second row.
    const again = await rest(
      env,
      `devices?select=id&id=eq.${wanted}&profile_id=eq.${profileId}&limit=1`,
    );
    if (!again.ok) throw new HttpError(502);
    const againRows = await again.json();
    if (Array.isArray(againRows) && againRows.length > 0) {
      const update = await rest(env, `devices?id=eq.${wanted}&profile_id=eq.${profileId}`, {
        method: 'PATCH',
        headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
        body: JSON.stringify({ name, last_seen: now }),
      });
      if (!update.ok) throw new HttpError(502);
      return wanted;
    }
    // 409 from another profile's device id: let the database give this
    // profile a fresh device row.
  }

  const created = await rest(env, 'devices?select=id', {
    method: 'POST',
    headers: { 'content-type': 'application/json', prefer: 'return=representation' },
    body: JSON.stringify({ profile_id: profileId, name, last_seen: now }),
  });
  if (!created.ok) throw new HttpError(502);
  const rows = await created.json();
  if (!Array.isArray(rows) || !rows[0] || !rows[0].id) throw new HttpError(502);
  return String(rows[0].id);
}

async function fetchGames(env, profileId) {
  const rows = [];
  for (let page = 0; page < 10; page++) {
    const from = page * PAGE_SIZE;
    const res = await rest(
      env,
      `games?select=*&profile_id=eq.${encodeURIComponent(profileId)}&order=id.asc`,
      { headers: { range: `${from}-${from + PAGE_SIZE - 1}` } },
    );
    if (!res.ok) throw new HttpError(502);
    const batch = await res.json();
    if (!Array.isArray(batch)) throw new HttpError(502);
    for (const row of batch) rows.push(row);
    if (batch.length < PAGE_SIZE) break;
  }
  return rows;
}

async function ensureGames(env, profileId, games) {
  const wanted = new Map();
  for (const game of games) {
    const name = cleanText(game.name, 200);
    if (!name) continue;
    wanted.set(name, posterFields(game));
  }
  async function push(chunk, prefer) {
    const res = await rest(env, 'games?on_conflict=profile_id,name', {
      method: 'POST',
      headers: { 'content-type': 'application/json', prefer },
      body: JSON.stringify(chunk),
    });
    return res.ok;
  }
  for (let index = 0; index < games.length; index += 500) {
    const fullChunk = [];
    const noIconMetaChunk = [];
    const posterChunk = [];
    const noIconPosterChunk = [];
    const plainChunk = [];
    for (const game of games.slice(index, index + 500)) {
      const name = cleanText(game.name, 200);
      if (!name) continue;
      const base = {
        profile_id: profileId,
        name,
        source: cleanText(game.source, 40) || null,
      };
      const poster = posterFields(game);
      const posterNoIcon = { ...poster };
      delete posterNoIcon.icon_url;
      const exe = cleanText(game.exe, 200).toLowerCase();
      const pattern = cleanText(
        game.pathPattern !== undefined ? game.pathPattern : game.path,
        400,
      ).toLowerCase();
      const meta = {
        ...(exe ? { exe } : {}),
        ...(pattern ? { path_pattern: pattern } : {}),
      };
      const withPoster = { ...base, ...poster };
      const withPosterNoIcon = { ...base, ...posterNoIcon };
      fullChunk.push({ ...withPoster, ...meta });
      noIconMetaChunk.push({ ...withPosterNoIcon, ...meta });
      posterChunk.push(withPoster);
      noIconPosterChunk.push(withPosterNoIcon);
      plainChunk.push(base);
    }
    const hasMeta = fullChunk.some((row) => 'exe' in row || 'path_pattern' in row);
    const hasPoster = posterChunk.some(
      (row) => 'poster_url' in row || 'artwork_url' in row || 'igdb_id' in row || 'icon_url' in row,
    );
    const hasIcon = posterChunk.some((row) => 'icon_url' in row);
    let ok = false;
    if (hasMeta) {
      ok = await push(fullChunk, 'resolution=merge-duplicates,return=minimal');
    }
    if (!ok && hasMeta && hasIcon) {
      // Older database without icon_url yet: keep saving app metadata and
      // the other poster fields.
      ok = await push(noIconMetaChunk, 'resolution=merge-duplicates,return=minimal');
    }
    if (!ok && (hasMeta || hasPoster)) {
      // Older database without the app metadata or poster columns: keep
      // storing the game without the missing columns.
      ok = await push(
        posterChunk,
        hasMeta
          ? 'resolution=ignore-duplicates,return=minimal'
          : 'resolution=merge-duplicates,return=minimal',
      );
    }
    if (!ok && hasMeta && hasIcon) {
      ok = await push(noIconPosterChunk, 'resolution=ignore-duplicates,return=minimal');
    }
    if (!ok && !hasMeta && hasIcon) {
      ok = await push(noIconPosterChunk, 'resolution=merge-duplicates,return=minimal');
    }
    if (!ok && hasPoster) {
      ok = await push(
        plainChunk,
        hasMeta
          ? 'resolution=ignore-duplicates,return=minimal'
          : 'resolution=merge-duplicates,return=minimal',
      );
    }
    if (!ok) {
      ok = await push(plainChunk, 'resolution=merge-duplicates,return=minimal');
    }
    if (!ok) throw new HttpError(502);
  }
  const rows = await fetchGames(env, profileId);
  // An existing game keeps its row. Update only the poster fields that came
  // in this payload and actually changed.
  for (const row of rows) {
    const fields = wanted.get(String(row.name));
    if (!fields || Object.keys(fields).length === 0) continue;
    const patch = {};
    for (const [key, value] of Object.entries(fields)) {
      if ((row[key] ?? null) !== value) patch[key] = value;
    }
    if (Object.keys(patch).length === 0) continue;
    const patchUrl = `games?id=eq.${encodeURIComponent(String(row.id))}&profile_id=eq.${encodeURIComponent(profileId)}`;
    const patchRow = (body) => rest(env, patchUrl, {
      method: 'PATCH',
      headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
      body: JSON.stringify(body),
    });
    const res = await patchRow(patch);
    if (!res.ok && 'icon_url' in patch) {
      // Older database without icon_url: still save every other changed field.
      const legacy = { ...patch };
      delete legacy.icon_url;
      if (Object.keys(legacy).length > 0) {
        const retry = await patchRow(legacy);
        if (!retry.ok) throw new HttpError(502);
      }
    } else if (!res.ok) {
      throw new HttpError(502);
    }
  }
  return new Map(rows.map((row) => [String(row.name), row.id]));
}

async function existingReviews(env, profileId, ids) {
  const found = new Map();
  for (let index = 0; index < ids.length; index += 100) {
    const chunk = ids.slice(index, index + 100);
    if (chunk.length === 0) continue;
    const res = await rest(
      env,
      `sessions?select=id,rating,finished&profile_id=eq.${encodeURIComponent(profileId)}&id=in.(${chunk.map(encodeURIComponent).join(',')})`,
    );
    if (!res.ok) throw new HttpError(502);
    const batch = await res.json();
    if (!Array.isArray(batch)) throw new HttpError(502);
    for (const row of batch) found.set(String(row.id), row);
  }
  return found;
}

// One key for the content a copied session repeats. Timestamps are compared
// as times, because PostgREST can return the same instant with a different
// offset spelling.
function sessionContentKey(gameName, startedAt, endedAt, seconds) {
  const game = typeof gameName === 'string' ? gameName : '';
  const start = Date.parse(startedAt);
  const end = Date.parse(endedAt);
  const secs = Math.round(Number(seconds));
  if (!game || !Number.isFinite(start) || !Number.isFinite(end) || !Number.isFinite(secs)) {
    return null;
  }
  return `${game}\u001f${start}\u001f${end}\u001f${secs}`;
}

// Content keys of sessions already stored under any other profile, limited to
// the start times of the new rows. A reinstall repeats old sessions with the
// same times, so this is small in normal use and covers every copy in one
// pass when it is not.
const DUPLICATE_START_CHUNK = 80;
const DUPLICATE_MAX_PAGES = 20;
async function otherProfileSessionKeys(env, profileId, rows, gameNames) {
  const starts = [...new Set(rows.map((row) => row.started_at))];
  const keys = new Set();
  for (let index = 0; index < starts.length; index += DUPLICATE_START_CHUNK) {
    const chunk = starts.slice(index, index + DUPLICATE_START_CHUNK);
    const list = chunk.map(encodeURIComponent).join(',');
    const candidates = [];
    for (let page = 0; page < DUPLICATE_MAX_PAGES; page++) {
      const from = page * PAGE_SIZE;
      const res = await rest(
        env,
        `sessions?select=profile_id,started_at,ended_at,seconds,game_id&profile_id=neq.${encodeURIComponent(profileId)}&started_at=in.(${list})&order=id.asc`,
        { headers: { range: `${from}-${from + PAGE_SIZE - 1}` } },
      );
      if (!res.ok) throw new HttpError(502);
      const batch = await res.json();
      if (!Array.isArray(batch)) throw new HttpError(502);
      for (const row of batch) candidates.push(row);
      if (batch.length < PAGE_SIZE) break;
    }
    if (candidates.length === 0) continue;
    const gameNamesById = new Map(gameNames);
    const missing = [...new Set(
      candidates
        .map((row) => String(row.game_id || ''))
        .filter((id) => id && !gameNamesById.has(id)),
    )];
    for (let offset = 0; offset < missing.length; offset += 100) {
      const ids = missing.slice(offset, offset + 100).map(encodeURIComponent).join(',');
      const res = await rest(env, `games?select=id,name&id=in.(${ids})&limit=1000`);
      if (!res.ok) throw new HttpError(502);
      const batch = await res.json();
      if (!Array.isArray(batch)) throw new HttpError(502);
      for (const game of batch) {
        gameNamesById.set(String(game.id), String(game.name ?? ''));
      }
    }
    for (const row of candidates) {
      const name = gameNamesById.get(String(row.game_id || ''));
      const key = sessionContentKey(name, row.started_at, row.ended_at, row.seconds);
      if (key) keys.add(key);
    }
  }
  return keys;
}

// One rule in API shape. Keeps the fields small and rejects empty junk.
function cleanRule(raw) {
  if (!raw || typeof raw !== 'object') return null;
  const exe = cleanText(raw.exe, 200).toLowerCase();
  const rawPath = raw.pathPattern !== undefined ? raw.pathPattern : raw.path;
  const pathPattern = cleanText(rawPath, 400).toLowerCase();
  const name = cleanText(raw.name, 200);
  if (!exe && !pathPattern && !name) return null;
  const deleted = raw.deleted === true;
  let updated = Number(raw.updated);
  if (!Number.isFinite(updated) || updated < 0) updated = 0;
  updated = Math.floor(Math.min(updated, Number.MAX_SAFE_INTEGER));
  return { exe, pathPattern, name, deleted, updated };
}

function normalizeRuleName(value) {
  return String(value || '')
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9+#]+/g, ' ')
    .trim();
}

function ruleKey(rule) {
  const exe = String(rule.exe || '').toLowerCase();
  const pathPattern = String(
    rule.pathPattern !== undefined ? rule.pathPattern : rule.path_pattern || rule.path || '',
  ).toLowerCase();
  if (exe || pathPattern) return `app:${exe}\u001f${pathPattern}`;
  return `name:${normalizeRuleName(rule.name)}`;
}

function publicRule(row) {
  return {
    exe: String(row.exe || ''),
    pathPattern: String(row.path_pattern !== undefined ? row.path_pattern : row.pathPattern || ''),
    name: String(row.name || ''),
    deleted: row.deleted === true,
    updated: Number(row.updated) || 0,
  };
}

// All rules for one profile, older tables without gamehours.ignored_apps
// return null so upload and summary still work before the migration.
async function fetchIgnoredApps(env, profileId) {
  const rows = [];
  for (let page = 0; page < 10; page++) {
    try {
      const res = await rest(
        env,
        `ignored_apps?select=exe,path_pattern,name,deleted,updated&profile_id=eq.${encodeURIComponent(profileId)}&order=exe.asc`,
        { headers: { range: `${page * PAGE_SIZE}-${page * PAGE_SIZE + PAGE_SIZE - 1}` } },
      );
      if (!res.ok) return null;
      const batch = await res.json();
      if (!Array.isArray(batch)) return null;
      for (const row of batch) rows.push(publicRule(row));
      if (batch.length < PAGE_SIZE) break;
    } catch {
      return null;
    }
  }
  return rows;
}

function ruleWins(incoming, existing) {
  if (!existing) return true;
  return (
    incoming.updated > existing.updated ||
    (incoming.updated === existing.updated && incoming.deleted && !existing.deleted)
  );
}

async function syncIgnoredApps(env, profileId, rawRules) {
  const current = await fetchIgnoredApps(env, profileId);
  if (current === null) return [];
  const byKey = new Map(current.map((rule) => [ruleKey(rule), rule]));
  const winners = [];
  for (const raw of rawRules.slice(0, MAX_RULES)) {
    const rule = cleanRule(raw);
    if (!rule) continue;
    const key = ruleKey(rule);
    if (ruleWins(rule, byKey.get(key))) {
      byKey.set(key, rule);
      winners.push(rule);
    }
  }
  for (let index = 0; index < winners.length; index += 200) {
    const chunk = winners.slice(index, index + 200).map((rule) => ({
      profile_id: profileId,
      rule_key: ruleKey(rule),
      exe: rule.exe,
      path_pattern: rule.pathPattern,
      name: rule.name,
      deleted: rule.deleted,
      updated: rule.updated,
    }));
    const headers = {
      'content-type': 'application/json',
      prefer: 'resolution=merge-duplicates,return=minimal',
    };
    let res = await rest(env, 'ignored_apps?on_conflict=profile_id,rule_key', {
      method: 'POST',
      headers,
      body: JSON.stringify(chunk),
    });
    if (!res.ok) {
      // Before app-rule-key.sql runs there is no rule_key column. Keep the old
      // conflict key working until the migration is applied.
      const legacy = chunk.map(({ rule_key, ...rule }) => rule);
      res = await rest(env, 'ignored_apps?on_conflict=profile_id,exe,path_pattern', {
        method: 'POST',
        headers,
        body: JSON.stringify(legacy),
      });
    }
    if (!res.ok) return null;
  }
  return [...byKey.values()];
}

async function removeDeletedGames(env, profileId, rawNames) {
  const names = [];
  const seen = new Set();
  for (const raw of rawNames.slice(0, MAX_DELETES)) {
    const name = cleanText(raw, 200);
    if (!name || seen.has(name.toLowerCase())) continue;
    seen.add(name.toLowerCase());
    names.push(name);
  }
  if (names.length === 0) return 0;
  const rows = await fetchGames(env, profileId);
  const targets = rows.filter((row) => seen.has(String(row.name || '').toLowerCase()));
  const pid = encodeURIComponent(profileId);
  for (const target of targets) {
    const gid = encodeURIComponent(String(target.id));
    const sessions = await rest(env, `sessions?game_id=eq.${gid}&profile_id=eq.${pid}`, {
      method: 'DELETE',
      headers: { prefer: 'return=minimal' },
    });
    if (!sessions.ok) throw new HttpError(502);
    const games = await rest(env, `games?id=eq.${gid}&profile_id=eq.${pid}`, {
      method: 'DELETE',
      headers: { prefer: 'return=minimal' },
    });
    if (!games.ok) throw new HttpError(502);
  }
  const rules = await fetchIgnoredApps(env, profileId);
  if (rules) {
    for (const rule of rules) {
      if (!seen.has(String(rule.name || '').toLowerCase())) continue;
      const res = await rest(
        env,
        `ignored_apps?profile_id=eq.${pid}&exe=eq.${encodeURIComponent(rule.exe)}&path_pattern=eq.${encodeURIComponent(rule.pathPattern)}`,
        { method: 'DELETE', headers: { prefer: 'return=minimal' } },
      );
      if (!res.ok) throw new HttpError(502);
    }
  }
  return targets.length;
}

// Optional profile_layout table (shelves.sql): a missing table never fails
// an upload. Saves the sanitized shelves and tier list from the desktop app.
async function saveLayout(env, profileId, shelves, tiers) {
  try {
    await rest(env, 'profile_layout?on_conflict=profile_id', {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        prefer: 'resolution=merge-duplicates,return=minimal',
      },
      body: JSON.stringify({
        profile_id: profileId,
        shelves,
        tiers,
        updated_at: new Date().toISOString(),
      }),
    });
  } catch (_) {
    // Optional table: the rest of the upload still succeeds.
  }
}

function cleanGameStatus(value) {
  const status = cleanText(value, 40).toLowerCase();
  return GAME_STATUSES.has(status) ? status : '';
}

function cleanGameDate(value) {
  const text = cleanText(value, 10);
  if (!/^\d{4}-\d{2}-\d{2}$/.test(text)) return null;
  const parsed = Date.parse(text + 'T00:00:00Z');
  if (!Number.isFinite(parsed) || new Date(parsed).toISOString().slice(0, 10) !== text) return null;
  return text;
}

function cleanHalfStars(value) {
  const n = Number(value);
  if (!Number.isFinite(n)) return 0;
  const whole = Math.round(n);
  return whole >= 1 && whole <= 10 ? whole : 0;
}

// Optional game status, dates and review table (game-details.sql). A missing
// table never fails the upload; an empty list clears the profile's rows.
async function saveGameDetails(env, profileId, rawDetails, gamesByName) {
  const rows = [];
  const seen = new Set();
  const byLower = new Map();
  for (const [name, id] of gamesByName) byLower.set(String(name).toLowerCase(), id);
  for (const item of (Array.isArray(rawDetails) ? rawDetails : []).slice(0, MAX_GAME_DETAILS)) {
    if (!item || typeof item !== 'object') continue;
    const name = cleanText(item.name, 200);
    if (!name || seen.has(name)) continue;
    const gameId = gamesByName.get(name) || byLower.get(name.toLowerCase());
    if (!gameId) continue;
    const status = cleanGameStatus(item.status);
    const startedOn = cleanGameDate(item.startedOn ?? item.started_on);
    const finishedOn = cleanGameDate(item.finishedOn ?? item.finished_on);
    const halfStars = cleanHalfStars(item.halfStars ?? item.half_stars);
    const verdict = cleanText(item.verdict, 120);
    const notes = cleanText(item.notes, 2000);
    if (!status && !startedOn && !finishedOn && !halfStars && !verdict && !notes) continue;
    seen.add(name);
    rows.push({
      profile_id: profileId,
      game_id: gameId,
      status,
      started_on: startedOn,
      finished_on: finishedOn,
      half_stars: halfStars,
      verdict,
      notes,
      updated_at: new Date().toISOString(),
    });
  }
  const pid = encodeURIComponent(profileId);
  try {
    for (let index = 0; index < rows.length; index += 200) {
      const chunk = rows.slice(index, index + 200);
      const res = await rest(env, 'game_details?on_conflict=profile_id,game_id', {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          prefer: 'resolution=merge-duplicates,return=minimal',
        },
        body: JSON.stringify(chunk),
      });
      if (!res.ok) return;
    }
    const ids = rows.map((row) => row.game_id).filter(Boolean);
    const path = ids.length
      ? `game_details?profile_id=eq.${pid}&game_id=not.in.(${ids.map(encodeURIComponent).join(',')})`
      : `game_details?profile_id=eq.${pid}`;
    await rest(env, path, { method: 'DELETE', headers: { prefer: 'return=minimal' } });
  } catch (_) {
    // Optional table: the rest of the upload still succeeds.
  }
}

async function pushSessions(env, profileId, deviceId, sessions, gamesByName) {
  const activeRows = new Map();
  const byId = new Map();
  const reviewKeys = new Map();
  const gameNames = new Map();
  for (const item of sessions) {
    if (!item || typeof item !== 'object') continue;
    const localId = cleanText(item.id, 200);
    const game = cleanText(item.game, 200);
    if (!localId || !game) continue;
    const started = Date.parse(item.startedAt);
    if (!Number.isFinite(started)) continue;
    let ended = Date.parse(item.endedAt);
    if (!Number.isFinite(ended) || ended < started) ended = started;
    let seconds = Math.round(Number(item.seconds));
    if (!Number.isFinite(seconds) || seconds < 0) {
      seconds = Math.round((ended - started) / 1000);
    }
    seconds = Math.max(0, Math.min(2147483647, Math.round(seconds)));
    const id = await sessionUuid(profileId, localId);
    const gameId = gamesByName.get(game);
    const rawActive = Math.round(Number(item.activeSeconds));
    if (Number.isFinite(rawActive) && rawActive > 0) {
      activeRows.set(id, {
        session_id: id,
        profile_id: profileId,
        active_seconds: Math.min(seconds, rawActive),
      });
    }
    // A payload key that is present replaces the entry (null, [] and false
    // clear it). A key that is missing keeps what the database already has,
    // so an older app version cannot wipe a review added on a newer one.
    const has = (key) => Object.prototype.hasOwnProperty.call(item, key);
    reviewKeys.set(id, {
      rating: has('rating'),
      finished: has('finished'),
    });
    byId.set(id, {
      id,
      profile_id: profileId,
      device_id: deviceId,
      game_id: gameId === undefined ? null : gameId,
      started_at: new Date(started).toISOString(),
      ended_at: new Date(ended).toISOString(),
      seconds,
      rating: cleanRating(item.rating),
      finished: item.finished === true,
    });
    gameNames.set(id, game);
  }

  let rows = [...byId.values()];
  // One read of the rows this profile already owns serves both the review
  // merge and the copied-row check below.
  const previous = rows.length > 0
    ? await existingReviews(env, profileId, rows.map((row) => row.id))
    : new Map();
  const fresh = rows.filter((row) => !previous.has(row.id));
  let copied = 0;
  if (fresh.length > 0) {
    const taken = await otherProfileSessionKeys(env, profileId, fresh, gameNames);
    rows = rows.filter((row) => {
      if (previous.has(row.id)) return true;
      const key = sessionContentKey(
        gameNames.get(row.id),
        row.started_at,
        row.ended_at,
        row.seconds,
      );
      if (key && taken.has(key)) {
        copied += 1;
        return false;
      }
      return true;
    });
  }
  const partial = rows.filter((row) => {
    const keys = reviewKeys.get(row.id);
    return keys && (!keys.rating || !keys.finished);
  });
  for (const row of partial) {
    const keys = reviewKeys.get(row.id);
    const old = previous.get(row.id);
    if (!old) continue;
    if (!keys.rating) row.rating = old.rating ?? null;
    if (!keys.finished) row.finished = old.finished === true;
  }
  for (let index = 0; index < rows.length; index += 200) {
    const chunk = rows.slice(index, index + 200);
    const res = await rest(env, 'sessions?on_conflict=id', {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        prefer: 'resolution=merge-duplicates,return=minimal',
      },
      body: JSON.stringify(chunk),
    });
    if (!res.ok) throw new HttpError(502);
  }
  // Active input time is stored in its own optional table, so an older
  // database without session-active.sql never fails the upload.
  if (activeRows.size > 0) {
    const activeList = [...activeRows.values()];
    for (let index = 0; index < activeList.length; index += 200) {
      const chunk = activeList.slice(index, index + 200);
      try {
        await rest(env, 'session_active?on_conflict=session_id', {
          method: 'POST',
          headers: {
            'content-type': 'application/json',
            prefer: 'resolution=merge-duplicates,return=minimal',
          },
          body: JSON.stringify(chunk),
        });
      } catch (_) {
        // Optional table: upload continues without active time.
      }
    }
  }
  return { saved: rows.length, copied };
}

// A full sync sends every live local session and its id list. Remove rows
// uploaded by this same device that are no longer local (for example a
// delete whose queue entry was lost). Other devices keep their own rows.
async function pruneDeviceSessions(env, profileId, deviceId, keepLocalIds) {
  const keep = new Set();
  for (const raw of keepLocalIds.slice(0, MAX_SESSIONS)) {
    const localId = cleanText(raw, 200);
    if (!localId) continue;
    keep.add(await sessionUuid(profileId, localId));
  }
  const pid = encodeURIComponent(profileId);
  const did = encodeURIComponent(deviceId);
  const rows = [];
  for (let page = 0; page < 20; page++) {
    const from = page * PAGE_SIZE;
    const res = await rest(
      env,
      `sessions?select=id&profile_id=eq.${pid}&device_id=eq.${did}&order=id.asc`,
      { headers: { range: `${from}-${from + PAGE_SIZE - 1}` } },
    );
    if (!res.ok) throw new HttpError(502);
    const batch = await res.json();
    if (!Array.isArray(batch)) throw new HttpError(502);
    for (const row of batch) rows.push(row);
    if (batch.length < PAGE_SIZE) break;
  }
  const extra = rows.map((row) => String(row.id || '')).filter((id) => id && !keep.has(id));
  for (let index = 0; index < extra.length; index += 100) {
    const chunk = extra.slice(index, index + 100).map(encodeURIComponent);
    const res = await rest(
      env,
      `sessions?id=in.(${chunk.join(',')})&profile_id=eq.${pid}&device_id=eq.${did}`,
      { method: 'DELETE', headers: { prefer: 'return=minimal' } },
    );
    if (!res.ok) throw new HttpError(502);
  }
  return extra.length;
}

async function removeSessions(env, profileId, localIds) {
  const ids = [];
  const seen = new Set();
  for (const raw of localIds.slice(0, MAX_DELETES)) {
    const localId = cleanText(raw, 200);
    if (!localId) continue;
    const id = await sessionUuid(profileId, localId);
    if (seen.has(id)) continue;
    seen.add(id);
    ids.push(id);
  }
  for (let index = 0; index < ids.length; index += 100) {
    const chunk = ids.slice(index, index + 100);
    const res = await rest(
      env,
      `sessions?id=in.(${chunk.join(',')})&profile_id=eq.${encodeURIComponent(profileId)}`,
      {
        method: 'DELETE',
        headers: { prefer: 'return=minimal' },
      },
    );
    if (!res.ok) throw new HttpError(502);
  }
  return ids.length;
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'POST') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'POST' });
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }

  let text;
  try {
    text = await request.text();
  } catch {
    return json({ error: 'bad_request' }, 400);
  }
  if (new TextEncoder().encode(text).length > MAX_BODY_BYTES) {
    return json({ error: 'payload_too_large' }, 413);
  }
  let body;
  try {
    body = JSON.parse(text);
  } catch {
    return json({ error: 'bad_request' }, 400);
  }
  if (!body || typeof body !== 'object' || Array.isArray(body)) {
    return json({ error: 'bad_request' }, 400);
  }

  const keyHash = typeof body.keyHash === 'string' ? body.keyHash.trim().toLowerCase() : '';
  if (!/^[0-9a-f]{64}$/.test(keyHash)) {
    return json({ error: 'invalid_key' }, 401);
  }

  // Rate limit before parsing large arrays or building the game map.
  const address = clientAddress(request);
  const requestLimit = takeRateLimit(
    uploadLimits,
    address,
    MAX_UPLOADS_PER_WINDOW,
    UPLOAD_WINDOW_MS,
  );
  if (!requestLimit.allowed) {
    return json({ error: 'rate_limited' }, 429, {
      'retry-after': String(requestLimit.retryAfter),
    });
  }

  const rawDevice = body.device && typeof body.device === 'object' ? body.device : {};
  const rawSessions = Array.isArray(body.sessions) ? body.sessions.slice(0, MAX_SESSIONS) : [];
  const rawDeleted = Array.isArray(body.deletedSessions) ? body.deletedSessions.slice(0, MAX_DELETES) : [];
  const rawGames = Array.isArray(body.games) ? body.games.slice(0, MAX_GAMES) : [];
  const rawDeletedGames = Array.isArray(body.deletedGames) ? body.deletedGames.slice(0, MAX_DELETES) : [];
  const rawIgnored = Array.isArray(body.ignoredApps) ? body.ignoredApps.slice(0, MAX_RULES) : [];
  const hasGameDetails = Object.prototype.hasOwnProperty.call(body, 'gameDetails');
  const rawGameDetails = hasGameDetails && Array.isArray(body.gameDetails)
    ? body.gameDetails.slice(0, MAX_GAME_DETAILS)
    : [];
  const hasShelves = Object.prototype.hasOwnProperty.call(body, 'shelves');
  const hasTiers = Object.prototype.hasOwnProperty.call(body, 'tiers');
  const rawGoal = Object.prototype.hasOwnProperty.call(body, 'dailyGoalMinutes')
    ? cleanGoalMinutes(body.dailyGoalMinutes)
    : null;
  const fullSync = body.fullSync === true && Array.isArray(body.keepSessionIds);
  const rawKeep = fullSync ? body.keepSessionIds : [];

  // One row per game name. Games named only by a session are still added.
  // A poster sent with a game is kept with that game.
  const gameMap = new Map();
  for (const item of [...rawGames, ...rawSessions]) {
    if (!item || typeof item !== 'object') continue;
    const name = cleanText(item.name !== undefined ? item.name : item.game, 200);
    if (!name) continue;
    const current = gameMap.get(name);
    if (!current) {
      gameMap.set(name, {
        name,
        source: cleanText(item.source, 40),
        exe: cleanText(item.exe, 200).toLowerCase(),
        pathPattern: cleanText(
          item.pathPattern !== undefined ? item.pathPattern : item.path,
          400,
        ).toLowerCase(),
        ...posterFields(item),
      });
      continue;
    }
    if (!current.exe) current.exe = cleanText(item.exe, 200).toLowerCase();
    if (!current.pathPattern) {
      current.pathPattern = cleanText(
        item.pathPattern !== undefined ? item.pathPattern : item.path,
        400,
      ).toLowerCase();
    }
    const fields = posterFields(item);
    for (const [key, value] of Object.entries(fields)) {
      if (!(key in current) || current[key] === null) current[key] = value;
    }
  }
  if (hasGameDetails) {
    for (const item of rawGameDetails) {
      if (!item || typeof item !== 'object') continue;
      const name = cleanText(item.name, 200);
      if (!name || gameMap.has(name) || gameMap.size >= MAX_GAMES) continue;
      gameMap.set(name, { name, source: '', exe: '', pathPattern: '', ...posterFields(item) });
    }
  }
  const games = [...gameMap.values()].slice(0, MAX_GAMES);

  try {
    let profile = await findProfile(env, keyHash);
    if (!profile) {
      const hasData =
        games.length > 0 ||
        rawDeleted.some((id) => cleanText(id, 200)) ||
        rawIgnored.some((rule) => cleanRule(rule) !== null) ||
        rawDeletedGames.some((name) => cleanText(name, 200));
      const hasRawInput =
        rawGames.length > 0 ||
        rawSessions.length > 0 ||
        rawDeleted.length > 0 ||
        rawIgnored.length > 0 ||
        rawDeletedGames.length > 0;
      if (!canonicalUuid(rawDevice.id) || (hasRawInput && !hasData)) {
        // A junk-only upload or one without a device id must not make a
        // profile. A real first app start has empty lists and its device id,
        // so it must create the profile before the first game session; the
        // key has to work for dashboard sign-in right after install.
        return json({ error: 'profile_creation_refused' }, 400);
      }
      const profileLimit = takeRateLimit(
        profileLimits,
        address,
        MAX_NEW_PROFILES_PER_WINDOW,
        PROFILE_WINDOW_MS,
      );
      if (!profileLimit.allowed) {
        return json({ error: 'rate_limited' }, 429, {
          'retry-after': String(profileLimit.retryAfter),
        });
      }
      profile = await ensureProfile(env, keyHash);
    }
    if (rawGoal !== null && Number(profile.daily_goal_minutes || 0) !== rawGoal) {
      const saved = await rest(
        env,
        `profiles?id=eq.${encodeURIComponent(String(profile.id))}`,
        {
          method: 'PATCH',
          headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
          body: JSON.stringify({ daily_goal_minutes: rawGoal }),
        },
      );
      if (!saved.ok) throw new HttpError(502);
      profile.daily_goal_minutes = rawGoal;
    }
    const profileId = String(profile.id);
    const deviceId = await ensureDevice(env, profileId, rawDevice);
    const gamesByName = await ensureGames(env, profileId, games);
    if (hasGameDetails) {
      await saveGameDetails(env, profileId, rawGameDetails, gamesByName);
    }
    if (hasShelves || hasTiers) {
      await saveLayout(
        env,
        profileId,
        hasShelves ? cleanShelves(body.shelves) : [],
        hasTiers ? cleanTiers(body.tiers) : defaultTiers(),
      );
    }
    const pushed = await pushSessions(env, profileId, deviceId, rawSessions, gamesByName);
    const saved = pushed.saved;
    const removed = await removeSessions(env, profileId, rawDeleted);
    const synced = await syncIgnoredApps(env, profileId, rawIgnored);
    const deletedGames = await removeDeletedGames(env, profileId, rawDeletedGames);
    const pruned = fullSync
      ? await pruneDeviceSessions(env, profileId, deviceId, rawKeep)
      : 0;
    const rulesNow = await fetchIgnoredApps(env, profileId);
    return json({
      ok: true,
      deviceId,
      games: games.length,
      sessions: saved,
      duplicateSessionsSkipped: pushed.copied,
      deleted: removed,
      pruned,
      deletedGames,
      ignoredApps: Array.isArray(rulesNow) ? rulesNow : synced || [],
      account: accountFromProfile(profile),
    });
  } catch (err) {
    if (err instanceof HttpError) return json({ error: 'unavailable' }, err.status);
    return json({ error: 'unavailable' }, 502);
  }
}

export async function onRequestPost(context) {
  return onRequest(context);
}
