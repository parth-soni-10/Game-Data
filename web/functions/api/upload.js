// POST /api/upload   body: {
//   "keyHash": "<64 lower-case hex>",
//   "device": { "id": "<uuid>", "name": "<computer name>" },
//   "games": [{ "name": "...", "source": "...",
//               "posterUrl": "https://images.igdb.com/...", "artworkUrl": "...", "igdbId": 123 }],
//   "sessions": [{ "id": "<local id>", "game": "...", "source": "...",
//                 "startedAt": "<ISO time>", "endedAt": "<ISO time>", "seconds": 3600,
//                 "rating": 4, "moods": ["cozy"], "finished": true }],
//   "deletedSessions": ["<local id>"]
// }
//
// Poster fields and the rating, moods and finished entry are optional. Games
// without them keep the metadata already stored.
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
// The downloads counter is not touched here. It counts button clicks only.
//
// Uses the same two Cloudflare Pages environment variables as the other
// Functions: SUPABASE_URL and SUPABASE_SERVICE_KEY.

const SCHEMA = 'gamehours';
const PAGE_SIZE = 1000;
const MAX_GAMES = 2000;
const MAX_SESSIONS = 20000;
const MAX_DELETES = 5000;
const PROFILE_NAME = 'Player';
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/;
const MOODS = ['funny', 'scary', 'cozy', 'tense', 'emotional'];
const MAX_POSTER_URL = 2000000;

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

function cleanMoods(value) {
  if (!Array.isArray(value)) return [];
  const out = [];
  for (const item of value) {
    const mood = cleanText(item, 20).toLowerCase();
    if (MOODS.includes(mood) && !out.includes(mood)) out.push(mood);
  }
  return out;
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
  if (has('igdbId') || has('igdb_id')) {
    const n = Number(item.igdbId ?? item.igdb_id);
    fields.igdb_id = Number.isFinite(n) && n > 0 ? Math.round(n) : null;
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

async function findProfile(env, keyHash) {
  const res = await rest(
    env,
    `profiles?select=id,name&key_hash=eq.${encodeURIComponent(keyHash)}&limit=1`,
  );
  if (!res.ok) throw new HttpError(502);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new HttpError(502);
  return rows[0] || null;
}

async function ensureProfile(env, keyHash) {
  const found = await findProfile(env, keyHash);
  if (found) return found;

  const created = await rest(env, 'profiles?on_conflict=key_hash&select=id,name', {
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
    // 409 means that id is already used by another profile. Fall through and
    // let the database give this profile a fresh device row.
    if (insert.status !== 409) throw new HttpError(502);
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
    const fields = posterFields(game);
    wanted.set(name, fields);
  }
  for (let index = 0; index < games.length; index += 500) {
    const chunk = games.slice(index, index + 500).map((game) => {
      const fields = posterFields(game);
      return {
        profile_id: profileId,
        name: cleanText(game.name, 200),
        source: cleanText(game.source, 40) || null,
        ...fields,
      };
    });
    const res = await rest(env, 'games?on_conflict=profile_id,name', {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        prefer: 'resolution=ignore-duplicates,return=minimal',
      },
      body: JSON.stringify(chunk),
    });
    if (!res.ok) throw new HttpError(502);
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
    const res = await rest(
      env,
      `games?id=eq.${encodeURIComponent(String(row.id))}&profile_id=eq.${encodeURIComponent(profileId)}`,
      {
        method: 'PATCH',
        headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
        body: JSON.stringify(patch),
      },
    );
    if (!res.ok) throw new HttpError(502);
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
      `sessions?select=id,rating,moods,finished&profile_id=eq.${encodeURIComponent(profileId)}&id=in.(${chunk.map(encodeURIComponent).join(',')})`,
    );
    if (!res.ok) throw new HttpError(502);
    const batch = await res.json();
    if (!Array.isArray(batch)) throw new HttpError(502);
    for (const row of batch) found.set(String(row.id), row);
  }
  return found;
}

async function pushSessions(env, profileId, deviceId, sessions, gamesByName) {
  const byId = new Map();
  const reviewKeys = new Map();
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
    // A payload key that is present replaces the entry (null, [] and false
    // clear it). A key that is missing keeps what the database already has,
    // so an older app version cannot wipe a review added on a newer one.
    const has = (key) => Object.prototype.hasOwnProperty.call(item, key);
    reviewKeys.set(id, {
      rating: has('rating'),
      moods: has('moods'),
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
      moods: cleanMoods(item.moods),
      finished: item.finished === true,
    });
  }

  const rows = [...byId.values()];
  const partial = rows.filter((row) => {
    const keys = reviewKeys.get(row.id);
    return keys && (!keys.rating || !keys.moods || !keys.finished);
  });
  if (partial.length > 0) {
    const previous = await existingReviews(
      env,
      profileId,
      partial.map((row) => row.id),
    );
    for (const row of partial) {
      const keys = reviewKeys.get(row.id);
      const old = previous.get(row.id);
      if (!old) continue;
      if (!keys.rating) row.rating = old.rating ?? null;
      if (!keys.moods) row.moods = Array.isArray(old.moods) ? old.moods : [];
      if (!keys.finished) row.finished = old.finished === true;
    }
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
  return rows.length;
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

  let body;
  try {
    body = await request.json();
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

  const rawDevice = body.device && typeof body.device === 'object' ? body.device : {};
  const rawSessions = Array.isArray(body.sessions) ? body.sessions.slice(0, MAX_SESSIONS) : [];
  const rawDeleted = Array.isArray(body.deletedSessions) ? body.deletedSessions : [];
  const rawGames = Array.isArray(body.games) ? body.games : [];

  // One row per game name. Games named only by a session are still added.
  // A poster sent with a game is kept with that game.
  const gameMap = new Map();
  for (const item of [...rawGames, ...rawSessions]) {
    if (!item || typeof item !== 'object') continue;
    const name = cleanText(item.name !== undefined ? item.name : item.game, 200);
    if (!name) continue;
    if (gameMap.has(name)) {
      const existing = gameMap.get(name);
      const fields = posterFields(item);
      for (const [key, value] of Object.entries(fields)) {
        if (!(key in existing) || existing[key] === null) existing[key] = value;
      }
      continue;
    }
    gameMap.set(name, {
      name,
      source: cleanText(item.source, 40),
      ...posterFields(item),
    });
  }
  const games = [...gameMap.values()].slice(0, MAX_GAMES);

  try {
    const profile = await ensureProfile(env, keyHash);
    const profileId = String(profile.id);
    const deviceId = await ensureDevice(env, profileId, rawDevice);
    const gamesByName = await ensureGames(env, profileId, games);
    const saved = await pushSessions(env, profileId, deviceId, rawSessions, gamesByName);
    const removed = await removeSessions(env, profileId, rawDeleted);
    return json({
      ok: true,
      deviceId,
      games: games.length,
      sessions: saved,
      deleted: removed,
    });
  } catch (err) {
    if (err instanceof HttpError) return json({ error: 'unavailable' }, err.status);
    return json({ error: 'unavailable' }, 502);
  }
}

export async function onRequestPost(context) {
  return onRequest(context);
}
