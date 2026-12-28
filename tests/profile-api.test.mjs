// Tests for the public GET /api/profile function.
// Run with: node --test tests/profile-api.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { onRequest } from '../web/functions/api/profile.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;

let calls;
let rows;
let profileRows;
let sessionRows;
let failRpc;

function reset() {
  calls = [];
  failRpc = false;
  profileRows = [];
  sessionRows = [];
  rows = [
    {
      display_name: 'Parth_7',
      total_seconds: 9000,
      session_count: 12,
      top_games: [
        { name: 'Hades II', seconds: 7200, key_hash: 'leak' },
        { name: '', seconds: 60 },
        { name: 'Zero', seconds: 0 },
      ],
      recent_activity: [
        { game: 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 600, id: 'leak' },
        { game: '', startedAt: '2026-12-20T10:00:00Z', seconds: 60 },
      ],
      play_days: [
        { date: '2026-12-20', seconds: 600, key_hash: 'leak' },
        { date: 'not-a-date', seconds: 60 },
        { date: '2026-12-19', seconds: 0 },
      ],
      key_hash: 'leak',
      id: 'p1',
    },
  ];
}

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const headers = new Headers(init.headers || {});
  calls.push({
    method: (init.method || 'GET').toUpperCase(),
    path: target.pathname,
    query: target.search,
    body: init.body ? JSON.parse(init.body) : null,
    headers,
  });
  assert.equal(headers.get('apikey'), ENV.SUPABASE_SERVICE_KEY);
  assert.equal(headers.get('authorization'), `Bearer ${ENV.SUPABASE_SERVICE_KEY}`);
  assert.equal(headers.get('accept-profile'), 'gamehours');
  assert.equal(headers.get('content-profile'), 'gamehours');
  if (failRpc) return new Response(JSON.stringify({ message: 'boom' }), { status: 500 });
  if (target.pathname === '/rest/v1/profiles') {
    return new Response(JSON.stringify(profileRows), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    });
  }
  if (target.pathname === '/rest/v1/sessions') {
    const offset = Number(target.searchParams.get('offset') || 0);
    return new Response(JSON.stringify(sessionRows.slice(offset, offset + 1000)), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    });
  }
  if (target.pathname !== '/rest/v1/rpc/public_player_profile') {
    return new Response(JSON.stringify({ message: 'unexpected path' }), { status: 404 });
  }
  return new Response(JSON.stringify(rows), {
    status: 200,
    headers: { 'content-type': 'application/json' },
  });
}

function get(name) {
  const query = name === undefined ? '' : `?name=${encodeURIComponent(name)}`;
  return onRequest({
    request: new Request(`https://gamehours.pages.dev/api/profile${query}`, { method: 'GET' }),
    env: ENV,
  });
}

beforeEach(() => {
  reset();
  globalThis.fetch = fakeFetch;
});

afterEach(() => {
  globalThis.fetch = realFetch;
});

test('a public profile returns that player real metrics and leaks nothing extra', async () => {
  const res = await get('Parth_7');
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'no-store');
  assert.equal(res.headers.get('x-content-type-options'), 'nosniff');
  const text = await res.text();
  assert.doesNotMatch(text, /key_hash|profile_id|leak|"id"/i);
  const data = JSON.parse(text);
  assert.equal(data.ok, true);
  assert.equal(data.public, true);
  assert.deepEqual(data.profile, {
    displayName: 'Parth_7',
    totalSeconds: 9000,
    sessionCount: 12,
    topGames: [{ name: 'Hades II', seconds: 7200 }],
    recentActivity: [{ game: 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 600 }],
    playDays: [{ date: '2026-12-20', seconds: 600 }],
    weekSeconds: 0,
  });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].method, 'POST');
  assert.equal(calls[0].path, '/rest/v1/rpc/public_player_profile');
  assert.deepEqual(calls[0].body, { p_name: 'Parth_7' });
});

test('an old profile function without play_days still builds real day totals from the sessions', async () => {
  delete rows[0].play_days;
  rows[0].total_seconds = 5400;
  rows[0].session_count = 3;
  profileRows = [{ id: '7f00aa00-1111-4222-8333-444444444444' }];
  sessionRows = [
    { id: 's1', started_at: '2026-12-23T15:09:18+00:00', seconds: 3600 },
    { id: 's2', started_at: '2026-12-24T00:30:00+00:00', seconds: 1200 },
    { id: 's3', started_at: '2026-12-22T10:00:00+00:00', seconds: 600 },
    { id: 's4', started_at: '2026-12-21T10:00:00+00:00', seconds: 0 },
  ];
  const res = await get('Parth_7');
  assert.equal(res.status, 200);
  const text = await res.text();
  assert.doesNotMatch(text, /7f00aa00|profile_id|key_hash|leak/i);
  const data = JSON.parse(text);
  assert.deepEqual(data.profile.playDays, [
    { date: '2026-12-22', seconds: 600 },
    { date: '2026-12-23', seconds: 3600 },
    { date: '2026-12-24', seconds: 1200 },
  ]);
  assert.equal(
    data.profile.playDays.reduce((sum, day) => sum + day.seconds, 0),
    data.profile.totalSeconds,
    'day totals add up to the same play time the profile shows',
  );
  assert.equal(data.profile.sessionCount, 3);
  assert.equal(calls.length, 3);
  assert.equal(calls[0].path, '/rest/v1/rpc/public_player_profile');
  assert.equal(calls[1].path, '/rest/v1/profiles');
  assert.equal(calls[1].method, 'GET');
  assert.match(calls[1].query, /leaderboard_opt_in=eq\.true/);
  assert.match(calls[1].query, /username_key=eq\.parth_7/);
  assert.equal(calls[2].path, '/rest/v1/sessions');
  assert.equal(calls[2].method, 'GET');
  assert.match(calls[2].query, /profile_id=eq\.7f00aa00-1111-4222-8333-444444444444/);
  assert.match(calls[2].query, /seconds=gt\.0/);
  assert.match(calls[2].query, /started_at=gte\./);
});

test('a neutral Player-xxxxxx profile resolves its public row for the day fallback', async () => {
  delete rows[0].play_days;
  rows[0].display_name = 'Player-7f00aa';
  rows[0].total_seconds = 3600;
  rows[0].session_count = 1;
  profileRows = [
    { id: '00000000-0000-4000-8000-000000000000' },
    { id: '7f00aa00-1111-4222-8333-444444444444' },
  ];
  sessionRows = [{ id: 's1', started_at: '2026-12-23T15:09:18+00:00', seconds: 3600 }];
  const data = await (await get('Player-7f00aa')).json();
  assert.deepEqual(data.profile.playDays, [{ date: '2026-12-23', seconds: 3600 }]);
  assert.match(calls[1].query, /leaderboard_opt_in=eq\.true/);
  assert.match(calls[1].query, /username=is\.null/);
  assert.match(calls[2].query, /profile_id=eq\.7f00aa00-1111-4222-8333-444444444444/);
});

test('a private or unknown profile returns no stats, even on a direct request', async () => {
  rows = [];
  for (const name of ['Private_Name', 'Player-4ee7ee', 'nobody']) {
    const res = await get(name);
    assert.equal(res.status, 200);
    const text = await res.text();
    assert.deepEqual(JSON.parse(text), { ok: true, public: false });
    assert.doesNotMatch(text, /hades|seconds|session|game/i);
  }
  assert.equal(calls.length, 3);
  assert.deepEqual(calls.map((call) => call.body.p_name), ['Private_Name', 'Player-4ee7ee', 'nobody']);
});

test('a malformed database row is treated as private and never shown as stats', async () => {
  rows = [{ display_name: '   ', total_seconds: 500, session_count: 1, top_games: [], recent_activity: [], play_days: [] }];
  const data = await (await get('Parth_7')).json();
  assert.deepEqual(data, { ok: true, public: false });
});

test('the endpoint rejects writes, bad names, missing env and database errors', async () => {
  const post = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/profile?name=Parth_7', { method: 'POST' }),
    env: ENV,
  });
  assert.equal(post.status, 405);
  assert.equal(post.headers.get('allow'), 'GET');
  assert.equal(calls.length, 0, 'a write never reaches the database');

  assert.equal((await get('')).status, 400);
  assert.equal((await get('   ')).status, 400);
  assert.equal((await get('a'.repeat(61))).status, 400);
  assert.equal(calls.length, 0, 'bad names never reach the database');

  const noEnv = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/profile?name=Parth_7', { method: 'GET' }),
    env: {},
  });
  assert.equal(noEnv.status, 503);

  failRpc = true;
  const failed = await get('Parth_7');
  assert.equal(failed.status, 502);
  assert.deepEqual(await failed.json(), { error: 'unavailable' });
});
