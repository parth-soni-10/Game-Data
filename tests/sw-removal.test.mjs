// Regression checks for the removal of the old service worker. The site must
// not ship web/sw.js or register one again, /sw.js must answer with a non-worker
// 404 and no-store, and every page must remove an old installed worker and its
// cache without a reload.
// Run with: node --test tests/sw-removal.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync, statSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';
import { onRequest } from '../web/functions/sw.js.js';

const root = fileURLToPath(new URL('..', import.meta.url));
const web = join(root, 'web');
const read = (rel) => readFileSync(join(web, rel), 'utf8');

function walk(dir, ext, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) walk(full, ext, out);
    else if (ext.some((suffix) => entry.name.endsWith(suffix))) out.push(full);
  }
  return out;
}

function block(headers, path) {
  const start = headers.indexOf(`${path}\n`);
  assert.notEqual(start, -1, `missing header block ${path}`);
  const next = headers.indexOf('\n\n', start);
  return headers.slice(start, next === -1 ? undefined : next);
}

test('the old service worker file stays gone and nothing registers a worker again', () => {
  assert.equal(existsSync(join(web, 'sw.js')), false, 'web/sw.js must not come back');
  assert.equal(existsSync(join(web, 'js', 'pwa.js')), false, 'web/js/pwa.js must not come back');
  const register = /\bserviceWorker\s*\.\s*register\s*\(|\bregister\s*\(\s*['"`]\/sw\.js['"`]/;
  const sources = walk(web, ['.html', '.js']).filter((file) => !/[\\/]functions[\\/]api[\\/]/.test(file));
  for (const file of sources) {
    const text = readFileSync(file, 'utf8');
    assert.doesNotMatch(text, register, `${relative(web, file).split(sep).join('/')} registers a service worker`);
  }
  for (const page of walk(web, ['.html'])) {
    const html = readFileSync(page, 'utf8');
    assert.doesNotMatch(html, /<script[^>]+src=["'][^"']*\/sw\.js/, `${relative(web, page)} loads /sw.js`);
  }
});

test('every page loads the hashed cleanup script and the dashboard guard loads it too', () => {
  const hashed = readdirSync(join(web, 'js', 'hashed')).filter((name) => /^sw-cleanup\.[0-9a-f]{12}\.js$/.test(name));
  assert.equal(hashed.length, 1, 'one hashed sw-cleanup script');
  const url = `/js/hashed/${hashed[0]}`;
  const built = read(`js/hashed/${hashed[0]}`);
  assert.match(built, /getRegistrations/);
  assert.match(built, /unregister/);
  assert.match(built, /gamehours-shell-/);
  assert.match(built, /caches\.delete/);
  assert.doesNotMatch(built, /location\.(?:reload|assign|replace)/, 'cleanup never navigates or reloads');

  const pages = walk(web, ['.html']);
  assert.ok(pages.length >= 44, `expected every site page, found ${pages.length}`);
  for (const page of pages) {
    const rel = relative(web, page).split(sep).join('/');
    const html = readFileSync(page, 'utf8');
    if (rel === 'dashboard.html') {
      const guardSource = read('js/dashboard-guard.js');
      assert.match(guardSource, /['"]\/js\/sw-cleanup\.js['"]/, 'dashboard guard loads sw-cleanup.js');
      const guards = readdirSync(join(web, 'js', 'hashed')).filter((name) => /^dashboard-guard\.[0-9a-f]{12}\.js$/.test(name));
      assert.equal(guards.length, 1);
      assert.ok(read(`js/hashed/${guards[0]}`).includes(url), 'built dashboard guard loads the hashed cleanup script');
      continue;
    }
    assert.match(
      html,
      new RegExp(`<script src="${url.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}" defer></script>`),
      `${rel} loads the hashed cleanup script`,
    );
    assert.equal(html.split(url).length - 1, 1, `${rel} loads the cleanup script once`);
  }
});

function runCleanup(overrides = {}) {
  const calls = { unregister: 0, deleted: [], reload: 0 };
  const registrations = [0, 1, 2].map(() => ({
    unregister() {
      calls.unregister += 1;
      return Promise.resolve(true);
    },
  }));
  const sandbox = {
    navigator: {
      serviceWorker: {
        getRegistrations() {
          return Promise.resolve(registrations);
        },
      },
    },
    caches: {
      keys() {
        return Promise.resolve(['gamehours-shell-2.21.0-abc', 'gamehours-shell-old', 'another-cache']);
      },
      delete(key) {
        calls.deleted.push(key);
        return Promise.resolve(true);
      },
    },
    location: {
      reload() { calls.reload += 1; },
      assign() { calls.reload += 1; },
      replace() { calls.reload += 1; },
    },
    Promise,
    setTimeout,
    ...overrides,
  };
  vm.runInNewContext(read('js/sw-cleanup.js'), sandbox, { filename: 'sw-cleanup.js' });
  return new Promise((resolve) => setTimeout(() => resolve(calls), 20));
}

test('the cleanup unregisters every old worker and deletes only the old site caches with no reload', async () => {
  const calls = await runCleanup();
  assert.equal(calls.unregister, 3, 'every registration is unregistered');
  assert.deepEqual(calls.deleted, ['gamehours-shell-2.21.0-abc', 'gamehours-shell-old']);
  assert.equal(calls.reload, 0, 'the page never reloads or navigates');
});

test('the cleanup stays quiet when workers, caches or their promises are missing or fail', async () => {
  for (const sandbox of [
    {},
    { navigator: {}, caches: undefined },
    {
      navigator: { serviceWorker: { getRegistrations: () => Promise.reject(new Error('denied')) } },
      caches: { keys: () => Promise.reject(new Error('denied')), delete: () => Promise.resolve(false) },
    },
    {
      navigator: { serviceWorker: { getRegistrations: () => Promise.resolve([{ unregister: () => { throw new Error('sync'); } }]) } },
      caches: { keys: () => Promise.resolve(['gamehours-shell-x']), delete: () => { throw new Error('sync'); } },
    },
  ]) {
    const calls = await runCleanup(sandbox);
    assert.equal(calls.reload, 0);
  }
});

test('/sw.js answers every request with a non-worker 404 and no-store headers', async () => {
  const headers = read('_headers');
  const rule = block(headers, '/sw.js');
  assert.match(rule, /Cache-Control:\s*no-store/, '/sw.js sets no-store in _headers');

  const get = onRequest({ request: new Request('https://gamehours.pages.dev/sw.js') });
  assert.equal(get.status, 404);
  assert.match(get.headers.get('content-type'), /^text\/plain; charset=utf-8$/);
  assert.match(get.headers.get('cache-control'), /no-store/);
  assert.match(get.headers.get('cache-control'), /max-age=0/);
  assert.equal(get.headers.get('x-content-type-options'), 'nosniff');
  const body = await get.text();
  assert.ok(body.length > 0, 'the 404 has a short text body');
  assert.doesNotMatch(body, /addEventListener|importScripts|self\./);

  const head = onRequest({ request: new Request('https://gamehours.pages.dev/sw.js', { method: 'HEAD' }) });
  assert.equal(head.status, 404);
  assert.match(head.headers.get('cache-control'), /no-store/);
  assert.equal(head.headers.get('content-type'), 'text/plain; charset=utf-8');

  const post = onRequest({ request: new Request('https://gamehours.pages.dev/sw.js', { method: 'POST', body: 'x' }) });
  assert.equal(post.status, 404);
  assert.match(post.headers.get('cache-control'), /no-store/);
});
