// Tests for the public GET /api/stats function.
// Run with: node --test tests/stats-api.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { onRequest, resetStatsCache } from '../web/functions/api/stats.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;

let calls;
let rows;
let failRpc;

function reset() {
  calls = [];
  failRpc = false;
  rows = [{ active_this_week: 19, total_accounts: 23, username: 'leak', profile_id: 'p1' }];
}

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const headers = new Headers(init.headers || {});
  calls.push({
    method: (init.method || 'GET').toUpperCase(),
    path: target.pathname,
    body: init.body ? JSON.parse(init.body) : null,
    headers,
  });
  assert.equal(headers.get('apikey'), ENV.SUPABASE_SERVICE_KEY);
  assert.equal(headers.get('authorization'), `Bearer ${ENV.SUPABASE_SERVICE_KEY}`);
  assert.equal(headers.get('accept-profile'), 'gamehours');
  assert.equal(headers.get('content-profile'), 'gamehours');
  if (failRpc) return new Response(JSON.stringify({ message: 'boom' }), { status: 500 });
  if (target.pathname !== '/rest/v1/rpc/public_activity_counts') {
    return new Response(JSON.stringify({ message: 'unexpected path' }), { status: 404 });
  }
  return new Response(JSON.stringify(rows), {
    status: 200,
    headers: { 'content-type': 'application/json' },
  });
}

function get() {
  return onRequest({
    request: new Request('https://gamehours.pages.dev/api/stats', { method: 'GET' }),
    env: ENV,
  });
}

beforeEach(() => {
  reset();
  resetStatsCache();
  globalThis.fetch = fakeFetch;
});

afterEach(() => {
  globalThis.fetch = realFetch;
});

test('stats returns only the two real counts and keeps them in a short server cache', async () => {
  const res = await get();
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'public, max-age=180');
  assert.equal(res.headers.get('x-content-type-options'), 'nosniff');
  const text = await res.text();
  assert.doesNotMatch(text, /username|profile_id|leak/i);
  assert.deepEqual(JSON.parse(text), { ok: true, activeThisWeek: 19, totalAccounts: 23 });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].method, 'POST');
  assert.equal(calls[0].path, '/rest/v1/rpc/public_activity_counts');
  assert.deepEqual(calls[0].body, {});

  const second = await get();
  assert.equal(second.status, 200);
  assert.deepEqual(await second.json(), { ok: true, activeThisWeek: 19, totalAccounts: 23 });
  assert.equal(calls.length, 1, 'the second visitor is served from the short cache');
});

test('a failed count returns no numbers and is not cached', async () => {
  failRpc = true;
  const failed = await get();
  assert.equal(failed.status, 502);
  const failedText = await failed.text();
  assert.deepEqual(JSON.parse(failedText), { error: 'unavailable' });
  assert.doesNotMatch(failedText, /activeThisWeek|totalAccounts|19|23/);

  failRpc = false;
  rows = [{ active_this_week: 19, total_accounts: 23 }];
  const good = await get();
  assert.equal(good.status, 200);
  assert.deepEqual(await good.json(), { ok: true, activeThisWeek: 19, totalAccounts: 23 });
  assert.equal(calls.length, 2, 'the failed request was not cached');
});

test('a bad database shape returns an error instead of a made-up number', async () => {
  for (const bad of [[], [{ active_this_week: 'x', total_accounts: 23 }], [{ active_this_week: -1, total_accounts: 23 }], [{ active_this_week: 19 }]]) {
    reset();
    resetStatsCache();
    rows = bad;
    const res = await get();
    assert.equal(res.status, 502, JSON.stringify(bad));
    assert.deepEqual(await res.json(), { error: 'unavailable' });
  }
});

test('the stats endpoint rejects writes and missing env', async () => {
  const post = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/stats', { method: 'POST' }),
    env: ENV,
  });
  assert.equal(post.status, 405);
  assert.equal(post.headers.get('allow'), 'GET');
  assert.equal(calls.length, 0);

  const noEnv = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/stats', { method: 'GET' }),
    env: {},
  });
  assert.equal(noEnv.status, 503);
});
