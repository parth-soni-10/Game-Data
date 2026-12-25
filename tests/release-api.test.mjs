// Tests for the public GET /api/release function.
// Run with: node --test tests/release-api.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { onRequest, resetReleaseCache } from '../web/functions/api/release.js';

const realFetch = globalThis.fetch;
const realNow = Date.now;

let calls;
let upstream;
let fail;

function reset() {
  calls = [];
  fail = null;
  upstream = {
    tag_name: 'v2.18.0-build.224',
    published_at: '2026-12-25T15:15:50Z',
    body: 'Automated Windows build from main. Code signature: unsigned.',
    assets: [{ name: 'gamehours-windows-x64.exe', size: 13181440 }],
    extra: 'not returned',
  };
}

async function fakeFetch(url, init = {}) {
  calls.push({ url: String(url), method: (init.method || 'GET').toUpperCase(), headers: new Headers(init.headers || {}) });
  if (fail) throw fail;
  if (upstream === 'bad-json') return new Response('not json', { status: 200 });
  return new Response(JSON.stringify(upstream), {
    status: 200,
    headers: { 'content-type': 'application/json' },
  });
}

function get(env = {}) {
  return onRequest({
    request: new Request('https://gamehours.pages.dev/api/release', { method: 'GET' }),
    env,
  });
}

beforeEach(() => {
  reset();
  resetReleaseCache();
  globalThis.fetch = fakeFetch;
  let now = 1_700_000_000_000;
  Date.now = () => now;
  globalThis.__advance = (ms) => {
    now += ms;
  };
});

afterEach(() => {
  globalThis.fetch = realFetch;
  Date.now = realNow;
  delete globalThis.__advance;
});

test('release returns the real GitHub fields from a server-side fetch with a ten minute cache', async () => {
  const res = await get();
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'public, max-age=600, stale-while-revalidate=900');
  assert.equal(res.headers.get('x-content-type-options'), 'nosniff');
  assert.equal(res.headers.get('x-release-cache'), null);
  const text = await res.text();
  assert.doesNotMatch(text, /assets|extra|not returned/);
  assert.deepEqual(JSON.parse(text), {
    ok: true,
    tag_name: 'v2.18.0-build.224',
    published_at: '2026-12-25T15:15:50Z',
    body: 'Automated Windows build from main. Code signature: unsigned.',
  });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, 'https://api.github.com/repos/parth-soni-10/Game-Data/releases/latest');
  assert.equal(calls[0].method, 'GET');
  assert.equal(calls[0].headers.get('accept'), 'application/vnd.github+json');
  assert.equal(calls[0].headers.get('authorization'), null);

  const second = await get();
  assert.equal(second.status, 200);
  assert.equal(second.headers.get('x-release-cache'), 'fresh');
  assert.deepEqual(await second.json(), {
    ok: true,
    tag_name: 'v2.18.0-build.224',
    published_at: '2026-12-25T15:15:50Z',
    body: 'Automated Windows build from main. Code signature: unsigned.',
  });
  assert.equal(calls.length, 1, 'a fresh cached answer does not call GitHub again');
});

test('the cache refreshes after ten minutes and sends an optional server token only when set', async () => {
  await get({ GITHUB_TOKEN: 'server-token' });
  assert.equal(calls[0].headers.get('authorization'), 'Bearer server-token');
  upstream = { ...upstream, tag_name: 'v2.18.1-build.225' };
  globalThis.__advance(10 * 60 * 1000);
  const res = await get();
  assert.equal(res.status, 200);
  assert.equal((await res.json()).tag_name, 'v2.18.1-build.225');
  assert.equal(calls.length, 2);
});

test('a failing upstream keeps the last good cached answer as stale', async () => {
  await get();
  globalThis.__advance(11 * 60 * 1000);
  fail = new Error('network down');
  const stale = await get();
  assert.equal(stale.status, 200);
  assert.equal(stale.headers.get('x-release-cache'), 'stale');
  assert.equal((await stale.json()).tag_name, 'v2.18.0-build.224');
  assert.equal(calls.length, 2, 'the failing call was attempted before falling back');
});

test('a failing upstream with no cached answer returns 502 and is not cached', async () => {
  fail = new Error('network down');
  const res = await get();
  assert.equal(res.status, 502);
  assert.deepEqual(await res.json(), { error: 'unavailable' });
  fail = null;
  const next = await get();
  assert.equal(next.status, 200);
  assert.equal((await next.json()).tag_name, 'v2.18.0-build.224');
});

test('a bad upstream shape is treated as a failure and never cached', async () => {
  upstream = { message: 'API rate limit exceeded' };
  const res = await get();
  assert.equal(res.status, 502);
  assert.deepEqual(await res.json(), { error: 'unavailable' });
  upstream = 'bad-json';
  assert.equal((await get()).status, 502);
  upstream = { tag_name: 'v2.18.0-build.224', published_at: 'not a date' };
  assert.equal((await get()).status, 502);
  upstream = { tag_name: 'v2.18.0-build.224', published_at: '2026-12-25T15:15:50Z', body: 42 };
  const good = await get();
  assert.equal(good.status, 200);
  assert.deepEqual(await good.json(), { ok: true, tag_name: 'v2.18.0-build.224', published_at: '2026-12-25T15:15:50Z', body: '' });
});

test('the endpoint rejects writes and never calls GitHub for them', async () => {
  const res = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/release', { method: 'POST' }),
    env: {},
  });
  assert.equal(res.status, 405);
  assert.equal(res.headers.get('allow'), 'GET');
  assert.equal(calls.length, 0);
});
