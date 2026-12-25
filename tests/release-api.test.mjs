// Tests for the public GET /api/release function.
// Run with: node --test tests/release-api.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { onRequest, parseReleaseFeed, resetReleaseCache } from '../web/functions/api/release.js';

const realFetch = globalThis.fetch;
const realNow = Date.now;

let calls;
let tag;
let date;
let body;
let fail;

function feed() {
  return `<?xml version="1.0" encoding="UTF-8"?>
<feed xmlns="http://www.w3.org/2005/Atom">
  <title>Release notes from Game-Data</title>
  <entry>
    <id>tag:github.com,2008:Repository/1/${tag}</id>
    <updated>${date}</updated>
    <link rel="alternate" type="text/html" href="https://github.com/parth-soni-10/Game-Data/releases/tag/${tag}"/>
    <title>Game Hours ${tag}</title>
    <content type="html">${body}</content>
  </entry>
  <entry>
    <id>tag:github.com,2008:Repository/1/v2.17.0-build.220</id>
    <updated>2026-12-25T13:59:31Z</updated>
    <link rel="alternate" type="text/html" href="https://github.com/parth-soni-10/Game-Data/releases/tag/v2.17.0-build.220"/>
    <title>Game Hours v2.17.0-build.220</title>
    <content type="html">Older release.</content>
  </entry>
</feed>`;
}

function reset() {
  calls = [];
  fail = null;
  tag = 'v2.18.0-build.224';
  date = '2026-12-25T15:15:50Z';
  body = '&lt;p&gt;Automated Windows build from main. Code signature: unsigned.&lt;/p&gt;';
}

async function fakeFetch(url, init = {}) {
  calls.push({ url: String(url), method: (init.method || 'GET').toUpperCase(), headers: new Headers(init.headers || {}) });
  if (fail) throw fail;
  if (tag === 'bad-xml') return new Response('<html>rate limited</html>', { status: 200 });
  return new Response(feed(), {
    status: 200,
    headers: { 'content-type': 'application/atom+xml; charset=utf-8' },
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

test('release returns the real tag, date and notes from the server-side GitHub feed with a ten minute cache', async () => {
  const res = await get();
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'public, max-age=600, stale-while-revalidate=900');
  assert.equal(res.headers.get('x-content-type-options'), 'nosniff');
  assert.equal(res.headers.get('x-release-cache'), null);
  const data = await res.json();
  assert.deepEqual(Object.keys(data), ['ok', 'tag_name', 'published_at', 'body']);
  assert.equal(data.ok, true);
  assert.equal(data.tag_name, 'v2.18.0-build.224');
  assert.equal(data.published_at, '2026-12-25T15:15:50Z');
  assert.match(data.body, /Code signature: unsigned/);
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, 'https://github.com/parth-soni-10/Game-Data/releases.atom');
  assert.equal(calls[0].method, 'GET');
  assert.match(calls[0].headers.get('accept'), /application\/atom\+xml/);
  assert.equal(calls[0].url.includes('api.github.com'), false, 'the rate-limited REST API is not used');

  const second = await get();
  assert.equal(second.status, 200);
  assert.equal(second.headers.get('x-release-cache'), 'fresh');
  assert.deepEqual(await second.json(), data);
  assert.equal(calls.length, 1, 'a fresh cached answer does not call GitHub again');
});

test('the cache refreshes after ten minutes and takes the newest entry only', async () => {
  await get();
  tag = 'v2.18.1-build.225';
  date = '2026-12-26T10:00:00Z';
  globalThis.__advance(10 * 60 * 1000);
  const res = await get();
  assert.equal(res.status, 200);
  assert.equal((await res.json()).tag_name, 'v2.18.1-build.225');
  assert.equal(calls.length, 2);
  assert.equal(parseReleaseFeed(feed()).tag_name, 'v2.18.1-build.225');
});

test('the feed parser decodes the tag and notes and rejects a missing or bad date', () => {
  const data = parseReleaseFeed(feed());
  assert.equal(data.tag_name, 'v2.18.0-build.224');
  assert.equal(data.published_at, '2026-12-25T15:15:50Z');
  assert.match(data.body, /^<p>Automated Windows build/);
  assert.equal(parseReleaseFeed('<html>rate limited</html>'), null);
  assert.equal(parseReleaseFeed(feed().replace(date, 'not a date')), null);
  assert.equal(parseReleaseFeed(feed().replace('/releases/tag/v2.18.0-build.224', '/releases')), null);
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
  tag = 'bad-xml';
  const res = await get();
  assert.equal(res.status, 502);
  assert.deepEqual(await res.json(), { error: 'unavailable' });
  tag = 'v2.18.0-build.224';
  date = 'not a date';
  assert.equal((await get()).status, 502);
  date = '2026-12-25T15:15:50Z';
  body = '';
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
