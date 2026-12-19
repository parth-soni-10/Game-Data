// Tests for web/functions/api/downloads.js against an in-memory PostgREST fake.
// Run with: node --test tests/downloads-api.test.mjs
import test, { afterEach, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { onRequest, resetDownloadLimits } from '../web/functions/api/downloads.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;

beforeEach(() => {
  resetDownloadLimits();
});

afterEach(() => {
  globalThis.fetch = realFetch;
});

function rows() {
  return Array.from({ length: 1500 }, (_, i) => ({ count: 1, order: i }));
}

function fakeSupabase(table, calls, options = {}) {
  return async (url, init = {}) => {
    const target = new URL(url);
    const headers = new Headers(init.headers || {});
    calls.push({ path: target.pathname, range: headers.get('range'), method: init.method || 'GET', body: init.body ?? null });
    if (target.pathname.endsWith('/rpc/bump_download')) {
      if (options.onBump) options.onBump(table);
      return new Response(String(options.bumpReturn ?? 3), { status: 200, headers: { 'content-type': 'application/json' } });
    }
    if (target.pathname.endsWith('/rpc/download_total')) {
      if (options.failReads) return new Response('unavailable', { status: 500 });
      if (options.missingTotalFn) return new Response('missing', { status: 404 });
      const total = table.reduce((sum, row) => sum + (Number(row.count) || 0), 0);
      return new Response(String(options.total ?? total), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      });
    }
    if (target.pathname.endsWith('/downloads')) {
      if (options.failReads) return new Response('unavailable', { status: 500 });
      const range = headers.get('range');
      const [from, to] = range ? range.split('-').map(Number) : [0, 999];
      const page = table.slice(from, to + 1).map((row) => ({ count: row.count }));
      return new Response(JSON.stringify(page), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      });
    }
    return new Response(JSON.stringify([]), { status: 200 });
  };
}

test('GET reads the total from download_total without paging day rows', async () => {
  const table = rows();
  const calls = [];
  globalThis.fetch = fakeSupabase(table, calls);
  const res = await onRequest({ request: new Request('https://site.test/api/downloads'), env: ENV });
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { downloads: 1500 });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].path, '/rest/v1/rpc/download_total');
  assert.equal(calls[0].method, 'POST');
  assert.equal(calls[0].body, '{}');
});

test('GET falls back to paging every day row before the SQL function is added', async () => {
  const calls = [];
  globalThis.fetch = fakeSupabase(rows(), calls, { missingTotalFn: true });
  const res = await onRequest({ request: new Request('https://site.test/api/downloads'), env: ENV });
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { downloads: 1500 });
  assert.equal(calls[0].path, '/rest/v1/rpc/download_total');
  assert.equal(calls[1].path, '/rest/v1/downloads');
  assert.equal(calls[1].range, '0-999');
  assert.equal(calls[2].path, '/rest/v1/downloads');
  assert.equal(calls[2].range, '1000-1999');
  assert.equal(calls.length, 3);
});

test('POST bumps once, then reads the new total instead of a stale RPC answer', async () => {
  const calls = [];
  const table = [{ count: 1 }, { count: 1 }];
  globalThis.fetch = fakeSupabase(table, calls, {
    bumpReturn: 2, // the old SQL function returned the total before the bump
    onBump: (rows) => rows.push({ count: 1 }),
  });
  const res = await onRequest({
    request: new Request('https://site.test/api/downloads', { method: 'POST', headers: { 'content-type': 'application/json' } }),
    env: ENV,
  });
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { downloads: 3 });
  assert.equal(calls.length, 2);
  assert.equal(calls[0].path, '/rest/v1/rpc/bump_download');
  assert.equal(calls[0].method, 'POST');
  assert.equal(calls[0].body, '{}');
  assert.equal(calls[1].path, '/rest/v1/rpc/download_total');
  assert.equal(calls[1].method, 'POST');
});

test('POST returns 502 when the total cannot be read after the bump', async () => {
  const calls = [];
  globalThis.fetch = fakeSupabase([{ count: 1 }], calls, { failReads: true });
  const res = await onRequest({
    request: new Request('https://site.test/api/downloads', { method: 'POST', headers: { 'content-type': 'application/json' } }),
    env: ENV,
  });
  assert.equal(res.status, 502);
  assert.deepEqual(await res.json(), { error: 'unavailable' });
  assert.equal(calls[0].path, '/rest/v1/rpc/bump_download');
  assert.equal(calls[1].path, '/rest/v1/rpc/download_total');
});

test('a failing Supabase answer returns 502 for reads and bumps', async () => {
  globalThis.fetch = async () => new Response('unavailable', { status: 500 });
  const read = await onRequest({ request: new Request('https://site.test/api/downloads'), env: ENV });
  assert.equal(read.status, 502);
  const bump = await onRequest({
    request: new Request('https://site.test/api/downloads', { method: 'POST', headers: { 'content-type': 'application/json' } }),
    env: ENV,
  });
  assert.equal(bump.status, 502);
});

test('POST is rate limited per client and GET still reads the total', async () => {
  const calls = [];
  globalThis.fetch = fakeSupabase([{ count: 1 }], calls);
  const send = (address) => onRequest({
    request: new Request('https://site.test/api/downloads', {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'cf-connecting-ip': address },
    }),
    env: ENV,
  });
  for (let i = 0; i < 30; i += 1) {
    const res = await send('203.0.113.50');
    assert.equal(res.status, 200, `click ${i + 1}`);
  }
  const blocked = await send('203.0.113.50');
  assert.equal(blocked.status, 429);
  assert.equal((await blocked.json()).error, 'rate_limited');
  assert.ok(Number(blocked.headers.get('retry-after')) >= 1);
  const other = await send('203.0.113.51');
  assert.equal(other.status, 200, 'another client is not blocked');
  const read = await onRequest({
    request: new Request('https://site.test/api/downloads', { headers: { 'cf-connecting-ip': '203.0.113.50' } }),
    env: ENV,
  });
  assert.equal(read.status, 200);
});

test('POST rejects non-JSON requests so cross-site forms cannot bump the counter', async () => {
  const calls = [];
  globalThis.fetch = fakeSupabase([{ count: 1 }], calls);
  for (const headers of [{}, { 'content-type': 'text/plain' }, { 'content-type': 'application/x-www-form-urlencoded' }]) {
    const res = await onRequest({
      request: new Request('https://site.test/api/downloads', { method: 'POST', headers }),
      env: ENV,
    });
    assert.equal(res.status, 415);
    assert.deepEqual(await res.json(), { error: 'bad_request' });
  }
  assert.equal(calls.length, 0);
});

test('other methods are rejected and missing env is unavailable', async () => {
  const calls = [];
  globalThis.fetch = fakeSupabase(rows(), calls);
  const res = await onRequest({
    request: new Request('https://site.test/api/downloads', { method: 'PUT' }),
    env: ENV,
  });
  assert.equal(res.status, 405);
  const missing = await onRequest({
    request: new Request('https://site.test/api/downloads'),
    env: {},
  });
  assert.equal(missing.status, 503);
});
