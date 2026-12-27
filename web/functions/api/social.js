// POST /api/social   body: { "key": "<key>" | "keyHash": "<64 hex>",
//                            "action": "privacy_get" | "privacy_set" | "follow" |
//                                      "unfollow" | "feed" | "guild_get" |
//                                      "guild_create" | "guild_join" | "guild_leave",
//                            "privacy": {...}, "username": "...",
//                            "code": "...", "name": "..." }
//
// Privacy-aware social features. Only public, opted-in profile data is ever
// returned. Each public profile's privacy flags (hours, library, wrapped,
// feed, achievements) hide the matching sections before a response is built.
// Tables are created by web/supabase/social.sql; when a table is missing the
// endpoint degrades to an honest empty/unavailable answer instead of failing
// the page.
//
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY. Needs web/supabase/social.sql.

import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const SCHEMA = 'gamehours';
const UPSTREAM_TIMEOUT_MS = 8000;
const NAME_MAX = 60;
const socialLimiter = createRateLimiter(90);

export function resetSocialLimits() {
  socialLimiter.reset();
}

const PRIVACY_KEYS = ['hours', 'library', 'wrapped', 'feed', 'achievements'];
const PRIVACY_COLUMNS = {
  hours: 'show_hours',
  library: 'show_library',
  wrapped: 'show_wrapped',
  feed: 'show_feed',
  achievements: 'show_achievements',
};
export const DEFAULT_PRIVACY = Object.freeze({
  hours: true,
  library: true,
  wrapped: true,
  feed: true,
  achievements: true,
});
const CODE_ALPHABET = 'ABCDEFGHJKLMNPQRSTUVWXYZ23456789';
const KEY_HASH_RE = /^[0-9a-f]{64}$/;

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

export function fallbackDisplayName(profileId) {
  const hex = String(profileId || '').replace(/-/g, '').toLowerCase();
  return `Player-${hex.slice(0, 6)}`;
}

export function validatePrivacy(input) {
  if (!input || typeof input !== 'object' || Array.isArray(input)) return null;
  const out = { ...DEFAULT_PRIVACY };
  for (const key of PRIVACY_KEYS) {
    if (input[key] === undefined) continue;
    if (typeof input[key] !== 'boolean') return null;
    out[key] = input[key];
  }
  return out;
}

export function normalizeJoinCode(raw) {
  const code = String(raw || '').toUpperCase().replace(/[\s-]+/g, '');
  return /^[A-HJ-NP-Z2-9]{6}$/.test(code) ? code : '';
}

function newJoinCode() {
  const bytes = new Uint8Array(6);
  crypto.getRandomValues(bytes);
  let code = '';
  for (const byte of bytes) code += CODE_ALPHABET[byte % CODE_ALPHABET.length];
  return code;
}

function privacyFromRow(row) {
  if (!row || typeof row !== 'object') return { ...DEFAULT_PRIVACY };
  const out = {};
  for (const key of PRIVACY_KEYS) {
    const value = row[PRIVACY_COLUMNS[key]];
    out[key] = value === undefined || value === null ? true : value === true;
  }
  return out;
}

// Read privacy flags for one profile. A missing table or row means the safe
// defaults (everything visible) so existing profiles keep working.
async function privacyFor(env, profileId) {
  try {
    const res = await rest(
      env,
      `profile_privacy?select=show_hours,show_library,show_wrapped,show_feed,show_achievements&profile_id=eq.${encodeURIComponent(profileId)}&limit=1`,
    );
    if (!res.ok) return { ...DEFAULT_PRIVACY };
    const rows = await res.json();
    return privacyFromRow(Array.isArray(rows) ? rows[0] : null);
  } catch (_) {
    return { ...DEFAULT_PRIVACY };
  }
}

async function savePrivacy(env, profileId, privacy) {
  const res = await rest(env, 'profile_privacy?on_conflict=profile_id', {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      prefer: 'resolution=merge-duplicates,return=minimal',
    },
    body: JSON.stringify({
      profile_id: profileId,
      show_hours: privacy.hours,
      show_library: privacy.library,
      show_wrapped: privacy.wrapped,
      show_feed: privacy.feed,
      show_achievements: privacy.achievements,
      updated_at: new Date().toISOString(),
    }),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
}

function seconds(value) {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? Math.round(n) : 0;
}

function cleanGames(value) {
  if (!Array.isArray(value)) return [];
  return value
    .slice(0, 5)
    .map((row) => ({ name: String((row && row.name) || '').slice(0, 200), seconds: seconds(row && row.seconds) }))
    .filter((row) => row.name && row.seconds > 0);
}

function cleanRecent(value) {
  if (!Array.isArray(value)) return [];
  const out = [];
  for (const row of value.slice(0, 5)) {
    const game = String((row && row.game) || '').slice(0, 200);
    const startedAt = typeof (row && row.startedAt) === 'string' ? row.startedAt : '';
    const secs = seconds(row && row.seconds);
    if (!game || !startedAt || secs <= 0) continue;
    out.push({ game, startedAt, seconds: secs });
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

// Apply one profile's privacy flags to an already-cleaned public profile row.
// Sections turned off are emptied before the data can reach another player.
export function filterByPrivacy(row, privacy) {
  if (!row || typeof row !== 'object') return null;
  const flags = privacy || DEFAULT_PRIVACY;
  const out = {
    displayName: String(row.display_name || row.displayName || '').trim().slice(0, NAME_MAX),
    totalSeconds: seconds(row.total_seconds ?? row.totalSeconds),
    sessionCount: Math.max(0, Math.trunc(Number(row.session_count ?? row.sessionCount) || 0)),
    topGames: cleanGames(row.top_games ?? row.topGames),
    recentActivity: cleanRecent(row.recent_activity ?? row.recentActivity),
    playDays: cleanDays(row.play_days ?? row.playDays),
  };
  if (!out.displayName) return null;
  if (!flags.hours) {
    out.totalSeconds = 0;
    out.sessionCount = 0;
    out.playDays = [];
  }
  if (!flags.wrapped) out.playDays = [];
  if (!flags.library) {
    out.topGames = [];
    out.recentActivity = [];
  }
  if (!flags.feed) out.recentActivity = [];
  // The public profile API does not expose achievements; the flag is kept so
  // clients and tests can confirm it is respected where achievements appear.
  return out;
}

async function publicProfile(env, name) {
  const res = await rest(env, 'rpc/public_player_profile', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ p_name: name }),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows) || rows.length === 0) return null;
  return filterByPrivacy(rows[0], null);
}

async function profileByUsername(env, username) {
  const name = String(username || '').trim();
  if (!name || name.length > NAME_MAX) return null;
  const res = await rest(
    env,
    `profiles?select=id,username,leaderboard_opt_in&username_key=eq.${encodeURIComponent(name.toLowerCase())}&limit=1`,
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  return Array.isArray(rows) ? rows[0] || null : null;
}

async function profileById(env, id) {
  const res = await rest(
    env,
    `profiles?select=id,username,leaderboard_opt_in&id=eq.${encodeURIComponent(id)}&limit=1`,
  );
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  return Array.isArray(rows) ? rows[0] || null : null;
}

function publicName(profile) {
  const username = profile && typeof profile.username === 'string' ? profile.username.trim() : '';
  return username || fallbackDisplayName(profile && profile.id);
}

async function addFollow(env, profile, rawUsername) {
  const username = String(rawUsername || '').trim();
  if (!username || username.length > NAME_MAX) {
    return { status: 400, body: { error: 'bad_request' } };
  }
  const target = await profileByUsername(env, username);
  if (!target || target.leaderboard_opt_in !== true) {
    return { status: 404, body: { error: 'not_public', message: 'That player is not on the public leaderboard.' } };
  }
  if (String(target.id) === String(profile.id)) {
    return { status: 400, body: { error: 'cannot_follow_self' } };
  }
  const res = await rest(env, 'follows?on_conflict=follower_id,followee_id', {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      prefer: 'resolution=merge-duplicates,return=minimal',
    },
    body: JSON.stringify({ follower_id: profile.id, followee_id: target.id }),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  return { status: 200, body: { ok: true, following: publicName(target) } };
}

async function removeFollow(env, profile, rawUsername) {
  const username = String(rawUsername || '').trim();
  if (!username || username.length > NAME_MAX) {
    return { status: 400, body: { error: 'bad_request' } };
  }
  const target = await profileByUsername(env, username);
  if (!target) return { status: 404, body: { error: 'not_found' } };
  const pid = encodeURIComponent(String(profile.id));
  const tid = encodeURIComponent(String(target.id));
  const res = await rest(env, `follows?follower_id=eq.${pid}&followee_id=eq.${tid}`, {
    method: 'DELETE',
    headers: { prefer: 'return=minimal' },
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  return { status: 200, body: { ok: true } };
}

async function friendFeed(env, profile) {
  const pid = encodeURIComponent(String(profile.id));
  const followRes = await rest(
    env,
    `follows?select=followee_id&follower_id=eq.${pid}&order=created_at.desc&limit=50`,
  );
  if (!followRes.ok) {
    return {
      ok: true,
      feed: [],
      following: [],
      available: false,
      note: 'The friend feed is not set up on this server yet. Run web/supabase/social.sql.',
    };
  }
  const followRows = await followRes.json();
  const ids = (Array.isArray(followRows) ? followRows : [])
    .map((row) => String((row && row.followee_id) || ''))
    .filter(Boolean);
  const feed = [];
  const following = [];
  for (const id of ids) {
    const target = await profileById(env, id);
    if (!target || target.leaderboard_opt_in !== true) continue;
    const name = publicName(target);
    const privacy = await privacyFor(env, String(target.id));
    if (!privacy.feed) continue;
    const row = await publicProfile(env, name);
    if (!row) continue;
    const filtered = filterByPrivacy({
      display_name: row.displayName,
      total_seconds: row.totalSeconds,
      session_count: row.sessionCount,
      top_games: row.topGames,
      recent_activity: row.recentActivity,
      play_days: row.playDays,
    }, privacy);
    if (!filtered) continue;
    following.push(name);
    if (!privacy.feed) continue;
    feed.push({
      name: filtered.displayName,
      totalSeconds: filtered.totalSeconds,
      sessionCount: filtered.sessionCount,
      topGames: filtered.topGames,
      recentActivity: filtered.recentActivity.filter((item) => privacy.library),
      playDays: filtered.playDays,
      latest: filtered.recentActivity[0] ? filtered.recentActivity[0].startedAt : '',
    });
  }
  feed.sort((a, b) => String(b.latest).localeCompare(String(a.latest)) || a.name.localeCompare(b.name));
  return {
    ok: true,
    available: true,
    following,
    feed: feed.slice(0, 20).map(({ latest, ...entry }) => entry),
  };
}

async function memberGuild(env, profileId) {
  const pid = encodeURIComponent(String(profileId));
  const res = await rest(env, `guild_members?select=guild_id&profile_id=eq.${pid}&limit=1`);
  if (!res.ok) return { available: false, guild: null };
  const rows = await res.json();
  const guildId = Array.isArray(rows) && rows[0] ? String(rows[0].guild_id || '') : '';
  if (!guildId) return { available: true, guild: null };
  const guildRes = await rest(
    env,
    `guilds?select=id,name,join_code&id=eq.${encodeURIComponent(guildId)}&limit=1`,
  );
  if (!guildRes.ok) return { available: false, guild: null };
  const guildRows = await guildRes.json();
  const guild = Array.isArray(guildRows) ? guildRows[0] : null;
  if (!guild) return { available: true, guild: null };
  return { available: true, guild: await guildPayload(env, guild, profileId) };
}

async function guildPayload(env, guild, profileId) {
  const gid = encodeURIComponent(String(guild.id));
  const membersRes = await rest(env, `guild_members?select=profile_id&guild_id=eq.${gid}`);
  if (!membersRes.ok) throw new Error(`supabase ${membersRes.status}`);
  const memberRows = await membersRes.json();
  const memberIds = (Array.isArray(memberRows) ? memberRows : [])
    .map((row) => String((row && row.profile_id) || ''))
    .filter(Boolean);
  const board = [];
  let hidden = 0;
  if (memberIds.length > 0) {
    const profilesRes = await rest(
      env,
      `profiles?select=id,username,leaderboard_opt_in&id=in.(${memberIds.map(encodeURIComponent).join(',')})`,
    );
    if (!profilesRes.ok) throw new Error(`supabase ${profilesRes.status}`);
    const profileRows = await profilesRes.json();
    const optedIn = (Array.isArray(profileRows) ? profileRows : [])
      .filter((row) => row && row.leaderboard_opt_in === true);
    hidden = memberIds.length - optedIn.length;
    if (optedIn.length > 0) {
      const totals = new Map();
      const ids = optedIn.map((row) => encodeURIComponent(String(row.id)));
      const sessionsRes = await rest(
        env,
        `sessions?select=profile_id,seconds&profile_id=in.(${ids.join(',')})&seconds=gt.0`,
      );
      if (!sessionsRes.ok) throw new Error(`supabase ${sessionsRes.status}`);
      const sessionRows = await sessionsRes.json();
      for (const row of Array.isArray(sessionRows) ? sessionRows : []) {
        const key = String(row && row.profile_id);
        totals.set(key, (totals.get(key) || 0) + seconds(row && row.seconds));
      }
      for (const row of optedIn) {
        board.push({
          name: publicName(row),
          seconds: totals.get(String(row.id)) || 0,
          isYou: String(row.id) === String(profileId),
        });
      }
      board.sort((a, b) => b.seconds - a.seconds || a.name.localeCompare(b.name));
    }
  }
  return {
    name: String(guild.name || '').slice(0, 60),
    joinCode: String(guild.join_code || ''),
    members: board,
    hiddenMembers: hidden,
  };
}

async function createGuild(env, profile, rawName) {
  const name = String(rawName || '').trim().slice(0, 40);
  if (name.length < 2) return { status: 400, body: { error: 'bad_request', message: 'Enter a guild name of 2 to 40 characters.' } };
  const existing = await memberGuild(env, profile.id);
  if (existing.available && existing.guild) {
    return { status: 409, body: { error: 'already_in_guild', guild: existing.guild } };
  }
  for (let attempt = 0; attempt < 4; attempt++) {
    const code = newJoinCode();
    const res = await rest(env, 'guilds', {
      method: 'POST',
      headers: { 'content-type': 'application/json', prefer: 'return=representation' },
      body: JSON.stringify({ name, join_code: code, owner_id: profile.id }),
    });
    if (res.status === 409) continue;
    if (!res.ok) throw new Error(`supabase ${res.status}`);
    const rows = await res.json();
    const guild = Array.isArray(rows) ? rows[0] : null;
    if (!guild) throw new Error('supabase shape');
    const memberRes = await rest(env, 'guild_members', {
      method: 'POST',
      headers: { 'content-type': 'application/json', prefer: 'return=minimal' },
      body: JSON.stringify({ guild_id: guild.id, profile_id: profile.id }),
    });
    if (!memberRes.ok) throw new Error(`supabase ${memberRes.status}`);
    return { status: 200, body: { ok: true, guild: await guildPayload(env, guild, profile.id) } };
  }
  return { status: 503, body: { error: 'unavailable' } };
}

async function joinGuild(env, profile, rawCode) {
  const code = normalizeJoinCode(rawCode);
  if (!code) return { status: 400, body: { error: 'invalid_code', message: 'Enter the 6-character guild join code.' } };
  const res = await rest(env, `guilds?select=id,name,join_code&join_code=eq.${encodeURIComponent(code)}&limit=1`);
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  const guild = Array.isArray(rows) ? rows[0] : null;
  if (!guild) return { status: 404, body: { error: 'guild_not_found' } };
  const memberRes = await rest(env, 'guild_members?on_conflict=guild_id,profile_id', {
    method: 'POST',
    headers: { 'content-type': 'application/json', prefer: 'resolution=merge-duplicates,return=minimal' },
    body: JSON.stringify({ guild_id: guild.id, profile_id: profile.id }),
  });
  if (!memberRes.ok) throw new Error(`supabase ${memberRes.status}`);
  return { status: 200, body: { ok: true, guild: await guildPayload(env, guild, profile.id) } };
}

async function leaveGuild(env, profile) {
  const pid = encodeURIComponent(String(profile.id));
  const res = await rest(env, `guild_members?profile_id=eq.${pid}`, {
    method: 'DELETE',
    headers: { prefer: 'return=minimal' },
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  return { status: 200, body: { ok: true, guild: null } };
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'POST') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'POST' });
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }
  const limit = socialLimiter.take(clientAddress(request));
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

  const action = typeof body.action === 'string' ? body.action.trim().toLowerCase() : '';
  const actions = [
    'privacy_get', 'privacy_set', 'follow', 'unfollow', 'feed',
    'guild_get', 'guild_create', 'guild_join', 'guild_leave',
  ];
  if (!actions.includes(action)) return json({ error: 'bad_request' }, 400);

  try {
    const profileRes = await rest(
      env,
      `profiles?select=id,username,leaderboard_opt_in,key_hash&key_hash=eq.${encodeURIComponent(keyHash)}&limit=1`,
    );
    if (!profileRes.ok) return json({ error: 'unavailable' }, 502);
    const profiles = await profileRes.json();
    const profile = Array.isArray(profiles) ? profiles[0] || null : null;
    if (!profile) return json({ error: 'invalid_key' }, 401);

    if (action === 'privacy_get') {
      return json({ ok: true, privacy: await privacyFor(env, String(profile.id)) });
    }
    if (action === 'privacy_set') {
      const privacy = validatePrivacy(body.privacy);
      if (!privacy) return json({ error: 'bad_request' }, 400);
      try {
        await savePrivacy(env, String(profile.id), privacy);
      } catch {
        return json({
          ok: false,
          error: 'unavailable',
          note: 'Privacy settings need web/supabase/social.sql on this server.',
        }, 502);
      }
      return json({ ok: true, privacy });
    }
    if (action === 'follow') {
      const result = await addFollow(env, profile, body.username);
      return json(result.body, result.status);
    }
    if (action === 'unfollow') {
      const result = await removeFollow(env, profile, body.username);
      return json(result.body, result.status);
    }
    if (action === 'feed') {
      return json(await friendFeed(env, profile));
    }
    if (action === 'guild_get') {
      const current = await memberGuild(env, profile.id);
      if (!current.available) {
        return json({
          ok: true,
          guild: null,
          available: false,
          note: 'Guilds are not set up on this server yet. Run web/supabase/social.sql.',
        });
      }
      return json({ ok: true, available: true, guild: current.guild });
    }
    if (action === 'guild_create') {
      const result = await createGuild(env, profile, body.name);
      return json(result.body, result.status);
    }
    if (action === 'guild_join') {
      const result = await joinGuild(env, profile, body.code);
      return json(result.body, result.status);
    }
    const result = await leaveGuild(env, profile);
    return json(result.body, result.status);
  } catch {
    return json({ error: 'unavailable' }, 502);
  }
}
