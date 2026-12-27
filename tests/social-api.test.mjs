// Tests for POST /api/social: privacy flags, friends feed, follows and guilds.
// A small in-memory Supabase stand-in exercises the real request/response code.
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import {
  onRequest,
  resetSocialLimits,
  validatePrivacy,
  normalizeJoinCode,
  filterByPrivacy,
  DEFAULT_PRIVACY,
} from '../web/functions/api/social.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;
let db;
let calls;

function jsonResponse(data, status = 200) {
  return new Response(JSON.stringify(data), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

function filterRows(table, params) {
  let rows = [...(db[table] || [])];
  for (const [key, value] of params.entries()) {
    if (['select', 'order', 'limit', 'on_conflict', 'columns'].includes(key)) continue;
    if (key === 'id' && value.startsWith('in.(')) {
      const ids = value.slice(4, -1).split(',').map((part) => decodeURIComponent(part.replace(/^"|"$/g, '')));
      rows = rows.filter((row) => ids.includes(String(row.id)));
      continue;
    }
    if (value.startsWith('eq.')) {
      const target = decodeURIComponent(value.slice(3));
      rows = rows.filter((row) => String(row[key]) === target);
    } else if (value.startsWith('gt.')) {
      const target = Number(value.slice(3));
      rows = rows.filter((row) => Number(row[key]) > target);
    }
  }
  return rows;
}

function parseBody(init) {
  if (!init || !init.body) return null;
  try { return JSON.parse(init.body); } catch (_) { return null; }
}

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const method = (init.method || 'GET').toUpperCase();
  const body = parseBody(init);
  calls.push({ method, path: target.pathname, query: target.search, body });
  if (target.pathname === '/rest/v1/rpc/public_player_profile') {
    const row = db.rpc[body.p_name];
    return jsonResponse(row ? [row] : []);
  }
  const prefix = '/rest/v1/';
  if (!target.pathname.startsWith(prefix)) return jsonResponse({ message: 'bad path' }, 404);
  const table = target.pathname.slice(prefix.length);
  if (!Object.prototype.hasOwnProperty.call(db, table)) {
    return jsonResponse({ message: `relation gamehours.${table} does not exist` }, 404);
  }
  if (method === 'GET') {
    const rows = filterRows(table, target.searchParams);
    const limit = Number(target.searchParams.get('limit'));
    return jsonResponse(Number.isFinite(limit) && limit > 0 ? rows.slice(0, limit) : rows);
  }
  if (method === 'POST') {
    const onConflict = target.searchParams.get('on_conflict');
    const keys = onConflict ? onConflict.split(',') : null;
    const items = Array.isArray(body) ? body : [body];
    const out = [];
    for (const item of items) {
      if (table === 'guilds' && db.guilds.some((row) => row.join_code === item.join_code)) {
        return jsonResponse({ message: 'duplicate join_code' }, 409);
      }
      if (keys) {
        const existing = db[table].findIndex((row) => keys.every((key) => String(row[key]) === String(item[key])));
        if (existing >= 0) {
          db[table][existing] = { ...db[table][existing], ...item };
          out.push(db[table][existing]);
          continue;
        }
      }
      const row = { id: item.id || `row-${db[table].length + 1}`, ...item };
      db[table].push(row);
      out.push(row);
    }
    const prefer = String((init.headers || {}).prefer || (init.headers || {})['Prefer'] || '');
    const headers = Object.fromEntries(Object.entries(init.headers || {}).map(([k, v]) => [k.toLowerCase(), v]));
    const wantsReturn = String(headers.prefer || '').includes('return=representation');
    return jsonResponse(wantsReturn ? out : null, 201);
  }
  if (method === 'DELETE') {
    const matched = new Set(filterRows(table, target.searchParams).map((row) => JSON.stringify(row)));
    db[table] = db[table].filter((row) => !matched.has(JSON.stringify(row)));
    return new Response(null, { status: 204 });
  }
  return jsonResponse({ message: 'unsupported' }, 405);
}

function resetDb() {
  const keyHash = (key) => createHash('sha256').update(key).digest('hex');
  const profileA = { id: 'aaaaaaaa-0000-0000-0000-000000000001', username: 'parth_7', username_key: 'parth_7', leaderboard_opt_in: true, key_hash: keyHash('secret') };
  const profileB = { id: 'bbbbbbbb-0000-0000-0000-000000000002', username: 'friend_b', username_key: 'friend_b', leaderboard_opt_in: true, key_hash: keyHash('friend-secret') };
  const profileC = { id: 'cccccccc-0000-0000-0000-000000000003', username: 'private_c', username_key: 'private_c', leaderboard_opt_in: false, key_hash: keyHash('private-secret') };
  const profileD = { id: 'dddddddd-0000-0000-0000-000000000004', username: 'quiet_d', username_key: 'quiet_d', leaderboard_opt_in: true, key_hash: keyHash('quiet-secret') };
  db = {
    profiles: [profileA, profileB, profileC, profileD],
    profile_privacy: [],
    follows: [],
    guilds: [],
    guild_members: [],
    sessions: [
      { id: 's1', profile_id: profileA.id, seconds: 7200 },
      { id: 's2', profile_id: profileB.id, seconds: 10800 },
      { id: 's3', profile_id: profileC.id, seconds: 99999 },
      { id: 's4', profile_id: profileD.id, seconds: 3600 },
    ],
    rpc: {
      friend_b: {
        display_name: 'friend_b',
        total_seconds: 10800,
        session_count: 4,
        top_games: [{ name: 'Hades II', seconds: 9000 }, { name: '', seconds: 1 }],
        recent_activity: [{ game: 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 1800, id: 'leak' }],
        play_days: [{ date: '2026-12-20', seconds: 1800 }],
      },
      quiet_d: {
        display_name: 'quiet_d',
        total_seconds: 3600,
        session_count: 1,
        top_games: [{ name: 'Celeste', seconds: 3600 }],
        recent_activity: [],
        play_days: [{ date: '2026-12-19', seconds: 3600 }],
      },
    },
  };
}

function post(payload) {
  return onRequest({
    request: new Request('https://gamehours.pages.dev/api/social', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(payload),
    }),
    env: ENV,
  });
}

async function bodyOf(res) {
  return res.json();
}

beforeEach(() => {
  resetDb();
  calls = [];
  resetSocialLimits();
  globalThis.fetch = fakeFetch;
});

afterEach(() => {
  globalThis.fetch = realFetch;
});

test('validatePrivacy accepts all five flags and defaults missing ones to visible', () => {
  assert.deepEqual(validatePrivacy({}), DEFAULT_PRIVACY);
  assert.equal(validatePrivacy({ hours: false }).hours, false);
  assert.equal(validatePrivacy({ hours: false }).library, true);
  assert.equal(validatePrivacy({ hours: 'no' }), null);
  assert.equal(validatePrivacy(null), null);
  assert.equal(normalizeJoinCode('abc-234'), 'ABC234');
  assert.equal(normalizeJoinCode('nope!'), '');
});

test('social actions require a valid key and a known action', async () => {
  const bad = await post({ action: 'feed' });
  assert.equal(bad.status, 401);
  const unknown = await post({ key: 'secret', action: 'dance' });
  assert.equal(unknown.status, 400);
  const missing = await post({ key: 'nope', action: 'feed' });
  assert.equal(missing.status, 401);
});

test('privacy_get returns defaults when no row exists, privacy_set saves the flags', async () => {
  const initial = await post({ key: 'secret', action: 'privacy_get' });
  assert.equal(initial.status, 200);
  assert.deepEqual((await bodyOf(initial)).privacy, DEFAULT_PRIVACY);

  const privacy = { hours: false, library: true, wrapped: false, feed: true, achievements: false };
  const saved = await post({ key: 'secret', action: 'privacy_set', privacy });
  assert.equal(saved.status, 200);
  assert.equal((await bodyOf(saved)).ok, true);
  assert.equal(db.profile_privacy.length, 1);
  assert.equal(db.profile_privacy[0].show_hours, false);
  assert.equal(db.profile_privacy[0].show_wrapped, false);
  assert.equal(db.profile_privacy[0].show_achievements, false);

  const reloaded = await post({ key: 'secret', action: 'privacy_get' });
  assert.deepEqual((await bodyOf(reloaded)).privacy, privacy);

  const invalid = await post({ key: 'secret', action: 'privacy_set', privacy: { hours: 'nope' } });
  assert.equal(invalid.status, 400);
});

test('privacy_set returns an honest 502 when the table is missing', async () => {
  delete db.profile_privacy;
  const res = await post({ key: 'secret', action: 'privacy_set', privacy: { hours: false } });
  assert.equal(res.status, 502);
  const body = await bodyOf(res);
  assert.equal(body.ok, false);
  assert.match(body.note, /social\.sql/);
  const get = await post({ key: 'secret', action: 'privacy_get' });
  assert.equal(get.status, 200);
  assert.deepEqual((await bodyOf(get)).privacy, DEFAULT_PRIVACY);
});

test('follow only accepts opted-in public players and unfollow removes the row', async () => {
  const follow = await post({ key: 'secret', action: 'follow', username: 'Friend_B' });
  assert.equal(follow.status, 200);
  assert.deepEqual(await bodyOf(follow), { ok: true, following: 'friend_b' });
  assert.equal(db.follows.length, 1);
  assert.equal(db.follows[0].follower_id, db.profiles[0].id);
  assert.equal(db.follows[0].followee_id, db.profiles[1].id);

  const repeat = await post({ key: 'secret', action: 'follow', username: 'friend_b' });
  assert.equal(repeat.status, 200);
  assert.equal(db.follows.length, 1, 'following twice keeps one row');

  for (const username of ['private_c', 'nobody']) {
    const rejected = await post({ key: 'secret', action: 'follow', username });
    assert.equal(rejected.status, 404);
    assert.equal((await bodyOf(rejected)).error, 'not_public');
  }
  const self = await post({ key: 'secret', action: 'follow', username: 'parth_7' });
  assert.equal(self.status, 400);
  assert.equal((await bodyOf(self)).error, 'cannot_follow_self');

  const unfollow = await post({ key: 'secret', action: 'unfollow', username: 'friend_b' });
  assert.equal(unfollow.status, 200);
  assert.equal(db.follows.length, 0);
});

test('friend feed contains only opted-in public data and respects feed, hours and library flags', async () => {
  db.follows.push(
    { follower_id: db.profiles[0].id, followee_id: db.profiles[1].id },
    { follower_id: db.profiles[0].id, followee_id: db.profiles[3].id },
    { follower_id: db.profiles[0].id, followee_id: db.profiles[2].id },
  );
  // quiet_d turned the whole feed section off.
  db.profile_privacy.push({
    profile_id: db.profiles[3].id,
    show_hours: true, show_library: true, show_wrapped: true, show_feed: false, show_achievements: true,
  });
  // friend_b hides hours and wrapped, keeps library.
  db.profile_privacy.push({
    profile_id: db.profiles[1].id,
    show_hours: false, show_library: true, show_wrapped: false, show_feed: true, show_achievements: true,
  });

  const res = await post({ key: 'secret', action: 'feed' });
  assert.equal(res.status, 200);
  const text = await res.text();
  assert.doesNotMatch(text, /99999|private_c|quiet_d|leak|key_hash|profile_id|aaaaaaaa/i);
  const body = JSON.parse(text);
  assert.equal(body.ok, true);
  assert.equal(body.available, true);
  assert.equal(body.feed.length, 1);
  const entry = body.feed[0];
  assert.equal(entry.name, 'friend_b');
  assert.equal(entry.totalSeconds, 0, 'hours hidden by privacy flag');
  assert.equal(entry.sessionCount, 0);
  assert.deepEqual(entry.playDays, []);
  assert.deepEqual(entry.topGames, [{ name: 'Hades II', seconds: 9000 }]);
  assert.deepEqual(entry.recentActivity, [{ game: 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 1800 }]);
});

test('filterByPrivacy empties only the sections that are off', () => {
  const row = {
    display_name: 'X', total_seconds: 100, session_count: 2,
    top_games: [{ name: 'G', seconds: 100 }], recent_activity: [{ game: 'G', startedAt: '2026-01-01T00:00:00Z', seconds: 10 }],
    play_days: [{ date: '2026-01-01', seconds: 100 }],
  };
  const hiddenHours = filterByPrivacy(row, { hours: false, library: true, wrapped: true, feed: true, achievements: true });
  assert.equal(hiddenHours.totalSeconds, 0);
  assert.deepEqual(hiddenHours.playDays, []);
  assert.equal(hiddenHours.topGames.length, 1);
  const hiddenLibrary = filterByPrivacy(row, { hours: true, library: false, wrapped: true, feed: true, achievements: true });
  assert.equal(hiddenLibrary.totalSeconds, 100);
  assert.deepEqual(hiddenLibrary.topGames, []);
  assert.deepEqual(hiddenLibrary.recentActivity, []);
  const hiddenWrapped = filterByPrivacy(row, { hours: true, library: true, wrapped: false, feed: true, achievements: true });
  assert.deepEqual(hiddenWrapped.playDays, []);
  assert.equal(hiddenWrapped.totalSeconds, 100);
});

test('feed reports unavailable honestly when follows table is missing', async () => {
  delete db.follows;
  const res = await post({ key: 'secret', action: 'feed' });
  assert.equal(res.status, 200);
  const body = await bodyOf(res);
  assert.equal(body.available, false);
  assert.deepEqual(body.feed, []);
  assert.match(body.note, /social\.sql/);
});

test('guild create, join, leaderboard and leave use the real opt-in totals', async () => {
  const created = await post({ key: 'secret', action: 'guild_create', name: 'Night Shift' });
  assert.equal(created.status, 200);
  const guild = (await bodyOf(created)).guild;
  assert.equal(guild.name, 'Night Shift');
  assert.match(guild.joinCode, /^[A-HJ-NP-Z2-9]{6}$/);
  assert.equal(guild.members.length, 1);
  assert.equal(guild.members[0].isYou, true);
  assert.equal(guild.members[0].seconds, 7200);

  // friend_b joins with a messy code; private_c joins too but stays private.
  const joined = await post({ key: 'friend-secret', action: 'guild_join', code: `${guild.joinCode.slice(0, 3)}-${guild.joinCode.slice(3)}`.toLowerCase() });
  assert.equal(joined.status, 200);
  assert.equal((await bodyOf(joined)).guild.joinCode, guild.joinCode);
  await post({ key: 'private-secret', action: 'guild_join', code: guild.joinCode });

  const viewed = await post({ key: 'secret', action: 'guild_get' });
  const board = (await bodyOf(viewed)).guild;
  assert.equal(board.members.length, 2);
  assert.equal(board.members[0].name, 'friend_b');
  assert.equal(board.members[0].seconds, 10800);
  assert.equal(board.members[1].name, 'parth_7');
  assert.equal(board.members[1].seconds, 7200);
  assert.equal(board.hiddenMembers, 1);
  assert.doesNotMatch(JSON.stringify(board), /private_c|99999|aaaaaaaa|key_hash/i);

  const badCode = await post({ key: 'secret', action: 'guild_join', code: 'ZZZZZZ' });
  assert.equal(badCode.status, 404);
  assert.equal((await bodyOf(badCode)).error, 'guild_not_found');
  const invalid = await post({ key: 'secret', action: 'guild_join', code: '!!' });
  assert.equal(invalid.status, 400);

  const again = await post({ key: 'secret', action: 'guild_create', name: 'Second' });
  assert.equal(again.status, 409);
  assert.equal((await bodyOf(again)).error, 'already_in_guild');

  const left = await post({ key: 'secret', action: 'guild_leave' });
  assert.equal(left.status, 200);
  assert.deepEqual(await bodyOf(left), { ok: true, guild: null });
  const after = await post({ key: 'secret', action: 'guild_get' });
  assert.equal((await bodyOf(after)).guild, null);
});

test('guild actions degrade to an honest note when guild tables are missing', async () => {
  delete db.guild_members;
  const res = await post({ key: 'secret', action: 'guild_get' });
  assert.equal(res.status, 200);
  const body = await bodyOf(res);
  assert.equal(body.guild, null);
  assert.equal(body.available, false);
  assert.match(body.note, /social\.sql/);
  const create = await post({ key: 'secret', action: 'guild_create', name: 'Night Shift' });
  assert.equal(create.status, 502);
});
