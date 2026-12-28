// Regression checks for the dashboard key guard that runs before the
// dashboard-only assets and shell markup are loaded.
// Run with: node --test tests/dashboard-guard.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';

const root = fileURLToPath(new URL('..', import.meta.url));
const web = join(root, 'web');
const read = (rel) => readFileSync(join(web, rel), 'utf8');
const guardSource = read('js/dashboard-guard.js');

function runGuard({ key = null, readyState = 'loading', search = '' } = {}) {
  const calls = { replace: [], stop: 0, appended: [], clone: 0, body: [] };
  const head = { appendChild(el) { calls.appended.push(el); return el; } };
  const template = {
    content: {
      cloneNode() {
        calls.clone += 1;
        return { id: 'cloned-shell' };
      },
    },
  };
  const document = {
    head,
    body: { appendChild(node) { calls.body.push(node); } },
    readyState,
    addEventListener(type, fn) { calls.listener = { type, fn }; },
    createElement(tag) {
      return {
        tagName: tag.toUpperCase(),
        attrs: {},
        setAttribute(name, value) { this.attrs[name] = String(value); },
      };
    },
    getElementById(id) { return id === 'dashboard-shell' ? template : null; },
    getElementsByTagName() { return [head]; },
  };
  let stored = key;
  const sandbox = {
    window: { stop() { calls.stop += 1; } },
    location: { replace(url) { calls.replace.push(url); }, search },
    localStorage: {
      getItem(name) { return name === 'gamehours.key' ? stored : null; },
    },
    document,
  };
  sandbox.document.defaultView = sandbox.window;
  vm.runInNewContext(guardSource, sandbox, { filename: 'dashboard-guard.js' });
  return { calls, fireDomReady: () => calls.listener && calls.listener.fn() };
}

test('dashboard.html loads the guard script before its shell markup and the GA4 tag last in its head', () => {
  const html = read('dashboard.html');
  const guardTag = html.match(/<script src="\/js\/hashed\/dashboard-guard\.[0-9a-f]{12}\.js"><\/script>/);
  assert.ok(guardTag, 'dashboard loads the hashed guard script');
  assert.ok(html.indexOf(guardTag[0]) < html.indexOf('<template id="dashboard-shell">'), 'guard runs before the shell markup');
  const head = html.slice(0, html.indexOf('</head>'));
  const scripts = [...head.matchAll(/<script[^>]+src="([^"]+)"/g)].map((match) => match[1]);
  const styles = [...head.matchAll(/<link[^>]+rel="stylesheet"[^>]*>/g)];
  const icons = [...head.matchAll(/<link[^>]+rel="(?:icon|preload)"[^>]*>/g)];
  assert.deepEqual(scripts, [guardTag[0].match(/src="([^"]+)"/)[1], 'https://www.googletagmanager.com/gtag/js?id=G-8WM7BRH1TZ']);
  assert.equal(styles.length, 0, 'dashboard styles are added by the guard');
  assert.equal(icons.length, 0, 'dashboard icons and preloads are added by the guard');
  assert.match(html, /<template id="dashboard-shell">[\s\S]*id="export-week"[\s\S]*<\/template>/);
});

test('the guard redirects without touching assets when the key is missing', () => {
  const { calls, fireDomReady } = runGuard();
  assert.deepEqual(calls.replace, ['/login']);
  assert.equal(calls.stop, 1);
  assert.equal(calls.appended.length, 0);
  assert.equal(calls.clone, 0);
  assert.equal(calls.listener, undefined);
  fireDomReady();
  assert.equal(calls.appended.length, 0);
});

test('the guard boots the dashboard assets and shell only after the key check passes', () => {
  const { calls, fireDomReady } = runGuard({ key: 'test-key' });
  assert.deepEqual(calls.replace, []);
  assert.equal(calls.stop, 0);
  const links = calls.appended.filter((el) => el.tagName === 'LINK');
  assert.ok(links.some((el) => el.rel === 'stylesheet' && el.href === '/css/site.css'));
  assert.ok(links.some((el) => el.rel === 'stylesheet' && el.href === '/css/recap.css'));
  assert.equal(calls.listener.type, 'DOMContentLoaded');
  assert.equal(calls.clone, 0, 'shell is cloned after DOMContentLoaded');
  fireDomReady();
  assert.equal(calls.clone, 1);
  assert.equal(calls.body.length, 1);
  const scripts = calls.appended.filter((el) => el.tagName === 'SCRIPT');
  assert.ok(scripts.some((el) => el.src === '/js/friends.js'));
  assert.equal(scripts.some((el) => el.src === '/js/dashboard-demo.js'), false, 'normal dashboard never loads sample demo data');
  const app = scripts.find((el) => el.src === '/js/dashboard.js');
  assert.ok(app);
  assert.equal(app.type, 'module');
  assert.equal(app.async, false);
});

test('the guard allows /dashboard?demo=1 without a key, loads the demo data first and still redirects demo=0', () => {
  const demo = runGuard({ key: null, search: '?demo=1' });
  assert.deepEqual(demo.calls.replace, []);
  assert.equal(demo.calls.stop, 0);
  demo.fireDomReady();
  assert.equal(demo.calls.clone, 1);
  const scripts = demo.calls.appended.filter((el) => el.tagName === 'SCRIPT');
  assert.equal(scripts[0].src, '/js/dashboard-demo.js');
  const demoIndex = scripts.findIndex((el) => el.src === '/js/dashboard-demo.js');
  const appIndex = scripts.findIndex((el) => el.src === '/js/dashboard.js');
  assert.ok(demoIndex >= 0 && appIndex > demoIndex, 'demo data runs before the real dashboard module');
  assert.equal(demo.calls.appended.find((el) => el.tagName === 'SCRIPT' && el.src === '/js/dashboard-demo.js').type, undefined);

  const zero = runGuard({ key: null, search: '?demo=0' });
  assert.deepEqual(zero.calls.replace, ['/login']);
  assert.equal(zero.calls.appended.length, 0);
});

test('the hashed guard references hashed CSS and JS only', () => {
  const files = readdirSync(join(web, 'js', 'hashed')).filter((name) => /^dashboard-guard\.[0-9a-f]{12}\.js$/.test(name));
  assert.equal(files.length, 1);
  const guard = read(`js/hashed/${files[0]}`);
  assert.match(guard, /gamehours\.key/);
  assert.match(guard, /location\.replace\(["']\/login["']\)/);
  assert.match(guard, /\/css\/hashed\/site\.[0-9a-f]{12}\.css/);
  assert.match(guard, /\/css\/hashed\/recap\.[0-9a-f]{12}\.css/);
  assert.match(guard, /\/js\/hashed\/friends\.[0-9a-f]{12}\.js/);
  assert.match(guard, /\/js\/hashed\/dashboard-demo\.[0-9a-f]{12}\.js/);
  assert.match(guard, /\/js\/hashed\/dashboard\.[0-9a-f]{12}\.js/);
  assert.doesNotMatch(guard, /"\/(?:css|js)\/(?!hashed\/)[^"]+\.(?:css|js)"/);
});
