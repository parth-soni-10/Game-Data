// Tests for GET /api/status: real site, dashboard, download checks and release time.
import test from 'node:test';
import assert from 'node:assert/strict';
import {
  checkStatus,
  cleanStatusRelease,
  onRequest,
  parseSha256File,
} from '../web/functions/api/status.js';

const RELEASE_TAG = 'v2.21.0-build.276';
const ASSET_URL = `https://github.com/parth-soni-10/Game-Data/releases/download/${RELEASE_TAG}/gamehours-windows-x64.exe`;
const RELEASE_TAG_URL = `https://github.com/parth-soni-10/Game-Data/releases/tag/${RELEASE_TAG}`;
const SHA = 'a'.repeat(64);
const NOW = Date.parse('2026-12-28T12:00:00Z');
const RAW_RELEASE = {
  tag_name: RELEASE_TAG,
  name: RELEASE_TAG,
  html_url: RELEASE_TAG_URL,
  published_at: '2026-12-28T03:04:55Z',
  body: '- Real note.',
  draft: false,
  prerelease: false,
  assets: [
    {
      name: 'gamehours-windows-x64.exe',
      size: 13965824,
      browser_download_url: ASSET_URL,
      digest: `sha256:${SHA}`,
    },
    {
      name: 'evil.exe',
      browser_download_url: 'https://evil.test/evil.exe',
      digest: `sha256:${SHA}`,
    },
  ],
};

function response(data, status = 200) {
  return new Response(data === null ? null : JSON.stringify(data), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

function makeFetch(options = {}) {
  const calls = [];
  const fetchImpl = async (url, init = {}) => {
    const href = String(url);
    const method = String(init.method || 'GET').toUpperCase();
    calls.push({ url: href, method, headers: init.headers || {}, init });
    if (href.startsWith('https://api.github.com/repos/parth-soni-10/Game-Data/releases')) {
      if (options.githubFail) throw new Error('github offline');
      return response(options.releases || [RAW_RELEASE]);
    }
    if (href.startsWith('https://gamehours.pages.dev/release.json')) {
      if (options.bakedFail) return response({}, 500);
      return response(options.baked || {
        ok: true,
        tag_name: 'v2.19.0-build.248',
        published_at: '2026-12-26T13:36:39Z',
        body: 'baked',
      });
    }
    if (href === 'https://gamehours.pages.dev/') {
      if (options.siteFail) throw new Error('site offline');
      return new Response(null, { status: options.siteStatus || 200 });
    }
    if (href === 'https://gamehours.pages.dev/dashboard') {
      if (options.dashboardFail) throw new Error('dashboard offline');
      return new Response(null, { status: options.dashboardStatus || 200 });
    }
    if (href === 'https://gamehours.pages.dev/api/summary') {
      if (options.summaryFail) throw new Error('summary offline');
      return new Response('', { status: options.summaryStatus || 405 });
    }
    if (href.endsWith('/gamehours-windows-x64.sha256')) {
      if (options.shaFail) throw new Error('sha asset offline');
      if (options.shaText) return new Response(options.shaText, { status: 200 });
      return new Response('not found', { status: options.shaStatus || 404 });
    }
    if (href === ASSET_URL || href.includes('/releases/download/')) {
      if (options.downloadFail) throw new Error('download offline');
      return new Response(null, { status: options.downloadStatus || 200 });
    }
    return response({}, 404);
  };
  return { fetchImpl, calls };
}

test('a healthy status check reports real availability, the latest release time and asset', async () => {
  const { fetchImpl, calls } = makeFetch();
  const data = await checkStatus({ fetchImpl, now: NOW });
  assert.equal(data.ok, true);
  assert.equal(data.checkedAt, '2026-12-28T12:00:00.000Z');
  assert.deepEqual(data.release, {
    tag: RELEASE_TAG,
    publishedAt: '2026-12-28T03:04:55.000Z',
    url: RELEASE_TAG_URL,
    downloadUrl: ASSET_URL,
    assetName: 'gamehours-windows-x64.exe',
    sha256: SHA,
    sha256Reason: '',
    source: 'github',
  });
  assert.deepEqual(data.components.site, { ok: true, detail: 'Website responded with HTTP 200' });
  assert.equal(data.components.dashboard.ok, true);
  assert.match(data.components.dashboard.detail, /Dashboard page and summary API responded/);
  assert.deepEqual(data.components.download, {
    ok: true,
    detail: 'gamehours-windows-x64.exe answered HTTP 200',
    url: ASSET_URL,
  });
  assert.ok(calls.some((call) => call.url === 'https://github.com/parth-soni-10/Game-Data/releases/download/' + RELEASE_TAG + '/gamehours-windows-x64.exe' && call.method === 'HEAD'));
  assert.ok(calls.some((call) => call.url === 'https://gamehours.pages.dev/' && call.method === 'HEAD'));
  assert.ok(calls.some((call) => call.url === 'https://gamehours.pages.dev/dashboard' && call.method === 'HEAD'));
  assert.ok(calls.some((call) => call.url === 'https://gamehours.pages.dev/api/summary' && call.method === 'GET'));
});

test('failed site, dashboard and download checks are reported honestly and make the overall status false', async () => {
  const site = await checkStatus({ fetchImpl: makeFetch({ siteStatus: 503 }).fetchImpl, now: NOW });
  assert.equal(site.ok, false);
  assert.equal(site.components.site.ok, false);
  assert.equal(site.components.site.detail, 'Website answered HTTP 503');

  const dashboard = await checkStatus({
    fetchImpl: makeFetch({ dashboardStatus: 404, summaryStatus: 500 }).fetchImpl,
    now: NOW,
  });
  assert.equal(dashboard.ok, false);
  assert.equal(dashboard.components.dashboard.ok, false);
  assert.match(dashboard.components.dashboard.detail, /dashboard page HTTP 404/);
  assert.match(dashboard.components.dashboard.detail, /summary API HTTP 500/);

  const download = await checkStatus({ fetchImpl: makeFetch({ downloadStatus: 404 }).fetchImpl, now: NOW });
  assert.equal(download.ok, false);
  assert.equal(download.components.download.ok, false);
  assert.equal(download.components.download.detail, 'Download answered HTTP 404');

  const offline = await checkStatus({
    fetchImpl: makeFetch({ siteFail: true, dashboardFail: true, downloadFail: true }).fetchImpl,
    now: NOW,
  });
  assert.equal(offline.ok, false);
  assert.equal(offline.components.site.detail, 'Website did not respond');
  assert.equal(offline.components.dashboard.detail, 'Dashboard check failed');
  assert.equal(offline.components.download.detail, 'Download did not respond');
});

test('GitHub failure falls back to release.json, and a total release failure never invents a release', async () => {
  const fallback = await checkStatus({ fetchImpl: makeFetch({ githubFail: true }).fetchImpl, now: NOW });
  assert.equal(fallback.ok, true);
  assert.equal(fallback.release.tag, 'v2.19.0-build.248');
  assert.equal(fallback.release.publishedAt, '2026-12-26T13:36:39.000Z');
  assert.equal(fallback.release.source, 'baked');
  assert.equal(fallback.release.downloadUrl, 'https://github.com/parth-soni-10/Game-Data/releases/download/v2.19.0-build.248/gamehours-windows-x64.exe');
  assert.equal(fallback.release.sha256, '');
  assert.match(fallback.release.sha256Reason, /SHA-256 was not available/);

  const none = await checkStatus({
    fetchImpl: makeFetch({ githubFail: true, bakedFail: true }).fetchImpl,
    now: NOW,
  });
  assert.equal(none.ok, false);
  assert.equal(none.release, null);
  assert.equal(none.components.download.ok, false);
  assert.equal(none.components.download.detail, 'No published release was found');
});

test('GitHub failure uses the SHA-256 baked into release.json from the real release asset', async () => {
  const bakedSha = 'c'.repeat(64);
  const { fetchImpl } = makeFetch({
    githubFail: true,
    baked: {
      ok: true,
      tag_name: 'v2.26.0-build.320',
      published_at: '2027-01-02T05:15:45Z',
      body: 'baked',
      sha256: bakedSha,
    },
  });
  const data = await checkStatus({ fetchImpl, now: NOW });
  assert.equal(data.release.source, 'baked');
  assert.equal(data.release.tag, 'v2.26.0-build.320');
  assert.equal(data.release.sha256, bakedSha);
  assert.equal(data.release.sha256Reason, '');
});

test('a baked release without a hash reads the published .sha256 asset at runtime', async () => {
  const fileSha = 'd'.repeat(64);
  const { fetchImpl, calls } = makeFetch({
    githubFail: true,
    shaText: `${fileSha}  gamehours-windows-x64.exe\r\n`,
  });
  const data = await checkStatus({ fetchImpl, now: NOW });
  assert.equal(data.release.source, 'baked');
  assert.equal(data.release.sha256, fileSha);
  assert.equal(data.release.sha256Reason, '');
  assert.ok(calls.some((call) => call.url.endsWith('/gamehours-windows-x64.sha256') && call.method === 'GET'));
});

test('parseSha256File reads the real checksum file and rejects junk', () => {
  assert.equal(parseSha256File(`${SHA}  gamehours-windows-x64.exe\r\n`), SHA);
  assert.equal(parseSha256File(`${SHA} *gamehours-windows-x64.exe\n`), SHA);
  assert.equal(parseSha256File('not a hash'), '');
  assert.equal(parseSha256File(''), '');
});

test('cleanStatusRelease accepts the GitHub digest field and baked sha256', () => {
  const fromDigest = cleanStatusRelease({
    tag_name: 'v2.26.0-build.320',
    published_at: '2027-01-02T05:15:45Z',
    assets: [{
      name: 'gamehours-windows-x64.exe',
      url: 'https://github.com/parth-soni-10/Game-Data/releases/download/v2.26.0-build.320/gamehours-windows-x64.exe',
      digest: `sha256:${SHA}`,
    }],
  });
  assert.equal(fromDigest.sha256, SHA);
  const fromBaked = cleanStatusRelease({
    tag_name: 'v2.26.0-build.320',
    published_at: '2027-01-02T05:15:45Z',
    sha256: SHA,
  }, 'baked');
  assert.equal(fromBaked.sha256, SHA);
});

test('cleanStatusRelease rejects bad tags/dates and unsafe asset URLs', () => {
  assert.equal(cleanStatusRelease(null), null);
  assert.equal(cleanStatusRelease({ tag_name: '../bad', published_at: '2026-12-28T03:04:55Z' }), null);
  assert.equal(cleanStatusRelease({ tag_name: 'v1', published_at: 'not-a-date' }), null);
  const clean = cleanStatusRelease({
    tag: 'v2.0.0',
    publishedAt: '2026-12-28T03:04:55Z',
    assets: [{ name: 'gamehours-windows-x64.exe', url: 'https://evil.test/x.exe', sha256: 'nope' }],
  });
  assert.equal(clean.downloadUrl, 'https://github.com/parth-soni-10/Game-Data/releases/download/v2.0.0/gamehours-windows-x64.exe');
  assert.equal(clean.sha256, '');
  assert.match(clean.sha256Reason, /SHA-256 was not available/);
  assert.equal(clean.url, 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.0.0');
});

test('onRequest serves GET and HEAD JSON with no-store and refuses writes', async () => {
  const originalFetch = globalThis.fetch;
  const { fetchImpl } = makeFetch();
  globalThis.fetch = fetchImpl;
  try {
    const request = (method) => new Request('https://gamehours.pages.dev/api/status', { method });
    const get = await onRequest({ request: request('GET'), env: {} });
    assert.equal(get.status, 200);
    assert.equal(get.headers.get('cache-control'), 'no-store');
    assert.equal(get.headers.get('x-content-type-options'), 'nosniff');
    const body = await get.json();
    assert.equal(body.ok, true);
    assert.equal(body.release.tag, RELEASE_TAG);

    const head = await onRequest({ request: request('HEAD'), env: {} });
    assert.equal(head.status, 200);
    assert.equal(await head.text(), '');

    const post = await onRequest({ request: request('POST'), env: {} });
    assert.equal(post.status, 405);
    assert.equal(post.headers.get('allow'), 'GET, HEAD');

    const offline = await checkStatus({ fetchImpl: null, now: NOW });
    assert.equal(offline.ok, false);
    assert.equal(offline.components.site.detail, 'Status check has no network access');
  } finally {
    globalThis.fetch = originalFetch;
  }
});
