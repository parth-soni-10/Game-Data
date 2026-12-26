// Tests for the public GET /api/release function.
// Run with: node --test tests/release-api.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { onRequest, parseReleaseFeed, parseReleasePage, resetReleaseCache } from '../web/functions/api/release.js';

const realFetch = globalThis.fetch;
const realNow = Date.now;

let calls;
let tag;
let date;
let body;
let fail;
let failFeed;
let failPage;
let failProxy;
let failBaked;
let bakedTag;
let bakedDate;
let bakedBody;
let failAlarm;
let errors;
const realConsoleError = console.error;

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

function pageHtml() {
  return `<!doctype html><html><head><title>Release Game Hours ${tag}</title></head><body>
  <relative-time datetime="${date}"></relative-time>
  <p>Automated Windows build from main. Code signature: unsigned.</p>
  </body></html>`;
}

function reset() {
  calls = [];
  fail = null;
  failFeed = false;
  failPage = false;
  failProxy = false;
  failBaked = false;
  bakedTag = '';
  bakedDate = '';
  bakedBody = '';
  failAlarm = false;
  tag = 'v2.18.0-build.224';
  date = '2026-12-25T15:15:50Z';
  body = '&lt;p&gt;Automated Windows build from main. Code signature: unsigned.&lt;/p&gt;';
}

async function fakeFetch(url, init = {}) {
  const target = String(url);
  calls.push({ url: target, method: (init.method || 'GET').toUpperCase(), headers: new Headers(init.headers || {}), body: init.body || '' });
  if (target.startsWith('https://hooks.test/')) {
    if (failAlarm) return new Response('', { status: 500 });
    return new Response(JSON.stringify({ ok: true }), { status: 200, headers: { 'content-type': 'application/json' } });
  }
  if (fail) throw fail;
  if (target.endsWith('/releases.atom')) {
    if (failFeed) throw new Error('feed down');
    if (tag === 'bad-xml') return new Response('<html>rate limited</html>', { status: 200 });
    return new Response(feed(), {
      status: 200,
      headers: { 'content-type': 'application/atom+xml; charset=utf-8' },
    });
  }
  if (target.startsWith('https://gamehours.pages.dev/release.json')) {
    if (failBaked || !bakedTag) return new Response('not found', { status: 404 });
    return new Response(JSON.stringify({ ok: true, tag_name: bakedTag, published_at: bakedDate, body: bakedBody }), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    });
  }
  if (target.startsWith('https://ungh.cc/')) {
    if (failProxy) throw new Error('proxy down');
    return new Response(JSON.stringify({
      releases: [
        { tag: 'v2.18.0-build.227', publishedAt: '2026-12-25T14:00:00Z', draft: false, prerelease: false, markdown: 'Old proxy cache.' },
        { tag: 'v2.18.0-build.999', publishedAt: '2026-12-26T10:00:00Z', draft: true, prerelease: false, markdown: 'Draft.' },
        { tag, publishedAt: date, draft: false, prerelease: false, markdown: 'Automated Windows build. Code signature: unsigned.' },
      ],
    }), {
      status: 200,
      headers: { 'content-type': 'application/json' },
    });
  }
  if (target.endsWith('/releases/latest')) {
    if (failPage) throw new Error('page down');
    return {
      ok: true,
      status: 200,
      url: `https://github.com/parth-soni-10/Game-Data/releases/tag/${tag}`,
      text: async () => pageHtml(),
    };
  }
  return new Response('unexpected', { status: 404 });
}

function get(env = {}) {
  return onRequest({
    request: new Request('https://gamehours.pages.dev/api/release', { method: 'GET' }),
    env,
  });
}

beforeEach(() => {
  reset();
  errors = [];
  console.error = (...args) => errors.push(args.join(' '));
  resetReleaseCache();
  globalThis.fetch = fakeFetch;
  let now = 1_700_000_000_000;
  Date.now = () => now;
  globalThis.__advance = (ms) => {
    now += ms;
  };
});

afterEach(() => {
  console.error = realConsoleError;
  globalThis.fetch = realFetch;
  Date.now = realNow;
  delete globalThis.__advance;
});

test('release reads the latest tag on every request with a no-store response', async () => {
  const res = await get();
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'no-store');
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

  tag = 'v2.19.0-build.249';
  date = '2026-12-26T17:00:00Z';
  const next = await get();
  assert.equal(next.status, 200);
  assert.equal(next.headers.get('cache-control'), 'no-store');
  assert.equal(next.headers.get('x-release-cache'), null);
  assert.equal((await next.json()).tag_name, 'v2.19.0-build.249');
  assert.equal(calls.length, 2, 'the next request reads GitHub again and serves the newer release');
});

test('a newer release is served immediately without waiting for an old cache window', async () => {
  await get();
  tag = 'v2.18.1-build.225';
  date = '2026-12-26T10:00:00Z';
  const res = await get();
  assert.equal(res.status, 200);
  assert.equal((await res.json()).tag_name, 'v2.18.1-build.225');
  assert.equal(calls.length, 2, 'no in-memory release cache hides the new tag');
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

test('a failing upstream keeps the last good answer as stale with no-store', async () => {
  await get();
  fail = new Error('network down');
  const stale = await get();
  assert.equal(stale.status, 200);
  assert.equal(stale.headers.get('cache-control'), 'no-store');
  assert.equal(stale.headers.get('x-release-cache'), 'stale');
  assert.equal(stale.headers.get('x-release-alarm'), 'logged');
  assert.equal((await stale.json()).tag_name, 'v2.18.0-build.224');
  assert.equal(calls.length, 5, 'feed, baked, page and proxy were attempted before falling back');
  assert.match(calls[1].url, /releases\.atom$/);
  assert.match(calls[2].url, /^https:\/\/gamehours\.pages\.dev\/release\.json\?cb=\d+$/);
  assert.match(calls[3].url, /github\.com\/parth-soni-10\/Game-Data\/releases\/latest$/);
  assert.match(calls[4].url, /ungh\.cc/);
  assert.ok(errors.some((line) => /ALARM: all release sources failed/.test(line)), 'the loud alarm is logged even with a stale cache');
});

test('when the feed fails the latest release page is used as a fallback', async () => {
  failFeed = true;
  const res = await get();
  assert.equal(res.status, 200);
  const data = await res.json();
  assert.deepEqual(data, {
    ok: true,
    tag_name: 'v2.18.0-build.224',
    published_at: '2026-12-25T15:15:50Z',
    body: 'Code signature: unsigned',
  });
  assert.equal(calls.length, 3);
  assert.match(calls[0].url, /releases\.atom$/);
  assert.match(calls[1].url, /^https:\/\/gamehours\.pages\.dev\/release\.json\?cb=\d+$/);
  assert.match(calls[2].url, /releases\/latest$/);
});

test('when the GitHub feed fails the baked release asset is used before the stale proxy', async () => {
  failFeed = true;
  bakedTag = 'v2.19.0-build.248';
  bakedDate = '2026-12-26T13:36:39Z';
  bakedBody = 'Automated Windows build. Code signature: unsigned.';
  const res = await get();
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'no-store');
  assert.equal(res.headers.get('x-release-cache'), null);
  const data = await res.json();
  assert.equal(data.tag_name, 'v2.19.0-build.248');
  assert.equal(data.published_at, '2026-12-26T13:36:39Z');
  assert.equal(calls.length, 2);
  assert.match(calls[0].url, /releases\.atom$/);
  assert.match(calls[1].url, /^https:\/\/gamehours\.pages\.dev\/release\.json\?cb=\d+$/);
  assert.equal(calls.some((call) => call.url.includes('ungh.cc')), false, 'the stale proxy is not used when the baked release exists');
});

test('when GitHub and the baked fallback fail the public release reader is the last try and picks the newest release', async () => {
  failFeed = true;
  failPage = true;
  failBaked = true;
  const res = await get();
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), {
    ok: true,
    tag_name: 'v2.18.0-build.224',
    published_at: '2026-12-25T15:15:50Z',
    body: 'Automated Windows build. Code signature: unsigned.',
  });
  assert.equal(calls.length, 4);
  assert.match(calls[3].url, /^https:\/\/ungh\.cc\/repos\/parth-soni-10\/Game-Data\/releases\?cb=\d+$/);
});

test('the release page parser reads the tag, date and signature and rejects bad input', () => {
  const data = parseReleasePage(pageHtml(), 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.18.0-build.224');
  assert.equal(data.tag_name, 'v2.18.0-build.224');
  assert.equal(data.published_at, '2026-12-25T15:15:50Z');
  assert.equal(data.body, 'Code signature: unsigned');
  assert.equal(parseReleasePage(pageHtml(), 'https://github.com/parth-soni-10/Game-Data/releases'), null);
  assert.equal(parseReleasePage('<html></html>', 'https://github.com/x/releases/tag/v1'), null);
});

test('all release sources failing with no cached answer returns a loud 502 alarm and is not cached', async () => {
  fail = new Error('network down');
  const res = await get();
  assert.equal(res.status, 502);
  assert.equal(res.headers.get('cache-control'), 'no-store');
  assert.deepEqual(await res.json(), { error: 'unavailable', alarm: true });
  assert.equal(res.headers.get('x-release-error'), 'feed: network down; baked: network down; page: network down; proxy: network down');
  assert.equal(res.headers.get('x-release-alarm'), 'logged');
  assert.ok(errors.some((line) => /\[api\/release\] ALARM: all release sources failed: feed: network down/.test(line)));
  fail = null;
  const next = await get();
  assert.equal(next.status, 200);
  assert.equal((await next.json()).tag_name, 'v2.18.0-build.224');
});

test('the alarm webhook is called when all release sources fail', async () => {
  failFeed = true;
  failPage = true;
  failProxy = true;
  const res = await get({ RELEASE_ALARM_WEBHOOK: 'https://hooks.test/release-alarm' });
  assert.equal(res.status, 502);
  assert.equal(res.headers.get('x-release-alarm'), 'sent');
  assert.deepEqual(await res.json(), { error: 'unavailable', alarm: true });
  assert.equal(calls.length, 5);
  const hook = calls[4];
  assert.equal(hook.url, 'https://hooks.test/release-alarm');
  assert.equal(hook.method, 'POST');
  const body = JSON.parse(hook.body);
  assert.equal(body.event, 'release_sources_failed');
  assert.equal(body.service, 'gamehours');
  assert.equal(body.hadCache, false);
  assert.match(body.message, /feed: feed down; baked: baked 404; page: page down; proxy: proxy down/);
  assert.ok(errors.some((line) => /ALARM: all release sources failed/.test(line)));
});

test('a failed alarm webhook still reports a loud 502 and is marked failed', async () => {
  failFeed = true;
  failPage = true;
  failProxy = true;
  failAlarm = true;
  const res = await get({ RELEASE_ALARM_WEBHOOK: 'https://hooks.test/release-alarm' });
  assert.equal(res.status, 502);
  assert.equal(res.headers.get('x-release-alarm'), 'failed');
  assert.ok(errors.some((line) => /alarm webhook failed: HTTP 500/.test(line)));
});

test('a bad upstream shape is treated as a failure and never cached', async () => {
  tag = 'bad-xml';
  failPage = true;
  failProxy = true;
  const res = await get();
  assert.equal(res.status, 502);
  assert.deepEqual(await res.json(), { error: 'unavailable', alarm: true });
  assert.match(res.headers.get('x-release-error'), /feed shape/);
  assert.equal(res.headers.get('x-release-alarm'), 'logged');
  failPage = false;
  failProxy = true;
  failAlarm = false;
  tag = 'v2.18.0-build.224';
  failFeed = true;
  date = 'not a date';
  assert.equal((await get()).status, 502);
  date = '2026-12-25T15:15:50Z';
  failFeed = false;
  failProxy = false;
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
