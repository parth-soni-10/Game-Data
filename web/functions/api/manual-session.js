// POST /api/manual-session
// body: { "key": "<key>" | "keyHash": "<64 hex>", "action": "get" | "set_enabled" |
//         "add" | "update" | "delete" | "list",
//         "enabled": true|false, "session": { "game", "startedAt", "endedAt", "note"? },
//         "id": "<local id>", "expectedRevision": 2 }
//
// Manual session logging from the website and phone. The account must opt in
// first (manual_logging.enabled = false by default); every write is refused
// with 403 not_opted_in until then. Updates and deletes require the current
// revision and return 409 conflict with the current row when another device
// changed it first. Rows are scoped to the profile found by the key hash, and
// only the local id, times, game and revision are returned. The raw key is
// never stored, logged or returned.
//
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY. Needs manual-sessions.sql.

import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const SCHEMA = 'gamehours';
const MAX_GAME = 200;
const MAX_DAY_SECONDS = 24 * 60 * 60;
const MAX_FUTURE_MS = 5 * 60 * 1000;
const manualLimiter = createRateLimiter(90);

export function resetManualLimits() {
  manualLimiter.reset();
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
    signal: init.signal || AbortSignal.timeout(8000),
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

function normalizeKey(value) {
  return String(value || '').normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
}

export async function hashKey(key) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key));
  let hex = '';
  for (const byte of new Uint8Array(digest)) hex += byte.toString(16).padStart(2, '0');
  return hex;
}

async function uuidFrom(text) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(text));
  const bytes = new Uint8Array(digest).slice(0, 16);
  bytes[6] = (bytes[6] & 0x0f) | 0x40;
  bytes[8] = (bytes[8] & 0x3f) | 0x80;
  const hex = Array.from(bytes, (byte) => byte.toString(16).padStart(2, '0')).join('');
  return `${hex.slice(0, 8)}-${hex.slice(8, 12)}-${hex.slice(12, 16)}-${hex.slice(16, 20)}-${hex.slice(20)}`;
}

function cleanText(value, max) {
  if (typeof value !== 'string') return '';
  let out = '';
  for (const ch of value) {
    const code = ch.codePointAt(0);
    if (code < 32 || code === 127) continue;
    out += ch;
  }
  return out.trim().slice(0, max);
}

// Validate and normalize one manual session entry. The duration comes from
// the real start and end times; seconds supplied by the client are ignored.
export function validateSessionInput(input, nowMs = Date.now()) {
  if (!input || typeof input !== 'object' || Array.isArray(input)) {
    return { error: 'bad_session' };
  }
  const game = cleanText(input.game, MAX_GAME);
  if (!game) return { error: 'game_required' };
  if (typeof input.startedAt !== 'string' || typeof input.endedAt !== 'string') {
    return { error: 'time_required' };
  }
  const startMs = Date.parse(input.startedAt);
  const endMs = Date.parse(input.endedAt);
  if (!Number.isFinite(startMs) || !Number.isFinite(endMs)) return { error: 'invalid_time' };
  if (endMs <= startMs) return { error: 'end_before_start' };
  if (startMs > nowMs + MAX_FUTURE_MS || endMs > nowMs + MAX_FUTURE_MS) {
    return { error: 'future_time' };
  }
  const seconds = Math.round((endMs - startMs) / 1000);
  if (seconds <= 0 || seconds > MAX_DAY_SECONDS) return { error: 'too_long' };
  return {
    session: {
      game,
      startedAt: new Date(startMs).toISOString(),
      endedAt: new Date(endMs).toISOString(),
      seconds,
    },
  };
}

async function findProfile(env, keyHash) {
  const res = await rest(env, `profiles?select=id&key_hash=eq.${encodeURIComponent(keyHash)}&limit=1`);
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  return rows[0] || null;
}

async function readEnabled(env, profileId) {
  try {
    const res = await rest(env, `manual_logging?select=enabled&profile_id=eq.${encodeURIComponent(profileId)}&limit=1`);
    if (!res.ok) return false;
    const rows = await res.json();
    return Boolean(Array.isArray(rows) && rows[0] && rows[0].enabled === true);
  } catch (_) {
    return false;
  }
}

async function writeEnabled(env, profileId, enabled) {
  const res = await rest(env, 'manual_logging?on_conflict=profile_id', {
    method: 'POST',
    headers: { 'content-type': 'application/json', prefer: 'resolution=merge-duplicates,return=minimal' },
    body: JSON.stringify({ profile_id: profileId, enabled, updated_at: new Date().toISOString() }),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
}

async function ensureGame(env, profileId, name) {
  const pid = encodeURIComponent(profileId);
  const found = await rest(env, `games?select=id,name&profile_id=eq.${pid}&name=eq.${encodeURIComponent(name)}&limit=1`);
  if (!found.ok) throw new Error(`supabase ${found.status}`);
  const rows = await found.json();
  if (Array.isArray(rows) && rows[0] && rows[0].id) return String(rows[0].id);
  const created = await rest(env, 'games?select=id&on_conflict=profile_id,name', {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      prefer: 'resolution=ignore-duplicates,return=representation',
    },
    body: JSON.stringify([{ profile_id: profileId, name, source: 'Manual' }]),
  });
  if (!created.ok) throw new Error(`supabase ${created.status}`);
  const made = await created.json();
  if (Array.isArray(made) && made[0] && made[0].id) return String(made[0].id);
  const again = await rest(env, `games?select=id&profile_id=eq.${pid}&name=eq.${encodeURIComponent(name)}&limit=1`);
  if (!again.ok) throw new Error(`supabase ${again.status}`);
  const againRows = await again.json();
  if (Array.isArray(againRows) && againRows[0] && againRows[0].id) return String(againRows[0].id);
  throw new Error('game not saved');
}

async function ensureWebDevice(env, profileId) {
  const id = await uuidFrom(`gamehours-web-device:${profileId}`);
  const now = new Date().toISOString();
  const found = await rest(env, `devices?select=id&id=eq.${id}&profile_id=eq.${encodeURIComponent(profileId)}&limit=1`);
  if (found.ok) {
    const rows = await found.json();
    if (Array.isArray(rows) && rows.length > 0) {
      try {
        await rest(env, `devices?id=eq.${id}&profile_id=eq.${encodeURIComponent(profileId)}`, {
          method: 'PATCH',
          headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
          body: JSON.stringify({ name: 'Game Hours Web', last_seen: now }),
        });
      } catch (_) {
        // The session write can still go ahead if refreshing last_seen fails.
      }
      return id;
    }
  }
  const created = await rest(env, 'devices?select=id&on_conflict=id', {
    method: 'POST',
    headers: { 'content-type': 'application/json', prefer: 'resolution=ignore-duplicates,return=representation' },
    body: JSON.stringify([{ id, profile_id: profileId, name: 'Game Hours Web', last_seen: now }]),
  });
  if (!created.ok) throw new Error(`supabase ${created.status}`);
  return id;
}

async function readMeta(env, profileId, localId) {
  const res = await rest(
    env,
    `manual_session_meta?select=session_id,local_id,revision&profile_id=eq.${encodeURIComponent(profileId)}&local_id=eq.${encodeURIComponent(localId)}&limit=1`,
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  return Array.isArray(rows) ? rows[0] || null : null;
}

async function currentRow(env, profileId, localId, meta = null) {
  const info = meta || await readMeta(env, profileId, localId);
  if (!info) return null;
  const sid = encodeURIComponent(String(info.session_id));
  const pid = encodeURIComponent(profileId);
  const [sessionRes, gameRes] = await Promise.all([
    rest(env, `sessions?select=id,game_id,started_at,ended_at,seconds,rating,finished&id=eq.${sid}&profile_id=eq.${pid}&limit=1`),
    rest(env, `games?select=id,name&profile_id=eq.${pid}`),
  ]);
  if (!sessionRes.ok || !gameRes.ok) throw new Error('lookup failed');
  const sessions = await sessionRes.json();
  const games = await gameRes.json();
  const row = Array.isArray(sessions) ? sessions[0] : null;
  if (!row) return null;
  const game = (Array.isArray(games) ? games : []).find((item) => String(item.id) === String(row.game_id));
  return {
    id: String(info.local_id),
    revision: Number(info.revision) || 1,
    game: game ? String(game.name) : '',
    startedAt: new Date(row.started_at).toISOString(),
    endedAt: new Date(row.ended_at).toISOString(),
    seconds: Number(row.seconds) || 0,
  };
}

export async function listManualSessions(env, profileId) {
  const res = await rest(
    env,
    `manual_session_meta?select=session_id,local_id,revision&profile_id=eq.${encodeURIComponent(profileId)}&order=updated_at.desc`,
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const metas = await res.json();
  if (!Array.isArray(metas) || metas.length === 0) return [];
  const pid = encodeURIComponent(profileId);
  const gamesRes = await rest(env, `games?select=id,name&profile_id=eq.${pid}`);
  const games = gamesRes.ok ? await gamesRes.json() : [];
  const gameMap = new Map((Array.isArray(games) ? games : []).map((g) => [String(g.id), String(g.name || '')]));
  const ids = metas.map((m) => encodeURIComponent(String(m.session_id)));
  const sessionsRes = await rest(
    env,
    `sessions?select=id,game_id,started_at,ended_at,seconds&id=in.(${ids.join(',')})&profile_id=eq.${pid}`,
  );
  if (!sessionsRes.ok) throw new Error(`supabase ${sessionsRes.status}`);
  const sessions = await sessionsRes.json();
  const bySession = new Map((Array.isArray(sessions) ? sessions : []).map((row) => [String(row.id), row]));
  const out = [];
  for (const meta of metas) {
    const row = bySession.get(String(meta.session_id));
    if (!row) continue;
    out.push({
      id: String(meta.local_id),
      revision: Number(meta.revision) || 1,
      game: gameMap.get(String(row.game_id)) || '',
      startedAt: new Date(row.started_at).toISOString(),
      endedAt: new Date(row.ended_at).toISOString(),
      seconds: Number(row.seconds) || 0,
    });
  }
  out.sort((a, b) => b.startedAt.localeCompare(a.startedAt));
  return out;
}

async function saveSessionRow(env, profileId, sessionId, deviceId, gameId, session) {
  const res = await rest(env, 'sessions?on_conflict=id', {
    method: 'POST',
    headers: { 'content-type': 'application/json', prefer: 'resolution=merge-duplicates,return=minimal' },
    body: JSON.stringify([{
      id: sessionId,
      profile_id: profileId,
      device_id: deviceId,
      game_id: gameId,
      started_at: session.startedAt,
      ended_at: session.endedAt,
      seconds: session.seconds,
      rating: null,
      finished: false,
    }]),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
}

async function addManual(env, profileId, raw, nowMs) {
  const checked = validateSessionInput(raw, nowMs);
  if (checked.error) return { status: 400, body: { error: checked.error } };
  const session = checked.session;
  // The same form content maps to the same local id, so a double click or a
  // retry lands on one session and one meta row. A different time or game
  // still makes a new session.
  const localId = await uuidFrom(
    `manual:${profileId}\u001f${session.game}\u001f${session.startedAt}\u001f${session.endedAt}\u001f${session.seconds}`,
  );
  const sessionId = await uuidFrom(`${profileId}:${localId}`);
  const existingMeta = await readMeta(env, profileId, localId);
  if (existingMeta) {
    const current = await currentRow(env, profileId, localId, existingMeta).catch(() => null);
    return {
      status: 200,
      body: {
        ok: true,
        session: current || { id: localId, revision: Number(existingMeta.revision) || 1, ...session },
      },
    };
  }
  const gameId = await ensureGame(env, profileId, session.game);
  const deviceId = await ensureWebDevice(env, profileId);
  await saveSessionRow(env, profileId, sessionId, deviceId, gameId, session);
  const metaRes = await rest(env, 'manual_session_meta', {
    method: 'POST',
    headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
    body: JSON.stringify({ session_id: sessionId, profile_id: profileId, local_id: localId, revision: 1, updated_at: new Date().toISOString() }),
  });
  if (metaRes.status === 409) {
    // A concurrent add of the same session won the meta insert. Keep its row.
    const meta = await readMeta(env, profileId, localId);
    const current = meta ? await currentRow(env, profileId, localId, meta).catch(() => null) : null;
    return {
      status: 200,
      body: {
        ok: true,
        session: current || { id: localId, revision: Number(meta && meta.revision) || 1, ...session },
      },
    };
  }
  if (!metaRes.ok) {
    await rest(env, `sessions?id=eq.${sessionId}&profile_id=eq.${encodeURIComponent(profileId)}`, { method: 'DELETE', headers: { prefer: 'return=minimal' } }).catch(() => null);
    throw new Error(`supabase ${metaRes.status}`);
  }
  return {
    status: 200,
    body: { ok: true, session: { id: localId, revision: 1, ...session } },
  };
}

async function updateManual(env, profileId, localId, raw, expectedRevision, nowMs) {
  const id = cleanText(localId, 80);
  if (!id) return { status: 400, body: { error: 'session_required' } };
  const expected = Number(expectedRevision);
  if (!Number.isSafeInteger(expected) || expected < 1) {
    return { status: 400, body: { error: 'revision_required' } };
  }
  const meta = await readMeta(env, profileId, id);
  if (!meta) return { status: 404, body: { error: 'not_found' } };
  const current = await currentRow(env, profileId, id, meta);
  if (!current) return { status: 404, body: { error: 'not_found' } };
  if (Number(meta.revision) !== expected) {
    return { status: 409, body: { error: 'conflict', current } };
  }
  const checked = validateSessionInput(raw, nowMs);
  if (checked.error) return { status: 400, body: { error: checked.error } };
  const session = checked.session;
  const sessionId = String(meta.session_id);
  const nextRevision = expected + 1;
  // Claim the revision first. A concurrent update that loses the revision
  // must not overwrite the session row or add a game before it learns it lost.
  const metaRes = await rest(
    env,
    `manual_session_meta?session_id=eq.${encodeURIComponent(sessionId)}&profile_id=eq.${encodeURIComponent(profileId)}&revision=eq.${expected}`,
    {
      method: 'PATCH',
      headers: { 'content-type': 'application/json', prefer: 'return=representation' },
      body: JSON.stringify({ revision: nextRevision, updated_at: new Date().toISOString() }),
    },
  );
  if (!metaRes.ok) throw new Error(`supabase ${metaRes.status}`);
  let rows = [];
  try { rows = await metaRes.json(); } catch (_) { rows = []; }
  if (Array.isArray(rows) && rows.length === 0) {
    const latest = await currentRow(env, profileId, id);
    return { status: 409, body: { error: 'conflict', current: latest || current } };
  }
  const gameId = await ensureGame(env, profileId, session.game);
  const res = await rest(env, `sessions?id=eq.${encodeURIComponent(sessionId)}&profile_id=eq.${encodeURIComponent(profileId)}`, {
    method: 'PATCH',
    headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
    body: JSON.stringify({
      game_id: gameId,
      started_at: session.startedAt,
      ended_at: session.endedAt,
      seconds: session.seconds,
    }),
  });
  if (!res.ok) {
    await rest(
      env,
      `manual_session_meta?session_id=eq.${encodeURIComponent(sessionId)}&profile_id=eq.${encodeURIComponent(profileId)}&revision=eq.${nextRevision}`,
      {
        method: 'PATCH',
        headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
        body: JSON.stringify({ revision: expected, updated_at: new Date().toISOString() }),
      },
    ).catch(() => null);
    throw new Error(`supabase ${res.status}`);
  }
  return {
    status: 200,
    body: { ok: true, session: { id, revision: nextRevision, ...session } },
  };
}

async function deleteManual(env, profileId, localId, expectedRevision) {
  const id = cleanText(localId, 80);
  if (!id) return { status: 400, body: { error: 'session_required' } };
  const expected = Number(expectedRevision);
  if (!Number.isSafeInteger(expected) || expected < 1) {
    return { status: 400, body: { error: 'revision_required' } };
  }
  const meta = await readMeta(env, profileId, id);
  if (!meta) return { status: 404, body: { error: 'not_found' } };
  if (Number(meta.revision) !== expected) {
    const current = await currentRow(env, profileId, id, meta);
    return { status: 409, body: { error: 'conflict', current } };
  }
  const sessionId = String(meta.session_id);
  const delMeta = await rest(
    env,
    `manual_session_meta?session_id=eq.${encodeURIComponent(sessionId)}&profile_id=eq.${encodeURIComponent(profileId)}&revision=eq.${expected}`,
    { method: 'DELETE', headers: { prefer: 'return=minimal' } },
  );
  if (!delMeta.ok) throw new Error(`supabase ${delMeta.status}`);
  await rest(env, `sessions?id=eq.${encodeURIComponent(sessionId)}&profile_id=eq.${encodeURIComponent(profileId)}`, {
    method: 'DELETE',
    headers: { prefer: 'return=minimal' },
  });
  return { status: 200, body: { ok: true, deleted: id } };
}

export async function handleManualRequest(request, env) {
  if (request.method !== 'POST') return json({ error: 'method_not_allowed' }, 405, { allow: 'POST' });
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) return json({ error: 'unavailable' }, 503);
  const limit = manualLimiter.take(clientAddress(request));
  if (!limit.allowed) return json({ error: 'rate_limited' }, 429, { 'retry-after': String(limit.retryAfter) });
  let body;
  try { body = await request.json(); } catch (_) { return json({ error: 'bad_request' }, 400); }
  if (!body || typeof body !== 'object' || Array.isArray(body)) return json({ error: 'bad_request' }, 400);

  let keyHash = '';
  if (typeof body.keyHash === 'string' && /^[0-9a-f]{64}$/.test(body.keyHash.trim().toLowerCase())) {
    keyHash = body.keyHash.trim().toLowerCase();
  } else if (typeof body.key === 'string' && normalizeKey(body.key)) {
    const key = normalizeKey(body.key);
    if (key.length > 200) return json({ error: 'invalid_key' }, 401);
    keyHash = await hashKey(key);
  } else {
    return json({ error: 'invalid_key' }, 401);
  }
  const action = typeof body.action === 'string' ? body.action.trim().toLowerCase() : 'get';
  if (!['get', 'list', 'set_enabled', 'add', 'update', 'delete'].includes(action)) {
    return json({ error: 'bad_action' }, 400);
  }
  try {
    const profile = await findProfile(env, keyHash);
    if (!profile) return json({ error: 'invalid_key' }, 401);
    const profileId = String(profile.id);
    if (action === 'get' || action === 'set_enabled') {
      let enabled = await readEnabled(env, profileId);
      if (action === 'set_enabled') {
        if (typeof body.enabled !== 'boolean') return json({ error: 'enabled_required' }, 400);
        await writeEnabled(env, profileId, body.enabled);
        enabled = body.enabled;
      }
      let sessions = [];
      if (enabled) {
        try { sessions = await listManualSessions(env, profileId); } catch (_) { sessions = []; }
      }
      return json({ ok: true, enabled, sessions });
    }
    const enabled = await readEnabled(env, profileId);
    if (action === 'list') {
      if (!enabled) return json({ ok: true, enabled: false, sessions: [] });
      let sessions = [];
      try { sessions = await listManualSessions(env, profileId); } catch (_) { sessions = []; }
      return json({ ok: true, enabled: true, sessions });
    }
    if (!enabled) {
      return json({
        error: 'not_opted_in',
        message: 'Turn on manual session logging first. Nothing is written until you opt in.',
      }, 403);
    }
    if (action === 'add') {
      const result = await addManual(env, profileId, body.session, Date.now());
      return json(result.body, result.status);
    }
    if (action === 'update') {
      const result = await updateManual(env, profileId, body.id, body.session, body.expectedRevision, Date.now());
      return json(result.body, result.status);
    }
    const result = await deleteManual(env, profileId, body.id, body.expectedRevision);
    return json(result.body, result.status);
  } catch (_) {
    return json({ error: 'unavailable' }, 502);
  }
}

export async function onRequest(context) {
  return handleManualRequest(context.request, context.env);
}

export async function onRequestPost(context) {
  return handleManualRequest(context.request, context.env);
}
