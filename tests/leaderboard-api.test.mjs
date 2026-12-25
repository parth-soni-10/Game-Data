// Tests for the public GET /api/leaderboard function.
// Run with: node --test tests/leaderboard-api.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { onRequest } from '../web/functions/api/leaderboard.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;

let calls;
let rpcRows;
let failRpc;

function reset() {
  calls = [];
  failRpc = false;
  rpcRows = {
    public_leaderboard_games: [
      { rank_no: 1, name: 'Hades II', seconds: 7200, key_hash: 'leak', profile_id: 'p1' },
      { rank_no: 2, name: 'Celeste', seconds: 3600 },
    ],
    public_leaderboard_players: [
      { rank_no: 1, username: 'Parth_7', seconds: 9000, key_hash: 'leak', id: 'p1' },
      { rank_no: 2, username: 'Player-4ee7ee', seconds: 3600 },
    ],
    public_search_players: [
      { rank_no: 1, username: 'Parth_7', seconds: 9000, key_hash: 'leak', id: 'p1' },
      { rank_no: 3, username: 'Player-4ee7ee', seconds: 3600 },
    ],
  };
}

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const headers = new Headers(init.headers || {});
  calls.push({
    method: (init.method || 'GET').toUpperCase(),
    path: target.pathname,
    headers,
    body: init.body ? JSON.parse(init.body) : null,
  });
  assert.equal(headers.get('apikey'), ENV.SUPABASE_SERVICE_KEY);
  assert.equal(headers.get('authorization'), `Bearer ${ENV.SUPABASE_SERVICE_KEY}`);
  assert.equal(headers.get('accept-profile'), 'gamehours');
  assert.equal(headers.get('content-profile'), 'gamehours');
  if (failRpc) return new Response(JSON.stringify({ message: 'boom' }), { status: 500 });
  const match = target.pathname.match(/^\/rest\/v1\/rpc\/(public_leaderboard_(?:games|players)(?:_period)?|public_search_players)$/);
  if (!match) return new Response(JSON.stringify({ message: 'unexpected path' }), { status: 404 });
  return new Response(JSON.stringify(rpcRows[match[1]]), {
    status: 200,
    headers: { 'content-type': 'application/json' },
  });
}

function get() {
  return onRequest({
    request: new Request('https://gamehours.pages.dev/api/leaderboard', { method: 'GET' }),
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

test('the public leaderboard reads the two RPCs with a 50 row limit and leaks nothing extra', async () => {
  const res = await get();
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'no-store');
  assert.equal(res.headers.get('x-content-type-options'), 'nosniff');
  const text = await res.text();
  assert.doesNotMatch(text, /key_hash|profile_id|leak/i);
  const data = JSON.parse(text);
  assert.equal(data.ok, true);
  assert.equal(data.range, 'all');
  assert.equal(data.rangeLabel, 'All time');
  assert.equal(data.limit, 50);
  assert.deepEqual(data.games, [
    { rank: 1, name: 'Hades II', seconds: 7200 },
    { rank: 2, name: 'Celeste', seconds: 3600 },
  ]);
  assert.deepEqual(data.players, [
    { rank: 1, username: 'Parth_7', seconds: 9000 },
    { rank: 2, username: 'Player-4ee7ee', seconds: 3600 },
  ]);
  assert.equal(calls.length, 2);
  for (const call of calls) {
    assert.equal(call.method, 'POST', 'RPCs are read through POST with a limit argument');
    assert.deepEqual(call.body, { p_limit: 50 });
    assert.match(call.path, /^\/rest\/v1\/rpc\/public_leaderboard_(games|players)$/);
  }
});

test('Top games hides known non-game apps and keeps unusual real game names', async () => {
  rpcRows.public_leaderboard_games = [
    { rank_no: 1, name: 'Counter-Strike 2', seconds: 81108 },
    { rank_no: 2, name: 'VODKA', seconds: 63011 },
    { rank_no: 3, name: 'Days Gone', seconds: 10372 },
    { rank_no: 4, name: 'Spotifast', seconds: 7414 },
    { rank_no: 5, name: 'Modern-warfare 4', seconds: 7140 },
    { rank_no: 6, name: 'F1® 25', seconds: 5445 },
    { rank_no: 7, name: 'Parsec', seconds: 3953 },
    { rank_no: 8, name: 'Windscribe', seconds: 2338 },
    { rank_no: 9, name: 'MSPCManager', seconds: 1422 },
    { rank_no: 10, name: 'Euro Truck Simulator 2 Latest', seconds: 491 },
    { rank_no: 11, name: 'MSPCManager', seconds: 900 },
    { rank_no: 12, name: '  windscribe  ', seconds: 800 },
    { rank_no: 13, name: 'Parsec', seconds: 0 },
  ];
  const data = await (await get()).json();
  assert.deepEqual(data.games.map((game) => game.name), [
    'Counter-Strike 2',
    'Days Gone',
    'Modern-warfare 4',
    'F1® 25',
    'Euro Truck Simulator 2 Latest',
  ]);
  assert.deepEqual(data.games.map((game) => game.rank), [1, 2, 3, 4, 5], 'ranks stay continuous after filtering');
  assert.equal(data.games.some((game) => /vodka|spotifast|parsec|windscribe|mspcmanager/i.test(game.name)), false);
  assert.equal(data.games.some((game) => game.name === 'Euro Truck Simulator 2 Latest'), true, 'an unusual real game name is kept');
  assert.equal(data.players.length, 2, 'the players list is unchanged');
});

test('the period leaderboard uses the same non-game filter', async () => {
  rpcRows.public_leaderboard_games_period = [
    { rank_no: 1, name: 'Counter-Strike 2', seconds: 73546 },
    { rank_no: 2, name: 'VODKA', seconds: 63011 },
    { rank_no: 3, name: 'Parsec', seconds: 3953 },
    { rank_no: 4, name: 'MSPCManager', seconds: 1422 },
    { rank_no: 5, name: 'Deadlock', seconds: 1229 },
  ];
  rpcRows.public_leaderboard_players_period = rpcRows.public_leaderboard_players;
  const res = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/leaderboard?period=week', { method: 'GET' }),
    env: ENV,
  });
  assert.equal(res.status, 200);
  const data = await res.json();
  assert.equal(data.range, 'week');
  assert.deepEqual(data.games, [
    { rank: 1, name: 'Counter-Strike 2', seconds: 73546 },
    { rank: 2, name: 'Deadlock', seconds: 1229 },
  ]);
});

test('the API caps the lists at 50 rows and drops empty or zero-second rows', async () => {
  rpcRows.public_leaderboard_games = Array.from({ length: 120 }, (_, index) => ({
    rank_no: index + 1,
    name: `Game ${index + 1}`,
    seconds: (index + 1) * 60,
  }));
  rpcRows.public_leaderboard_games.push({ rank_no: 121, name: '', seconds: 100 });
  rpcRows.public_leaderboard_games.push({ rank_no: 122, name: 'Zero', seconds: 0 });
  rpcRows.public_leaderboard_players = Array.from({ length: 70 }, (_, index) => ({
    rank_no: index + 1,
    username: `Player_${index + 1}`,
    seconds: 3000 - index,
  }));
  const data = await (await get()).json();
  assert.equal(data.games.length, 50);
  assert.equal(data.games[0].name, 'Game 1');
  assert.equal(data.games.at(-1).name, 'Game 50');
  assert.equal(data.players.length, 50);
  assert.equal(data.players[0].username, 'Player_1');
});

test('the public endpoint rejects writes and handles missing env or a database error', async () => {
  const post = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/leaderboard', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ name: 'hack' }),
    }),
    env: ENV,
  });
  assert.equal(post.status, 405);
  assert.equal(post.headers.get('allow'), 'GET');
  assert.equal(calls.length, 0, 'a write never reaches the database');

  const noEnv = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/leaderboard', { method: 'GET' }),
    env: {},
  });
  assert.equal(noEnv.status, 503);

  failRpc = true;
  const failed = await get();
  assert.equal(failed.status, 502);
  assert.deepEqual(await failed.json(), { error: 'unavailable' });
});

function search(q) {
  return onRequest({
    request: new Request(`https://gamehours.pages.dev/api/leaderboard?q=${encodeURIComponent(q)}`, { method: 'GET' }),
    env: ENV,
  });
}

test('player search finds public players and returns only name, rank and total seconds', async () => {
  const res = await search('par');
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'no-store');
  const text = await res.text();
  assert.doesNotMatch(text, /key_hash|profile_id|leak/i);
  assert.deepEqual(JSON.parse(text), {
    ok: true,
    query: 'par',
    matches: [
      { rank: 1, username: 'Parth_7', seconds: 9000 },
      { rank: 3, username: 'Player-4ee7ee', seconds: 3600 },
    ],
  });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].method, 'POST');
  assert.equal(calls[0].path, '/rest/v1/rpc/public_search_players');
  assert.deepEqual(calls[0].body, { p_query: 'par', p_limit: 10 });
});

test('player search handles an empty query, caps matches and drops bad rows', async () => {
  for (const empty of ['', '   ']) {
    const data = await (await search(empty)).json();
    assert.deepEqual(data, { ok: true, query: '', matches: [] });
  }
  assert.equal(calls.length, 0, 'an empty search never reaches the database');

  rpcRows.public_search_players = [
    ...Array.from({ length: 20 }, (_, index) => ({
      rank_no: index + 1,
      username: `Player_${index + 1}`,
      seconds: 9000 - index,
    })),
    { rank_no: 21, username: '   ', seconds: 100 },
    { rank_no: 22, username: 'Zero', seconds: 0 },
  ];
  const data = await (await search('Player')).json();
  assert.equal(data.matches.length, 10);
  assert.equal(data.matches[0].username, 'Player_1');
  assert.equal(data.matches.at(-1).username, 'Player_10');
  assert.ok(data.matches.every((row) => row.rank >= 1 && row.seconds > 0 && row.username));
});

test('player search rejects a long query and reports database errors', async () => {
  const long = await search('a'.repeat(61));
  assert.equal(long.status, 400);
  assert.deepEqual(await long.json(), { error: 'bad_request' });
  assert.equal(calls.length, 0);

  failRpc = true;
  const failed = await search('par');
  assert.equal(failed.status, 502);
  assert.deepEqual(await failed.json(), { error: 'unavailable' });
});
