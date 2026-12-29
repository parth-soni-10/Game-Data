// POST /api/account   body: {
//   "key": "<key>" | "keyHash": "<64 lower-case hex>",
//   "action": "get" | "check" | "username" | "leaderboard" | "rotate" |
//             "export" | "delete",
//   "username": "<new username>",
//   "newKeyHash": "<64 lower-case hex>",
//   "leaderboardOptIn": true | false
// }
//
// Reads and edits the account's leaderboard settings. The account is found by
// the SHA-256 hash of the access key (normalised the same way as summary.js).
// The desktop app sends only its key hash; the signed-in dashboard sends the
// key. The raw key is never stored, logged or returned.
//
// get         returns { ok, account: { username, displayName, leaderboardOptIn } }
// check       read-only availability lookup for a username. It excludes the
//             account's own current name, so saving the same name is fine.
// username    validates the name, does the same availability lookup, then
//             saves it. The database unique constraint is the final guard
//             against two accounts taking the same name at the same time.
// leaderboard saves the opt-in flag. Turning it off hides the account from
//             the public leaderboard at once, on every device.
// export      returns the account's own profile, games and sessions as one
//             JSON object for download. The key hash is never included.
// delete      removes the account's play data from the web account: sessions,
//             games, ignored-app rules and device rows. It turns the public
//             profile off and clears the username. The access key and profile
//             row stay so the desktop app keeps working and can upload again.
// rotate      replaces the account's key hash for a new key made on the
//             desktop. Only the old and new hashes are sent. The profile id
//             stays the same, so sessions, games, devices and leaderboard
//             history stay on the account. Repeating the same rotation is
//             safe and returns ok when the new hash already owns the profile.
//
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY. Needs web/supabase/leaderboard.sql.

import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const SCHEMA = 'gamehours';
const accountLimiter = createRateLimiter(60);

export function resetAccountLimits() {
  accountLimiter.reset();
}
const USERNAME_MIN = 3;
const USERNAME_MAX = 20;
const USERNAME_RE = /^[A-Za-z0-9_]+$/;
const USERNAME_LOCK_DAYS = 15;
const USERNAME_LOCK_MS = USERNAME_LOCK_DAYS * 24 * 60 * 60 * 1000;
const RESERVED = new Set([
  'admin', 'administrator', 'moderator', 'mod', 'official', 'support',
  'staff', 'system', 'owner', 'root', 'gamehours', 'null', 'undefined',
  'anonymous',
]);
const KEY_HASH_RE = /^[0-9a-f]{64}$/;
const PROFILE_FIELDS = 'id,name,username,leaderboard_opt_in,username_locked_until';
const UPSTREAM_TIMEOUT_MS = 8000;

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

function normalizeKey(value) {
  return value.normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
}

async function hashKey(key) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key));
  let hex = '';
  for (const byte of new Uint8Array(digest)) hex += byte.toString(16).padStart(2, '0');
  return hex;
}

// The neutral name shown when an account has no username yet. It matches the
// SQL public_leaderboard_players() function exactly.
export function fallbackDisplayName(profileId) {
  const hex = String(profileId || '').replace(/-/g, '').toLowerCase();
  return `Player-${hex.slice(0, 6)}`;
}

export function validateUsername(raw) {
  if (typeof raw !== 'string') return { error: 'invalid_username' };
  const name = raw.trim();
  if (name.length < USERNAME_MIN || name.length > USERNAME_MAX) {
    return { error: 'invalid_username' };
  }
  if (!USERNAME_RE.test(name)) return { error: 'invalid_username' };
  if (RESERVED.has(name.toLowerCase())) return { error: 'reserved_username' };
  return { username: name };
}

function accountFromProfile(profile, nowMs = Date.now()) {
  const username = typeof profile.username === 'string' ? profile.username.trim() : '';
  const rawUntil = profile && profile.username_locked_until;
  const untilMs = typeof rawUntil === 'string' ? Date.parse(rawUntil) : NaN;
  const locked = Boolean(username) && Number.isFinite(untilMs) && untilMs > nowMs;
  return {
    username,
    displayName: username || fallbackDisplayName(profile.id),
    leaderboardOptIn: profile.leaderboard_opt_in === true,
    usernameLocked: locked,
    usernameLockedUntil: locked ? new Date(untilMs).toISOString() : null,
  };
}

async function findProfile(env, keyHash) {
  const res = await rest(
    env,
    `profiles?select=${PROFILE_FIELDS}&key_hash=eq.${encodeURIComponent(keyHash)}&limit=1`,
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  return rows[0] || null;
}

// Read-only availability lookup. The account's own row is excluded, so the
// name the account already has counts as available for that account.
async function usernameTaken(env, profileId, username) {
  const lookup = username.trim().toLowerCase();
  const res = await rest(
    env,
    `profiles?select=id&username_key=eq.${encodeURIComponent(lookup)}&id=neq.${encodeURIComponent(profileId)}&limit=1`,
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  return rows.length > 0;
}

async function checkUsername(env, profile, raw) {
  const checked = validateUsername(raw);
  if (checked.error) {
    return { ok: false, status: 400, body: { error: checked.error } };
  }
  const taken = await usernameTaken(env, String(profile.id), checked.username);
  return { ok: true, status: 200, body: { ok: true, available: !taken, username: checked.username } };
}

async function saveUsername(env, profile, raw, nowMs = Date.now()) {
  const checked = validateUsername(raw);
  if (checked.error) {
    return { ok: false, status: 400, body: { error: checked.error } };
  }
  const name = checked.username;
  const current = typeof profile.username === 'string' ? profile.username.trim() : '';
  const changing = !current || name.toLowerCase() !== current.toLowerCase();
  const existingUntil = typeof profile.username_locked_until === 'string'
    ? Date.parse(profile.username_locked_until)
    : NaN;
  if (changing && Number.isFinite(existingUntil) && existingUntil > nowMs) {
    const unlockAt = new Date(existingUntil).toISOString();
    return {
      ok: false,
      status: 423,
      body: {
        error: 'username_locked',
        message: `Username is locked until ${unlockAt}.`,
        unlockAt,
        account: accountFromProfile(profile, nowMs),
      },
    };
  }
  const taken = await usernameTaken(env, String(profile.id), name);
  if (taken) {
    return {
      ok: false,
      status: 409,
      body: { error: 'username_taken', message: 'That username is already taken.' },
    };
  }
  const lockedUntil = changing ? new Date(nowMs + USERNAME_LOCK_MS).toISOString() : null;
  const patch = lockedUntil ? { username: name, username_locked_until: lockedUntil } : { username: name };
  const pid = encodeURIComponent(String(profile.id));
  const keyHash = encodeURIComponent(String(profile.key_hash));
  // Only change the name while the lock is still the one we read. A second
  // request at the same moment then matches no row instead of changing the
  // name twice or bypassing the 15-day lock.
  const lockGuard = !changing
    ? ''
    : (typeof profile.username_locked_until === 'string' && profile.username_locked_until
      ? `&username_locked_until=eq.${encodeURIComponent(profile.username_locked_until)}`
      : '&username_locked_until=is.null');
  const res = await rest(env, `profiles?id=eq.${pid}&key_hash=eq.${keyHash}${lockGuard}`, {
    method: 'PATCH',
    headers: {
      'content-type': 'application/json',
      prefer: 'return=representation',
    },
    body: JSON.stringify(patch),
  });
  if (res.status === 409) {
    return {
      ok: false,
      status: 409,
      body: { error: 'username_taken', message: 'That username is already taken.' },
    };
  }
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  let rows = [];
  try {
    const parsed = await res.json();
    if (Array.isArray(parsed)) rows = parsed;
  } catch (_) {
    // A no-content reply is fine; read the saved row again below.
  }
  if (rows.length === 0) {
    // Another request changed the account first. Return its state, or the
    // lock it now holds, instead of claiming this change was saved.
    let fresh = null;
    try {
      const freshRes = await rest(env, `profiles?select=${PROFILE_FIELDS}&id=eq.${pid}&limit=1`);
      if (freshRes.ok) {
        const freshRows = await freshRes.json();
        if (Array.isArray(freshRows)) fresh = freshRows[0] || null;
      }
    } catch (_) {
      // Fall through to the conflict answer below.
    }
    if (fresh && typeof fresh.username === 'string' && fresh.username.trim().toLowerCase() === name.toLowerCase()) {
      return { ok: true, status: 200, body: { ok: true, account: accountFromProfile(fresh, nowMs) } };
    }
    const freshUntil = fresh && typeof fresh.username_locked_until === 'string'
      ? Date.parse(fresh.username_locked_until)
      : NaN;
    if (fresh && Number.isFinite(freshUntil) && freshUntil > nowMs) {
      const unlockAt = new Date(freshUntil).toISOString();
      return {
        ok: false,
        status: 423,
        body: {
          error: 'username_locked',
          message: `Username is locked until ${unlockAt}.`,
          unlockAt,
          account: accountFromProfile(fresh, nowMs),
        },
      };
    }
    return {
      ok: false,
      status: 409,
      body: { error: 'username_changed', message: 'Username changed on another request. Try again.' },
    };
  }
  const saved = rows[0] || null;
  const until = saved && saved.username_locked_until !== undefined
    ? saved.username_locked_until
    : (lockedUntil || profile.username_locked_until || null);
  const account = accountFromProfile({
    id: profile.id,
    username: saved ? saved.username : name,
    leaderboard_opt_in: saved ? saved.leaderboard_opt_in : profile.leaderboard_opt_in,
    username_locked_until: until,
  }, nowMs);
  return { ok: true, status: 200, body: { ok: true, account } };
}

async function rotateKey(env, oldHash, newHash) {
  if (oldHash === newHash) {
    return { status: 400, body: { error: 'key_unchanged' } };
  }
  const profile = await findProfile(env, oldHash);
  if (!profile) {
    // A retry after a lost reply finds the new hash already in place.
    const already = await findProfile(env, newHash);
    if (already) return { status: 200, body: { ok: true, rotated: true } };
    return { status: 401, body: { error: 'invalid_key' } };
  }
  const taken = await findProfile(env, newHash);
  if (taken) {
    return {
      status: 409,
      body: { error: 'key_in_use', message: 'That key is already used by another account. Try again.' },
    };
  }
  const pid = encodeURIComponent(String(profile.id));
  const res = await rest(env, `profiles?id=eq.${pid}&key_hash=eq.${encodeURIComponent(oldHash)}`, {
    method: 'PATCH',
    headers: {
      'content-type': 'application/json',
      prefer: 'return=representation',
    },
    body: JSON.stringify({ key_hash: newHash }),
  });
  if (res.status === 409) {
    return {
      status: 409,
      body: { error: 'key_in_use', message: 'That key is already used by another account. Try again.' },
    };
  }
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  let rows = [];
  try {
    const parsed = await res.json();
    if (Array.isArray(parsed)) rows = parsed;
  } catch (_) {
    // A no-content reply is fine; the old hash guard was in the request.
  }
  if (rows.length === 0) {
    // A second request at the same moment can move the hash before this PATCH.
    // If the new hash now owns this same profile, the rotation is complete.
    const already = await findProfile(env, newHash);
    if (already && String(already.id) === String(profile.id)) {
      return { status: 200, body: { ok: true, rotated: true } };
    }
    if (already) {
      return {
        status: 409,
        body: { error: 'key_in_use', message: 'That key is already used by another account. Try again.' },
      };
    }
    return { status: 401, body: { error: 'invalid_key' } };
  }
  return { status: 200, body: { ok: true, rotated: true } };
}

const MAX_EXPORT_ROWS = 100000;

async function fetchRows(env, path) {
  const res = await rest(env, path);
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  return rows.slice(0, MAX_EXPORT_ROWS);
}

async function exportAccount(env, profile) {
  const pid = encodeURIComponent(String(profile.id));
  const [games, sessions] = await Promise.all([
    fetchRows(env, `games?select=*&profile_id=eq.${pid}&order=id.asc`),
    fetchRows(env, `sessions?select=*&profile_id=eq.${pid}&order=id.asc`),
  ]);
  const clean = (row) => {
    const copy = { ...row };
    delete copy.key_hash;
    return copy;
  };
  return {
    ok: true,
    export: {
      exportedAt: new Date().toISOString(),
      account: accountFromProfile(profile),
      games: games.map(clean),
      sessions: sessions.map(clean),
    },
  };
}

async function deleteRows(env, path) {
  const res = await rest(env, path, {
    method: 'DELETE',
    headers: { prefer: 'return=representation' },
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  let rows = [];
  try {
    const parsed = await res.json();
    if (Array.isArray(parsed)) rows = parsed;
  } catch (_) {
    // A no-content reply still means the delete ran.
  }
  return rows.length;
}

async function deleteAccountData(env, profile) {
  const pid = encodeURIComponent(String(profile.id));
  // Sessions first, then the games they point at, then devices and rules.
  const sessions = await deleteRows(env, `sessions?profile_id=eq.${pid}`);
  const games = await deleteRows(env, `games?profile_id=eq.${pid}`);
  let devices = 0;
  try {
    devices = await deleteRows(env, `devices?profile_id=eq.${pid}`);
  } catch (_) {
    // Older databases may not have the devices table.
  }
  let ignoredApps = 0;
  try {
    ignoredApps = await deleteRows(env, `ignored_apps?profile_id=eq.${pid}`);
  } catch (_) {
    // Older databases may not have the ignored_apps table.
  }
  // Friends, requests and live presence belong to the account data too. Keep
  // these best-effort so a database without friends.sql still deletes the
  // play data as before.
  try {
    await deleteRows(env, `presence?profile_id=eq.${pid}`);
  } catch (_) {
    // Older databases may not have the presence table.
  }
  try {
    await deleteRows(env, `friendships?or=(requester_id.eq.${pid},addressee_id.eq.${pid})`);
  } catch (_) {
    // Older databases may not have the friendships table.
  }
  try {
    await deleteRows(env, `shared_reviews?profile_id=eq.${pid}`);
  } catch (_) {
    // Shared reviews are optional (reviews.sql).
  }
  const patch = { username: null, username_locked_until: null, leaderboard_opt_in: false };
  const res = await rest(env, `profiles?id=eq.${pid}&key_hash=eq.${encodeURIComponent(String(profile.key_hash))}`, {
    method: 'PATCH',
    headers: { 'content-type': 'application/json', prefer: 'return=representation' },
    body: JSON.stringify(patch),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  let saved = null;
  try {
    const rows = await res.json();
    if (Array.isArray(rows)) saved = rows[0] || null;
  } catch (_) {
    // A no-content reply is fine; use the requested values below.
  }
  const account = accountFromProfile({
    id: profile.id,
    username: null,
    leaderboard_opt_in: false,
    username_locked_until: null,
    ...(saved || {}),
  });
  return {
    ok: true,
    deleted: { sessions, games, devices, ignoredApps },
    account,
  };
}

async function saveOptIn(env, profile, value) {
  if (typeof value !== 'boolean') {
    return { ok: false, status: 400, body: { error: 'bad_request' } };
  }
  const pid = encodeURIComponent(String(profile.id));
  const keyHash = encodeURIComponent(String(profile.key_hash));
  const res = await rest(env, `profiles?id=eq.${pid}&key_hash=eq.${keyHash}`, {
    method: 'PATCH',
    headers: {
      'content-type': 'application/json',
      prefer: 'return=representation',
    },
    body: JSON.stringify({ leaderboard_opt_in: value }),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  let rows = [];
  try {
    const parsed = await res.json();
    if (Array.isArray(parsed)) rows = parsed;
  } catch (_) {
    // A no-content reply is fine; use the requested value below.
  }
  // Turning the public profile off also ends live presence at once.
  if (value === false) {
    try {
      await rest(env, `presence?profile_id=eq.${pid}`, { method: 'DELETE' });
    } catch (_) {
      // Older databases may not have the presence table.
    }
  }
  const saved = rows[0] || null;
  const account = accountFromProfile({
    id: profile.id,
    username: saved ? saved.username : profile.username,
    leaderboard_opt_in: saved ? saved.leaderboard_opt_in === true : value,
    username_locked_until: saved && saved.username_locked_until !== undefined
      ? saved.username_locked_until
      : profile.username_locked_until,
  });
  return { ok: true, status: 200, body: { ok: true, account } };
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'POST') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'POST' });
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }
  const limit = accountLimiter.take(clientAddress(request));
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
  if (!body || typeof body !== 'object' || Array.isArray(body)) {
    return json({ error: 'bad_request' }, 400);
  }

  let keyHash = '';
  if (typeof body.key === 'string' && body.key.trim()) {
    const key = normalizeKey(body.key);
    if (!key || key.length > 200) return json({ error: 'invalid_key' }, 401);
    keyHash = await hashKey(key);
  } else if (typeof body.keyHash === 'string') {
    keyHash = body.keyHash.trim().toLowerCase();
  }
  if (!KEY_HASH_RE.test(keyHash)) return json({ error: 'invalid_key' }, 401);

  const action = typeof body.action === 'string' ? body.action.trim().toLowerCase() : 'get';
  if (!['get', 'check', 'username', 'leaderboard', 'rotate', 'export', 'delete'].includes(action)) {
    return json({ error: 'bad_request' }, 400);
  }

  try {
    if (action === 'rotate') {
      const nextHash = typeof body.newKeyHash === 'string' ? body.newKeyHash.trim().toLowerCase() : '';
      if (!KEY_HASH_RE.test(nextHash)) return json({ error: 'invalid_new_key' }, 400);
      const result = await rotateKey(env, keyHash, nextHash);
      return json(result.body, result.status);
    }
    const profile = await findProfile(env, keyHash);
    if (!profile) return json({ error: 'invalid_key' }, 401);
    profile.key_hash = keyHash;

    if (action === 'get') {
      return json({ ok: true, account: accountFromProfile(profile) });
    }
    if (action === 'check') {
      const result = await checkUsername(env, profile, body.username);
      return json(result.body, result.status);
    }
    if (action === 'username') {
      const result = await saveUsername(env, profile, body.username);
      return json(result.body, result.status);
    }
    if (action === 'export') {
      return json(await exportAccount(env, profile));
    }
    if (action === 'delete') {
      return json(await deleteAccountData(env, profile));
    }
    const value = body.leaderboardOptIn !== undefined ? body.leaderboardOptIn : body.optIn;
    const result = await saveOptIn(env, profile, value);
    return json(result.body, result.status);
  } catch {
    return json({ error: 'unavailable' }, 502);
  }
}

export async function onRequestPost(context) {
  return onRequest(context);
}
