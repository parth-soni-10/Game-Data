// Tests for the week/month leaderboard filter: API calls and SQL rules.
// Run with: node --test tests/leaderboard-periods.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { onRequest } from '../web/functions/api/leaderboard.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;
let calls;

function fakeFetch(url, init = {}) {
  const target = new URL(url);
  calls.push({ path: target.pathname, body: init.body ? JSON.parse(init.body) : null });
  const match = target.pathname.match(/^\/rest\/v1\/rpc\/(public_leaderboard_(?:games|players)(?:_period)?)$/);
  if (!match) return new Response('{}', { status: 404 });
  const rows = match[1].endsWith('_period')
    ? [{ rank_no: 1, name: 'Hades II', username: 'Parth_7', seconds: 1200 }]
    : [{ rank_no: 1, name: 'Hades II', username: 'Parth_7', seconds: 7200 }];
  return new Response(JSON.stringify(rows), { status: 200, headers: { 'content-type': 'application/json' } });
}

function get(query = '') {
  return onRequest({
    request: new Request(`https://gamehours.pages.dev/api/leaderboard${query}`, { method: 'GET' }),
    env: ENV,
  });
}

beforeEach(() => { calls = []; globalThis.fetch = fakeFetch; });
afterEach(() => { globalThis.fetch = realFetch; });

test('the default request stays all time and calls the old all-time functions', async () => {
  const data = await (await get()).json();
  assert.equal(data.range, 'all');
  assert.equal(data.rangeLabel, 'All time');
  assert.deepEqual(calls.map((c) => c.path).sort(), ['/rest/v1/rpc/public_leaderboard_games', '/rest/v1/rpc/public_leaderboard_players']);
  assert.ok(calls.every((c) => c.body.p_limit === 50 && !('p_period' in c.body)));
});

test('week and month call the period functions with a real window argument', async () => {
  for (const [period, label] of [['week', 'This week'], ['month', 'This month']]) {
    calls = [];
    const data = await (await get(`?period=${period}`)).json();
    assert.equal(data.ok, true);
    assert.equal(data.range, period);
    assert.equal(data.rangeLabel, label);
    assert.deepEqual(data.games, [{ rank: 1, name: 'Hades II', seconds: 1200 }]);
    assert.deepEqual(calls.map((c) => c.path).sort(), ['/rest/v1/rpc/public_leaderboard_games_period', '/rest/v1/rpc/public_leaderboard_players_period']);
    assert.ok(calls.every((c) => c.body.p_limit === 50 && c.body.p_period === period));
  }
});

test('all is accepted, an unknown period is rejected before reaching the database', async () => {
  const all = await (await get('?period=all')).json();
  assert.equal(all.range, 'all');
  calls = [];
  const bad = await get('?period=year');
  assert.equal(bad.status, 400);
  assert.deepEqual(await bad.json(), { error: 'bad_request' });
  assert.equal(calls.length, 0);
});

test('the period SQL filters opted-in sessions by a real date window and clamps rows', () => {
  const sql = readFileSync(new URL('../web/supabase/leaderboard-periods.sql', import.meta.url), 'utf8');
  const lower = sql.toLowerCase();
  assert.equal((lower.match(/security definer/g) || []).length, 2);
  assert.equal((lower.match(/where p\.leaderboard_opt_in = true/g) || []).length, 2);
  assert.equal((lower.match(/when 'week' then now\(\) - interval '7 days'/g) || []).length, 2);
  assert.equal((lower.match(/when 'month' then now\(\) - interval '30 days'/g) || []).length, 2);
  assert.equal((lower.match(/limit greatest\(1, least\(coalesce\(p_limit, 50\), 100\)\)/g) || []).length, 2);
  assert.match(lower, /returns table \(rank_no bigint, username text, seconds bigint\)/);
  assert.match(lower, /returns table \(rank_no bigint, name text, seconds bigint\)/);
  assert.match(lower, /grant execute on function gamehours\.public_leaderboard_players_period\(integer, text\) to anon, service_role;/);
  assert.match(lower, /grant execute on function gamehours\.public_leaderboard_games_period\(integer, text\) to anon, service_role;/);
  assert.doesNotMatch(lower, /key_hash|select \*|insert |update |delete /i);
});

test('week and month fall back to public tables when the period functions are missing', async () => {
  const seen = [];
  globalThis.fetch = async (url) => {
    const target = new URL(url);
    seen.push({ path: target.pathname, search: target.search });
    if (target.pathname.endsWith('_period')) return new Response(JSON.stringify({ message: 'not found' }), { status: 404 });
    if (target.pathname === '/rest/v1/profiles') {
      assert.match(target.search, /leaderboard_opt_in=eq\.true/);
      return Response.json([
        { id: 'a1', username: 'Alice' },
        { id: 'b2', username: '   ' },
        { id: 'c3', username: null },
        { id: 'd4', username: 'Dana' },
      ]);
    }
    if (target.pathname === '/rest/v1/sessions') {
      return Response.json([
        { profile_id: 'a1', game_id: 'g1', seconds: 600 },
        { profile_id: 'a1', game_id: 'g2', seconds: 300 },
        { profile_id: 'b2', game_id: 'g3', seconds: 900 },
        { profile_id: 'd4', game_id: 'g4', seconds: 0 },
      ]);
    }
    if (target.pathname === '/rest/v1/games') {
      return Response.json([
        { id: 'g1', profile_id: 'a1', name: 'Hades II' },
        { id: 'g2', profile_id: 'a1', name: ' Hades II ' },
        { id: 'g3', profile_id: 'b2', name: 'Celeste' },
        { id: 'g4', profile_id: 'd4', name: 'Zero' },
      ]);
    }
    throw new Error(`unexpected ${target.pathname}`);
  };
  for (const [period, label, days] of [['week', 'This week', 7], ['month', 'This month', 30]]) {
    seen.length = 0;
    const res = await get(`?period=${period}`);
    assert.equal(res.status, 200);
    const data = await res.json();
    assert.equal(data.ok, true);
    assert.equal(data.range, period);
    assert.equal(data.rangeLabel, label);
    assert.deepEqual(data.players, [
      { rank: 1, username: 'Alice', seconds: 900 },
      { rank: 2, username: 'Player-b2', seconds: 900 },
    ]);
    assert.deepEqual(data.games, [
      { rank: 1, name: 'Celeste', seconds: 900 },
      { rank: 2, name: 'Hades II', seconds: 900 },
    ]);
    assert.doesNotMatch(JSON.stringify(data), /profile_id|game_id|key_hash|"id"|test-key/);
    assert.equal(seen.filter((call) => call.path.endsWith('_period')).length, 2, 'the SQL functions are tried first');
    const sessionCall = seen.find((call) => call.path === '/rest/v1/sessions');
    assert.ok(sessionCall, 'fallback reads sessions');
    const cutoff = new URLSearchParams(sessionCall.search).get('started_at');
    assert.match(cutoff, /^gte\./);
    const delta = Date.now() - Date.parse(cutoff.slice(4));
    assert.ok(Math.abs(delta - days * 86400000) < 5000, `${period} cutoff uses ${days} days`);
  }
});

test('the period fallback still returns 502 when its table reads fail', async () => {
  globalThis.fetch = async (url) => {
    const target = new URL(url);
    if (target.pathname.endsWith('_period')) return new Response('{}', { status: 404 });
    return new Response('{}', { status: 500 });
  };
  const res = await get('?period=week');
  assert.equal(res.status, 502);
  assert.deepEqual(await res.json(), { error: 'unavailable' });
});
