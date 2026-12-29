// POST /api/friends
//   body: {
//     "key": "<access key>" | "keyHash": "<64 lower-case hex>",
//     "action": "list" | "add" | "accept" | "remove" | "presence",
//     "username": "<username to add>",
//     "id": "<other profile id>",
//     "game": "<tracked game>" | null
//   }
//
// Friends, requests and live presence for the signed-in account. The raw key
// is never stored, logged or returned; list actions use the raw key from the
// dashboard and the desktop app sends only its key hash for presence.
//
// Privacy follows the public profile rule used everywhere else:
// - Only accounts with leaderboard_opt_in = true can add friends, be found by
//   username, or show a live game.
// - A friend who turns their profile private disappears from every list and
//   their presence is hidden at once.
// - A private account gets an empty friends page and cannot send requests.
// - Presence expires on its own after a short heartbeat window.
//
// Tables: web/supabase/friends.sql (gamehours.friendships and
// gamehours.presence). Realtime: a public broadcast channel named
// "gamehours:friends" carries only a data-free "changed" event so open pages
// refresh through this authenticated endpoint. No private data is broadcast.
//
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY. The publishable key is only used
// for the data-free Realtime broadcast and is safe in the browser.

import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const SCHEMA = 'gamehours';
const friendsLimiter = createRateLimiter(120);
const CHANNEL = 'gamehours:friends';
const PUBLISHABLE_KEY = 'sb_publishable_HGp8HslkifmvqF7r7wxgqw_XJ9GkqRA';
const KEY_HASH_RE = /^[0-9a-f]{64}$/;
const UUID_RE = /^[0-9a-f]{8}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{4}-[0-9a-f]{12}$/i;
const USERNAME_RE = /^[A-Za-z0-9_]{3,20}$/;
const ONLINE_WINDOW_MS = 50 * 1000;
const MAX_FRIENDS = 500;
const PROFILE_FIELDS = 'id,name,username,leaderboard_opt_in';
const UPSTREAM_TIMEOUT_MS = 8000;

export function resetFriendsLimits() {
  friendsLimiter.reset();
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

function normalizeKey(value) {
  return value.normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
}

export async function hashKey(key) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key));
  let hex = '';
  for (const byte of new Uint8Array(digest)) hex += byte.toString(16).padStart(2, '0');
  return hex;
}

function cleanUsername(value) {
  if (typeof value !== 'string') return '';
  const name = value.trim();
  return USERNAME_RE.test(name) ? name : '';
}

// Remove control characters and keep the game name within the column limit.
export function cleanGame(value) {
  if (typeof value !== 'string') return '';
  let out = '';
  for (const ch of value) {
    const code = ch.codePointAt(0);
    if (code < 32 || code === 127) continue;
    out += ch;
  }
  return out.trim().slice(0, 120).trim();
}

export function displayName(profile) {
  const username = profile && typeof profile.username === 'string' ? profile.username.trim() : '';
  if (username) return username;
  const hex = String((profile && profile.id) || '').replace(/-/g, '').toLowerCase();
  return `Player-${hex.slice(0, 6)}`;
}

function publicAccount(profile) {
  return {
    username: typeof profile.username === 'string' ? profile.username.trim() : '',
    displayName: displayName(profile),
    public: profile.leaderboard_opt_in === true,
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

async function findProfileById(env, id) {
  if (!UUID_RE.test(String(id || ''))) return null;
  const res = await rest(
    env,
    `profiles?select=${PROFILE_FIELDS}&id=eq.${encodeURIComponent(id)}&limit=1`,
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  return rows[0] || null;
}

async function pairRow(env, a, b) {
  const res = await rest(
    env,
    `friendships?select=id,requester_id,addressee_id,status&or=(and(requester_id.eq.${encodeURIComponent(a)},addressee_id.eq.${encodeURIComponent(b)}),and(requester_id.eq.${encodeURIComponent(b)},addressee_id.eq.${encodeURIComponent(a)}))&limit=1`,
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  return rows[0] || null;
}

async function broadcast(env) {
  const base = String(env.SUPABASE_URL || '').replace(/\/+$/, '');
  const key = String(env.SUPABASE_ANON_KEY || PUBLISHABLE_KEY).trim();
  if (!base) return;
  try {
    await fetch(`${base}/realtime/v1/api/broadcast`, {
      method: 'POST',
      headers: {
        apikey: key,
        authorization: `Bearer ${key}`,
        'content-type': 'application/json',
      },
      body: JSON.stringify({
        messages: [{ topic: CHANNEL, event: 'changed', payload: { at: Date.now() } }],
      }),
      signal: AbortSignal.timeout(3000),
    });
  } catch (_) {
    // Presence/list polling is the fallback when the broadcast is unavailable.
  }
}

async function listFriends(env, profile, nowMs = Date.now()) {
  const pid = encodeURIComponent(String(profile.id));
  const res = await rest(
    env,
    `friendships?select=id,requester_id,addressee_id,status,created_at&or=(requester_id.eq.${pid},addressee_id.eq.${pid})&order=created_at.asc&limit=${MAX_FRIENDS}`,
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');

  const account = publicAccount(profile);
  const empty = { ok: true, account, friends: [], incoming: [], outgoing: [], you: { online: false, game: '', since: null } };
  if (!account.public) return empty;

  const otherIds = [];
  for (const row of rows) {
    const other = String(row.requester_id) === String(profile.id) ? row.addressee_id : row.requester_id;
    if (UUID_RE.test(String(other)) && !otherIds.includes(String(other))) otherIds.push(String(other));
  }
  const people = new Map();
  if (otherIds.length > 0) {
    const profilesRes = await rest(
      env,
      `profiles?select=${PROFILE_FIELDS}&id=in.(${otherIds.map(encodeURIComponent).join(',')})&leaderboard_opt_in=eq.true&limit=${MAX_FRIENDS}`,
    );
    if (!profilesRes.ok) throw new Error(`supabase ${profilesRes.status}`);
    const profiles = await profilesRes.json();
    if (!Array.isArray(profiles)) throw new Error('supabase shape');
    for (const person of profiles) people.set(String(person.id), person);
  }

  const publicFriendIds = [];
  for (const row of rows) {
    if (row.status !== 'accepted') continue;
    const other = String(row.requester_id) === String(profile.id) ? row.addressee_id : row.requester_id;
    if (people.has(String(other))) publicFriendIds.push(String(other));
  }
  const presence = new Map();
  if (publicFriendIds.length > 0) {
    const presenceRes = await rest(
      env,
      `presence?select=profile_id,game,started_at,updated_at&profile_id=in.(${publicFriendIds.map(encodeURIComponent).join(',')})&limit=${MAX_FRIENDS}`,
    );
    if (!presenceRes.ok) throw new Error(`supabase ${presenceRes.status}`);
    const presenceRows = await presenceRes.json();
    if (!Array.isArray(presenceRows)) throw new Error('supabase shape');
    const cutoff = nowMs - ONLINE_WINDOW_MS;
    for (const row of presenceRows) {
      const updated = Date.parse(row && row.updated_at);
      if (!Number.isFinite(updated) || updated < cutoff) continue;
      const game = cleanGame(row && row.game);
      if (!game) continue;
      presence.set(String(row.profile_id), {
        game,
        since: typeof row.started_at === 'string' ? row.started_at : null,
      });
    }
  }

  const friends = [];
  const incoming = [];
  const outgoing = [];
  for (const row of rows) {
    const requester = String(row.requester_id) === String(profile.id);
    const otherId = requester ? String(row.addressee_id) : String(row.requester_id);
    const person = people.get(otherId);
    if (!person) continue;
    if (row.status === 'accepted') {
      const live = presence.get(otherId);
      friends.push({
        id: otherId,
        username: typeof person.username === 'string' ? person.username.trim() : '',
        displayName: displayName(person),
        online: Boolean(live),
        game: live ? live.game : '',
        since: live ? live.since : null,
      });
    } else if (requester) {
      outgoing.push({
        id: otherId,
        username: typeof person.username === 'string' ? person.username.trim() : '',
        displayName: displayName(person),
      });
    } else {
      incoming.push({
        id: otherId,
        username: typeof person.username === 'string' ? person.username.trim() : '',
        displayName: displayName(person),
      });
    }
  }
  friends.sort((a, b) => Number(b.online) - Number(a.online)
    || a.displayName.localeCompare(b.displayName, undefined, { sensitivity: 'base' })
    || a.id.localeCompare(b.id));
  incoming.sort((a, b) => a.displayName.localeCompare(b.displayName, undefined, { sensitivity: 'base' }));
  outgoing.sort((a, b) => a.displayName.localeCompare(b.displayName, undefined, { sensitivity: 'base' }));

  let you = { online: false, game: '', since: null };
  try {
    const ownRes = await rest(
      env,
      `presence?select=game,started_at,updated_at&profile_id=eq.${pid}&limit=1`,
    );
    if (ownRes.ok) {
      const ownRows = await ownRes.json();
      const own = Array.isArray(ownRows) ? ownRows[0] : null;
      const updated = Date.parse(own && own.updated_at);
      const game = cleanGame(own && own.game);
      if (own && game && Number.isFinite(updated) && updated >= nowMs - ONLINE_WINDOW_MS) {
        you = { online: true, game, since: typeof own.started_at === 'string' ? own.started_at : null };
      }
    }
  } catch (_) {
    // Keep the offline self state when the presence read fails.
  }

  return { ok: true, account, friends, incoming, outgoing, you };
}

async function addFriend(env, profile, rawUsername) {
  if (profile.leaderboard_opt_in !== true) {
    return { ok: false, status: 403, body: { error: 'profile_private', message: 'Turn on your public profile to add friends.' } };
  }
  const username = cleanUsername(rawUsername);
  if (!username) {
    return { ok: false, status: 400, body: { error: 'invalid_username', message: 'Type a username with 3 to 20 letters, numbers or underscores.' } };
  }
  const res = await rest(
    env,
    `profiles?select=${PROFILE_FIELDS}&username_key=eq.${encodeURIComponent(username.toLowerCase())}&limit=1`,
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  const target = rows[0] || null;
  // Private accounts are not findable by username, the same as the public
  // player search. A missing name and a private name get the same answer.
  if (!target || target.leaderboard_opt_in !== true) {
    return { ok: false, status: 404, body: { error: 'player_not_found', message: 'No public player has that username.' } };
  }
  if (String(target.id) === String(profile.id)) {
    return { ok: false, status: 400, body: { error: 'cannot_add_self', message: 'That is your own username.' } };
  }

  const existing = await pairRow(env, String(profile.id), String(target.id));
  if (existing) {
    if (existing.status === 'accepted') {
      return { ok: false, status: 409, body: { error: 'already_friends', message: `${displayName(target)} is already your friend.` } };
    }
    if (String(existing.requester_id) === String(profile.id)) {
      return { ok: false, status: 409, body: { error: 'request_pending', message: 'Your request is waiting for an answer.' } };
    }
    return { ok: false, status: 409, body: { error: 'incoming_request', message: `${displayName(target)} already sent you a request. Accept it below.` } };
  }

  const insert = await rest(env, 'friendships', {
    method: 'POST',
    headers: { 'content-type': 'application/json', prefer: 'return=representation' },
    body: JSON.stringify({
      requester_id: profile.id,
      addressee_id: target.id,
      status: 'pending',
    }),
  });
  if (insert.status === 409) {
    return { ok: false, status: 409, body: { error: 'request_pending', message: 'A request already exists.' } };
  }
  if (!insert.ok) throw new Error(`supabase ${insert.status}`);
  await broadcast(env);
  return {
    ok: true,
    status: 200,
    body: {
      ok: true,
      status: 'pending',
      request: { id: String(target.id), username: typeof target.username === 'string' ? target.username.trim() : '', displayName: displayName(target) },
      message: `Friend request sent to ${displayName(target)}.`,
    },
  };
}

async function acceptFriend(env, profile, rawId) {
  if (profile.leaderboard_opt_in !== true) {
    return { ok: false, status: 403, body: { error: 'profile_private', message: 'Turn on your public profile to accept friends.' } };
  }
  const id = String(rawId || '').trim();
  if (!UUID_RE.test(id)) {
    return { ok: false, status: 400, body: { error: 'bad_request' } };
  }
  const requester = await findProfileById(env, id);
  if (!requester) {
    return { ok: false, status: 404, body: { error: 'request_not_found', message: 'That request is no longer there.' } };
  }
  const res = await rest(
    env,
    `friendships?requester_id=eq.${encodeURIComponent(id)}&addressee_id=eq.${encodeURIComponent(String(profile.id))}&status=eq.pending`,
    {
      method: 'PATCH',
      headers: { 'content-type': 'application/json', prefer: 'return=representation' },
      body: JSON.stringify({ status: 'accepted', responded_at: new Date().toISOString() }),
    },
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  let rows = [];
  try {
    const parsed = await res.json();
    if (Array.isArray(parsed)) rows = parsed;
  } catch (_) {
    // An empty reply means no matching pending request.
  }
  let changed = rows.length > 0;
  if (!changed) {
    // A retry of the same accept, or a second accept at the same moment,
    // finds the accepted row this request (or the first one) made.
    const pair = await rest(
      env,
      `friendships?or=(and(requester_id.eq.${encodeURIComponent(id)},addressee_id.eq.${encodeURIComponent(String(profile.id))}),and(requester_id.eq.${encodeURIComponent(String(profile.id))},addressee_id.eq.${encodeURIComponent(id)}))&status=eq.accepted&limit=1`,
    );
    let accepted = false;
    if (pair.ok) {
      const found = await pair.json().catch(() => []);
      accepted = Array.isArray(found) && found.length > 0;
    }
    if (!accepted) {
      return { ok: false, status: 404, body: { error: 'request_not_found', message: 'That request is no longer there.' } };
    }
  }
  if (changed) await broadcast(env);
  return {
    ok: true,
    status: 200,
    body: { ok: true, friend: { id, username: typeof requester.username === 'string' ? requester.username.trim() : '', displayName: displayName(requester) }, message: `You and ${displayName(requester)} are now friends.` },
  };
}

async function removeFriend(env, profile, rawId) {
  const id = String(rawId || '').trim();
  if (!UUID_RE.test(id)) {
    return { ok: false, status: 400, body: { error: 'bad_request' } };
  }
  const me = String(profile.id);
  const res = await rest(
    env,
    `friendships?or=(and(requester_id.eq.${encodeURIComponent(me)},addressee_id.eq.${encodeURIComponent(id)}),and(requester_id.eq.${encodeURIComponent(id)},addressee_id.eq.${encodeURIComponent(me)}))`,
    {
      method: 'DELETE',
      headers: { prefer: 'return=representation' },
    },
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  let rows = [];
  try {
    const parsed = await res.json();
    if (Array.isArray(parsed)) rows = parsed;
  } catch (_) {
    // Deleting a missing row is still a successful removal.
  }
  if (rows.length > 0) await broadcast(env);
  return { ok: true, status: 200, body: { ok: true, removed: rows.length } };
}

async function setPresence(env, profile, rawGame) {
  const pid = encodeURIComponent(String(profile.id));
  const game = cleanGame(rawGame);
  // A private profile never keeps or shares a live game row.
  if (profile.leaderboard_opt_in !== true || !game) {
    if (profile.leaderboard_opt_in === true) {
      const existingRes = await rest(env, `presence?select=profile_id&profile_id=eq.${pid}&limit=1`);
      const existingRows = existingRes.ok ? await existingRes.json().catch(() => []) : [];
      const del = await rest(env, `presence?profile_id=eq.${pid}`, { method: 'DELETE' });
      if (!del.ok) throw new Error(`supabase ${del.status}`);
      if (Array.isArray(existingRows) && existingRows.length > 0) await broadcast(env);
    }
    return { ok: true, status: 200, body: { ok: true, hidden: profile.leaderboard_opt_in !== true } };
  }

  const existingRes = await rest(env, `presence?select=game,started_at&profile_id=eq.${pid}&limit=1`);
  if (!existingRes.ok) throw new Error(`supabase ${existingRes.status}`);
  const existingRows = await existingRes.json();
  const existing = Array.isArray(existingRows) ? existingRows[0] : null;
  const nowIso = new Date().toISOString();
  const startedAt = existing && existing.game === game && typeof existing.started_at === 'string'
    ? existing.started_at
    : nowIso;
  const changed = !existing || existing.game !== game;
  const res = await rest(env, 'presence?on_conflict=profile_id', {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      prefer: 'resolution=merge-duplicates,return=minimal',
    },
    body: JSON.stringify({ profile_id: profile.id, game, started_at: startedAt, updated_at: nowIso }),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  if (changed) await broadcast(env);
  return { ok: true, status: 200, body: { ok: true, game } };
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'POST') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'POST' });
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }
  const limit = friendsLimiter.take(clientAddress(request));
  if (!limit.allowed) {
    return json({ error: 'rate_limited' }, 429, { 'retry-after': String(limit.retryAfter) });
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

  const action = typeof body.action === 'string' ? body.action.trim().toLowerCase() : 'list';
  if (!['list', 'add', 'accept', 'remove', 'presence'].includes(action)) {
    return json({ error: 'bad_request' }, 400);
  }

  try {
    const profile = await findProfile(env, keyHash);
    if (!profile) return json({ error: 'invalid_key' }, 401);

    if (action === 'list') return json(await listFriends(env, profile));
    if (action === 'add') {
      const result = await addFriend(env, profile, body.username);
      return json(result.body, result.status);
    }
    if (action === 'accept') {
      const result = await acceptFriend(env, profile, body.id);
      return json(result.body, result.status);
    }
    if (action === 'remove') {
      const result = await removeFriend(env, profile, body.id);
      return json(result.body, result.status);
    }
    const result = await setPresence(env, profile, body.game);
    return json(result.body, result.status);
  } catch (_) {
    return json({ error: 'unavailable' }, 502);
  }
}

export async function onRequestPost(context) {
  return onRequest(context);
}
