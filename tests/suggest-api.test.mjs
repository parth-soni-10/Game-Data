// Tests for /api/suggest forwarding to the Herbarium Google Form.
// Run with: node --test tests/suggest-api.test.mjs
import test, { afterEach, beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import {
  ENTRY_ID,
  FORM_ID,
  FORM_URL,
  onRequest,
  resetSuggestLimits,
} from '../web/functions/api/suggest.js';

const realFetch = globalThis.fetch;

beforeEach(() => {
  resetSuggestLimits();
});

afterEach(() => {
  globalThis.fetch = realFetch;
});

function request(body = `entry.${ENTRY_ID}=Bigger+text.`, headers = { 'content-type': 'application/x-www-form-urlencoded; charset=UTF-8' }, method = 'POST') {
  return new Request('https://gamehours.test/api/suggest', {
    method,
    headers,
    body: method === 'GET' ? undefined : body,
  });
}

test('form ids match Herbarium gradle.properties', () => {
  assert.equal(FORM_ID, '1FAIpQLSc8Fl2pMr8MU01_jmqrjvhuI89sBXHnmMJLk-sS00uR9ErTiA');
  assert.equal(ENTRY_ID, '1932994291');
  assert.equal(
    FORM_URL,
    'https://docs.google.com/forms/d/e/1FAIpQLSc8Fl2pMr8MU01_jmqrjvhuI89sBXHnmMJLk-sS00uR9ErTiA/formResponse',
  );
});

test('POST forwards the exact form body and reports ok', async () => {
  const calls = [];
  globalThis.fetch = async (url, init) => {
    calls.push({ url, init });
    return new Response('<html>Your response has been recorded</html>', { status: 200 });
  };
  const res = await onRequest({ request: request() });
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { ok: true });
  assert.equal(calls.length, 1);
  assert.equal(calls[0].url, FORM_URL);
  assert.equal(calls[0].init.method, 'POST');
  assert.equal(calls[0].init.body, `entry.${ENTRY_ID}=Bigger+text.`);
  assert.match(calls[0].init.headers['content-type'], /^application\/x-www-form-urlencoded/);
});

test('401 and 403 answers tell the page to fall back to GitHub', async () => {
  for (const status of [401, 403]) {
    globalThis.fetch = async () => new Response('sign in', { status });
    const res = await onRequest({ request: request() });
    assert.equal(res.status, status);
    const body = await res.json();
    assert.equal(body.ok, false);
    assert.equal(body.formClosed, true);
    assert.equal(body.status, status);
  }
});

test('other upstream failures answer 502 without closing the form', async () => {
  for (const status of [400, 500, 503]) {
    globalThis.fetch = async () => new Response('no', { status });
    const res = await onRequest({ request: request() });
    assert.equal(res.status, 502);
    const body = await res.json();
    assert.equal(body.ok, false);
    assert.equal(body.formClosed, undefined);
  }
  globalThis.fetch = async () => {
    throw new Error('offline');
  };
  const res = await onRequest({ request: request() });
  assert.equal(res.status, 502);
  assert.equal((await res.json()).ok, false);
});

test('only a valid form POST is forwarded', async () => {
  let called = false;
  globalThis.fetch = async () => {
    called = true;
    return new Response('', { status: 200 });
  };
  assert.equal((await onRequest({ request: request('', {}, 'GET') })).status, 405);
  assert.equal(
    (await onRequest({ request: request(`entry.${ENTRY_ID}=note`, { 'content-type': 'application/json' }) })).status,
    415,
  );
  assert.equal((await onRequest({ request: request('other=value') })).status, 400);
  assert.equal((await onRequest({ request: request('') })).status, 400);
  assert.equal(called, false);
});

test('requests are rate limited', async () => {
  globalThis.fetch = async () => new Response('', { status: 200 });
  for (let i = 0; i < 10; i += 1) {
    assert.equal((await onRequest({ request: request() })).status, 200);
  }
  const limited = await onRequest({ request: request() });
  assert.equal(limited.status, 429);
  assert.equal(limited.headers.get('retry-after') !== null, true);
});
