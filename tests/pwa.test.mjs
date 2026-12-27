// Tests for the PWA pieces: manifest, icons, service worker, update reload and
// the weekly export link.
// Run with: node --test tests/pwa.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { cpSync, existsSync, mkdtempSync, readdirSync, readFileSync, rmSync, statSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import vm from 'node:vm';
import { computeStamp, stampWeb } from '../scripts/stamp-sw.mjs';

const ORIGIN = 'https://gamehours.pages.dev';
const webUrl = (path) => new URL(`../web${path}`, import.meta.url);
const readWeb = (path) => readFileSync(webUrl(path), 'utf8');

function hashedShellPath(name, ext = 'js') {
  const dir = ext === 'js' ? 'js' : 'css';
  const pattern = new RegExp(`^/${dir}/hashed/${name}\\.[0-9a-f]{12}\\.${ext}$`);
  const path = shellPaths().find((item) => pattern.test(item));
  assert.ok(path, `SHELL is missing hashed ${name}.${ext}`);
  return path;
}

function pngSize(file) {
  const bytes = readFileSync(file);
  assert.equal(bytes.toString('ascii', 1, 4), 'PNG', 'not a PNG file');
  return { width: bytes.readUInt32BE(16), height: bytes.readUInt32BE(20) };
}

function requestKey(request, ignoreSearch = false) {
  const url = new URL(typeof request === 'string' ? request : request.url, ORIGIN);
  return ignoreSearch ? url.pathname : url.pathname + url.search;
}

function runWorker() {
  const listeners = new Map();
  const cacheStore = new Map();
  const events = { skipped: 0, claimed: 0 };
  const fetchCalls = [];

  function cacheFor(name) {
    if (!cacheStore.has(name)) cacheStore.set(name, new Map());
    const entries = cacheStore.get(name);
    return {
      async addAll(list) {
        for (const item of list) entries.set(requestKey(item), new Response(`cached:${item}`));
      },
      async put(request, response) {
        entries.set(requestKey(request), response);
      },
      async match(request, options = {}) {
        const hit = entries.get(requestKey(request, Boolean(options.ignoreSearch)));
        return hit ? hit.clone() : undefined;
      },
    };
  }

  const caches = {
    async open(name) {
      return cacheFor(name);
    },
    async keys() {
      return [...cacheStore.keys()];
    },
    async delete(name) {
      return cacheStore.delete(name);
    },
    async match(request, options = {}) {
      for (const entries of cacheStore.values()) {
        const hit = entries.get(requestKey(request, Boolean(options.ignoreSearch)));
        if (hit) return hit.clone();
      }
      return undefined;
    },
  };

  const sandbox = {
    self: null,
    caches,
    fetch: async (request) => {
      fetchCalls.push(typeof request === 'string' ? request : request.url);
      throw new Error('offline');
    },
    Response,
    URL,
    console,
  };
  sandbox.self = {
    location: { origin: ORIGIN },
    addEventListener(type, fn) {
      if (!listeners.has(type)) listeners.set(type, []);
      listeners.get(type).push(fn);
    },
    skipWaiting() {
      events.skipped += 1;
      return Promise.resolve();
    },
    clients: {
      claim() {
        events.claimed += 1;
        return Promise.resolve();
      },
    },
  };
  vm.runInNewContext(readWeb('/sw.js'), sandbox, { filename: 'sw.js' });

  async function dispatch(type, event = {}) {
    for (const fn of listeners.get(type) || []) fn(event);
    if (event.waited) await event.waited;
  }
  function dispatchEvent(type, props = {}) {
    let waited = null;
    let responded = null;
    const event = {
      ...props,
      waitUntil(promise) {
        waited = promise;
      },
      respondWith(promise) {
        responded = promise;
      },
    };
    for (const fn of listeners.get(type) || []) fn(event);
    return { waited, responded };
  }

  return { listeners, cacheStore, events, fetchCalls, dispatch, dispatchEvent, sandbox };
}

test('manifest lists icons that exist at the size it says', () => {
  const manifest = JSON.parse(readWeb('/manifest.webmanifest'));
  assert.equal(manifest.name, 'Game Hours');
  assert.equal(manifest.short_name, 'Game Hours');
  assert.equal(manifest.display, 'standalone');
  assert.equal(manifest.start_url, '/dashboard');
  assert.ok(Array.isArray(manifest.icons) && manifest.icons.length > 0);
  for (const icon of manifest.icons) {
    const file = webUrl(icon.src);
    assert.ok(existsSync(file), `missing icon ${icon.src}`);
    const actual = pngSize(file);
    assert.equal(icon.sizes, `${actual.width}x${actual.height}`);
    assert.equal(icon.type, 'image/png');
  }
});

test('manifest lists real screenshots and shortcuts for the dashboard', () => {
  const manifest = JSON.parse(readWeb('/manifest.webmanifest'));
  assert.ok(Array.isArray(manifest.screenshots) && manifest.screenshots.length >= 2);
  const forms = new Set();
  for (const shot of manifest.screenshots) {
    const file = webUrl(shot.src);
    assert.ok(existsSync(file), `missing screenshot ${shot.src}`);
    const actual = pngSize(file);
    assert.equal(shot.sizes, `${actual.width}x${actual.height}`);
    assert.equal(shot.type, 'image/png');
    assert.ok(shot.label);
    forms.add(shot.form_factor);
  }
  assert.ok(forms.has('narrow') && forms.has('wide'), 'both phone and desktop screenshots');

  assert.ok(Array.isArray(manifest.shortcuts) && manifest.shortcuts.length >= 2);
  const urls = new Set();
  for (const shortcut of manifest.shortcuts) {
    assert.ok(shortcut.name && shortcut.short_name && shortcut.url);
    assert.ok(shortcut.url.startsWith('/'), `local shortcut ${shortcut.url}`);
    urls.add(shortcut.url);
    for (const icon of shortcut.icons || []) {
      assert.ok(existsSync(webUrl(icon.src)), `missing shortcut icon ${icon.src}`);
    }
  }
  assert.ok(urls.has('/dashboard/overview'), 'this week shortcut uses the Overview page URL');
  assert.ok(urls.has('/dashboard/games'), 'games shortcut uses the Games page URL');
  assert.ok(urls.size >= 2);
});

test('all web pages link the manifest and the service worker script', () => {
  for (const page of ['/index.html', '/login.html', '/privacy.html', '/leaderboard.html', '/about.html', '/help/why-is-my-playtime-wrong.html', '/contact.html', '/changelog.html', '/404.html', '/how-detection-works.html', '/head-to-head.html', '/roadmap.html', '/open-source.html', '/steam-backlog-calculator.html', '/burn-rate-calculator.html', '/compare.html']) {
    const html = readWeb(page);
    assert.match(html, /<link rel="manifest" href="\/manifest\.webmanifest">/, page);
    assert.match(html, /<script src="\/js\/hashed\/pwa\.[0-9a-f]{12}\.js" defer><\/script>/, page);
  }
  const guard = readWeb('/js/hashed/' + readdirSync(webUrl('/js/hashed')).find((name) => /^dashboard-guard\.[0-9a-f]{12}\.js$/.test(name)));
  assert.match(guard, /"\/manifest\.webmanifest"/, 'dashboard guard adds the manifest');
  assert.match(guard, /\/js\/hashed\/pwa\.[0-9a-f]{12}\.js/, 'dashboard guard adds the PWA script');
  assert.match(readWeb('/index.html'), /Made by Parth and Aaradhya/);
  assert.match(readWeb('/dashboard.html'), /id="export-week"/);
  assert.match(readWeb('/dashboard.html'), /<script src="\/js\/hashed\/dashboard-guard\.[0-9a-f]{12}\.js"><\/script>/);
  assert.match(readWeb('/dashboard.html'), /<template id="dashboard-shell">/);
});

test('the service worker version stamp comes from Cargo.toml and web content', () => {
  const cargo = readFileSync(new URL('../Cargo.toml', import.meta.url), 'utf8');
  const version = cargo.match(/^version\s*=\s*"([^"]+)"/m);
  assert.ok(version, 'version missing from Cargo.toml');
  const source = readWeb('/sw.js');
  const stamp = source.match(/const VERSION = '([^']+)';/);
  assert.ok(stamp, 'version stamp missing from sw.js');
  assert.match(stamp[1], new RegExp(`^${version[1].replaceAll('.', '\\.')}-[0-9a-f]{12}$`));
  const webDir = fileURLToPath(new URL('../web/', import.meta.url)).replace(/[\\/]$/, '');
  assert.equal(stamp[1], computeStamp(webDir, version[1]));
  assert.equal(stampWeb(webDir, version[1], { check: true }).ok, true);

  const shell = source.match(/const SHELL = \[([\s\S]*?)\];/);
  assert.ok(shell, 'SHELL missing from sw.js');
  const paths = [...shell[1].matchAll(/'([^']+)'/g)].map((match) => match[1]);
  assert.ok(paths.includes('/dashboard.html'));
  assert.ok(paths.includes(hashedShellPath('dashboard')));
  for (const path of paths) {
    const file = path === '/' ? '/index.html' : path;
    assert.ok(existsSync(webUrl(file)), `shell file missing: ${path}`);
  }
});

test('a web file change changes the build stamp and check fails until the stamp is refreshed', () => {
  const version = '9.9.9';
  const dir = mkdtempSync(join(tmpdir(), 'gamehours-sw-'));
  try {
    const webDir = join(dir, 'web');
    cpSync(fileURLToPath(new URL('../web/', import.meta.url)), webDir, { recursive: true });
    const first = computeStamp(webDir, version);
    assert.match(first, /^9\.9\.9-[0-9a-f]{12}$/);
    const fresh = stampWeb(webDir, version);
    assert.equal(fresh.stamp, first);
    assert.ok(readFileSync(join(webDir, 'sw.js'), 'utf8').includes(`const VERSION = '${first}';`));

    writeFileSync(join(webDir, 'index.html'), readFileSync(join(webDir, 'index.html'), 'utf8') + '<!-- change -->');
    const second = computeStamp(webDir, version);
    assert.notEqual(second, first);
    assert.equal(stampWeb(webDir, version, { check: true }).ok, false);
    assert.equal(stampWeb(webDir, version).stamp, second);
    assert.ok(readFileSync(join(webDir, 'sw.js'), 'utf8').includes(`const VERSION = '${second}';`));
    assert.equal(stampWeb(webDir, version, { check: true }).ok, true);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('install caches the shell and skips waiting; activate removes old caches and claims pages', async () => {
  const worker = runWorker();
  const install = worker.dispatchEvent('install');
  await install.waited;
  assert.equal(worker.events.skipped, 1);
  const cacheName = [...worker.cacheStore.keys()][0];
  assert.match(cacheName, /^gamehours-shell-/);
  assert.ok(worker.cacheStore.get(cacheName).has('/dashboard.html'));
  assert.ok(worker.cacheStore.get(cacheName).has(hashedShellPath('week-export')));

  worker.cacheStore.set('gamehours-shell-old', new Map([['/old', new Response('old')]]));
  worker.cacheStore.set('unrelated-cache', new Map());
  const activate = worker.dispatchEvent('activate');
  await activate.waited;
  assert.equal(worker.events.claimed, 1);
  assert.ok(!worker.cacheStore.has('gamehours-shell-old'));
  assert.ok(worker.cacheStore.has('unrelated-cache'));
  assert.ok(worker.cacheStore.has(cacheName));
});

test('the service worker never caches API answers or non-GET requests', async () => {
  const worker = runWorker();
  const install = worker.dispatchEvent('install');
  await install.waited;
  const before = worker.fetchCalls.length;

  const api = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: `${ORIGIN}/api/summary`, mode: 'cors' },
  });
  assert.equal(api.responded, null, 'API request must go to the network untouched');
  const post = worker.dispatchEvent('fetch', {
    request: { method: 'POST', url: `${ORIGIN}/api/summary`, mode: 'cors' },
  });
  assert.equal(post.responded, null, 'POST must go to the network untouched');
  const other = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: 'https://example.test/app.js', mode: 'cors' },
  });
  assert.equal(other.responded, null, 'other origins are untouched');
  assert.equal(worker.fetchCalls.length, before);

  const cacheName = [...worker.cacheStore.keys()][0];
  assert.ok(!worker.cacheStore.get(cacheName).has('/api/summary'));
});

test('static shell files come from cache and pages fall back to cache when offline', async () => {
  const worker = runWorker();
  const install = worker.dispatchEvent('install');
  await install.waited;

  const before = worker.fetchCalls.length;
  const siteCss = hashedShellPath('site', 'css');
  const asset = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: `${ORIGIN}${siteCss}`, mode: 'cors' },
  });
  const cached = await asset.responded;
  assert.equal(await cached.text(), `cached:${siteCss}`);
  assert.equal(worker.fetchCalls.length, before, 'a cached asset does not hit the network');

  const offline = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: `${ORIGIN}/dashboard.html`, mode: 'navigate' },
  });
  const fallback = await offline.responded;
  assert.match(await fallback.text(), /^cached:\/dashboard\.html$/);

  const cleanOffline = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: `${ORIGIN}/dashboard`, mode: 'navigate' },
  });
  assert.match(await (await cleanOffline.responded).text(), /^cached:\/dashboard\.html$/);

  const pageOffline = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: `${ORIGIN}/dashboard/rhythm`, mode: 'navigate' },
  });
  assert.match(await (await pageOffline.responded).text(), /^cached:\/dashboard\.html$/);

  const otherPageOffline = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: `${ORIGIN}/dashboard/leaderboard`, mode: 'navigate' },
  });
  assert.match(await (await otherPageOffline.responded).text(), /^cached:\/dashboard\.html$/);

  worker.sandbox.fetch = async () => new Response('fresh page', { status: 200 });
  const online = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: `${ORIGIN}/dashboard.html`, mode: 'navigate' },
  });
  const fresh = await online.responded;
  assert.equal(await fresh.text(), 'fresh page');
  worker.sandbox.fetch = async () => {
    throw new Error('offline');
  };
  const again = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: `${ORIGIN}/dashboard.html?tab=week`, mode: 'navigate' },
  });
  assert.equal(await (await again.responded).text(), 'fresh page');

  const unknown = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: `${ORIGIN}/not-cached.html`, mode: 'navigate' },
  });
  assert.match(await (await unknown.responded).text(), /^cached:\/index\.html$/);

  const cacheName = [...worker.cacheStore.keys()][0];
  assert.ok(!worker.cacheStore.get(cacheName).has('/api/downloads'));
});

test('static files fetched under the worker are cached for the next offline visit', async () => {
  const worker = runWorker();
  await worker.dispatchEvent('install').waited;
  const image = `${ORIGIN}/assets/img/shots/dynamic-720w.webp`;
  worker.sandbox.fetch = async () => new Response('image bytes', { status: 200 });

  const first = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: image, mode: 'no-cors' },
  });
  assert.equal(await (await first.responded).text(), 'image bytes');
  await new Promise((resolve) => setTimeout(resolve, 10));
  const cacheName = [...worker.cacheStore.keys()][0];
  assert.ok(worker.cacheStore.get(cacheName).has(new URL(image).pathname), 'the fetched image is cached');

  worker.sandbox.fetch = async () => {
    throw new Error('offline');
  };
  const offline = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: image, mode: 'no-cors' },
  });
  assert.equal(await (await offline.responded).text(), 'image bytes', 'the cached image loads offline');

  worker.sandbox.fetch = async () => new Response('video bytes', { status: 200 });
  const video = worker.dispatchEvent('fetch', {
    request: { method: 'GET', url: `${ORIGIN}/assets/video/gamehours-film.mp4`, mode: 'no-cors' },
  });
  assert.equal(await (await video.responded).text(), 'video bytes');
  await new Promise((resolve) => setTimeout(resolve, 10));
  assert.ok(!worker.cacheStore.get(cacheName).has('/assets/video/gamehours-film.mp4'), 'video is not cached');
});

function runPwa({ controller, input, formStore, install = false, installStore = new Map(), standalone = false }) {
  const swListeners = new Map();
  const winListeners = new Map();
  const docListeners = new Map();
  const reloads = [];
  const elements = {};
  if (install) {
    for (const id of ['install-hint', 'install-hint-install', 'install-hint-dismiss']) {
      const listeners = new Map();
      elements[id] = {
        hidden: id === 'install-hint',
        addEventListener(type, fn) { listeners.set(type, fn); },
        click() { const fn = listeners.get('click'); return fn ? fn({}) : undefined; },
      };
    }
  }
  const storage = {
    getItem(key) {
      return formStore.has(key) ? formStore.get(key) : null;
    },
    setItem(key, value) {
      formStore.set(key, String(value));
    },
    removeItem(key) {
      formStore.delete(key);
    },
  };
  const localStore = {
    getItem(key) {
      return installStore.has(key) ? installStore.get(key) : null;
    },
    setItem(key, value) {
      installStore.set(key, String(value));
    },
  };
  const document = {
    visibilityState: 'visible',
    activeElement: null,
    querySelectorAll() {
      return input ? [input] : [];
    },
    getElementById(id) {
      return elements[id] || null;
    },
    addEventListener(type, fn) {
      if (!docListeners.has(type)) docListeners.set(type, []);
      docListeners.get(type).push(fn);
    },
  };
  const registration = {
    waiting: null,
    installing: null,
    addEventListener() {},
    update: async () => ({}),
  };
  const navigator = {
    serviceWorker: {
      controller: controller ? {} : null,
      addEventListener(type, fn) {
        swListeners.set(type, fn);
      },
      register: async () => registration,
    },
  };
  const sandbox = {
    window: {
      sessionStorage: storage,
      localStorage: localStore,
      matchMedia(query) {
        return { matches: standalone && String(query).includes('standalone') };
      },
      addEventListener(type, fn) {
        if (!winListeners.has(type)) winListeners.set(type, []);
        winListeners.get(type).push(fn);
      },
    },
    document,
    navigator,
    location: {
      reload() {
        reloads.push(true);
      },
    },
    setInterval: () => 0,
    console,
  };
  vm.runInNewContext(readWeb('/js/pwa.js'), sandbox, { filename: 'pwa.js' });
  return {
    document,
    elements,
    reloads,
    fireControllerChange() {
      const fn = swListeners.get('controllerchange');
      assert.ok(fn, 'controllerchange listener missing');
      fn();
    },
    fireWindow(type, event) {
      for (const fn of winListeners.get(type) || []) fn(event);
    },
  };
}

test('a new worker reloads the page once and an open form keeps what was typed', () => {
  const formStore = new Map();
  const firstInput = {
    id: 'profile',
    name: 'profile',
    type: 'text',
    value: 'an-open-value',
    selectionStart: 4,
    selectionEnd: 13,
    focus() {},
    setSelectionRange() {},
  };
  const first = runPwa({ controller: true, input: firstInput, formStore });
  first.document.activeElement = firstInput;
  first.fireControllerChange();
  first.fireControllerChange();
  assert.equal(first.reloads.length, 1, 'reload only once per takeover');
  assert.ok(formStore.has('gamehours.open-form'));

  const secondInput = {
    id: 'profile',
    name: 'profile',
    type: 'text',
    value: '',
    selectionStart: 0,
    selectionEnd: 0,
    focus() {},
    setSelectionRange(start, end) {
      this.selectionStart = start;
      this.selectionEnd = end;
    },
  };
  const second = runPwa({ controller: true, input: secondInput, formStore });
  assert.equal(secondInput.value, 'an-open-value');
  assert.equal(secondInput.selectionStart, 4);
  assert.equal(secondInput.selectionEnd, 13);
  assert.ok(!formStore.has('gamehours.open-form'), 'saved form is used only once');
  assert.equal(second.reloads.length, 0);
});

test('password, key and secret fields are not saved across a reload', () => {
  for (const field of [
    { id: 'password', name: 'password', type: 'password', value: 'hunter2' },
    { id: 'key', name: 'key', type: 'text', value: 'login-key' },
    { id: 'api_token', name: 'api_token', type: 'text', value: 'tok' },
    { id: 'code', name: 'code', type: 'text', autocomplete: 'one-time-code', value: '123456' },
  ]) {
    const formStore = new Map();
    const input = { ...field, selectionStart: 0, selectionEnd: 0, focus() {}, setSelectionRange() {} };
    const page = runPwa({ controller: true, input, formStore });
    page.fireControllerChange();
    assert.equal(page.reloads.length, 1, field.id);
    assert.ok(!formStore.has('gamehours.open-form'), `secret field ${field.id} was saved`);
  }
});

test('the first visit does not reload when the new worker claims the page', () => {
  const formStore = new Map();
  const input = { id: 'key', name: 'key', type: 'text', value: '', focus() {}, setSelectionRange() {} };
  const page = runPwa({ controller: false, input, formStore });
  page.fireControllerChange();
  assert.equal(page.reloads.length, 0);
  assert.ok(!formStore.has('gamehours.open-form'));
});

test('the install hint shows on installable browsers and stays dismissed after reload', () => {
  const installStore = new Map();
  const promptEvent = () => ({
    prevented: false,
    preventDefault() { this.prevented = true; },
    prompt() { this.prompted = true; return Promise.resolve(); },
    userChoice: Promise.resolve({ outcome: 'accepted' }),
  });
  const first = runPwa({ controller: true, input: null, formStore: new Map(), install: true, installStore });
  const firstEvent = promptEvent();
  first.fireWindow('beforeinstallprompt', firstEvent);
  assert.equal(firstEvent.prevented, true);
  assert.equal(first.elements['install-hint'].hidden, false);
  first.elements['install-hint-dismiss'].click();
  assert.equal(first.elements['install-hint'].hidden, true);
  assert.equal(installStore.get('gamehours.install-dismissed'), '1');

  const second = runPwa({ controller: true, input: null, formStore: new Map(), install: true, installStore });
  second.fireWindow('beforeinstallprompt', promptEvent());
  assert.equal(second.elements['install-hint'].hidden, true, 'dismiss stays saved');
});

test('the install button asks the browser to install and the hint is hidden in standalone mode', async () => {
  const installStore = new Map();
  const page = runPwa({ controller: true, input: null, formStore: new Map(), install: true, installStore });
  const event = {
    preventDefault() {},
    prompted: false,
    prompt() { this.prompted = true; return Promise.resolve(); },
    userChoice: Promise.resolve({ outcome: 'accepted' }),
  };
  page.fireWindow('beforeinstallprompt', event);
  await page.elements['install-hint-install'].click();
  assert.equal(event.prompted, true);
  assert.equal(page.elements['install-hint'].hidden, true);

  const standalone = runPwa({
    controller: true, input: null, formStore: new Map(), install: true, installStore: new Map(), standalone: true,
  });
  standalone.fireWindow('beforeinstallprompt', { preventDefault() {}, prompt: async () => {}, userChoice: Promise.resolve({}) });
  assert.equal(standalone.elements['install-hint'].hidden, true, 'no hint inside the installed app');
});

function shellPaths() {
  const source = readWeb('/sw.js');
  const shell = source.match(/const SHELL = \[([\s\S]*?)\];/);
  assert.ok(shell, 'SHELL missing from sw.js');
  return [...shell[1].matchAll(/'([^']+)'/g)].map((match) => match[1]);
}

function walk(dir, base = dir, out = []) {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) walk(full, base, out);
    else out.push(`/${full.slice(base.length + 1).split('\\').join('/')}`);
  }
  return out;
}

test('every required local script, stylesheet, font and icon is in the service worker shell', () => {
  const shell = new Set(shellPaths());
  const required = new Set();
  const pages = ['/index.html', '/login.html', '/dashboard.html', '/privacy.html', '/leaderboard.html', '/about.html', '/help/why-is-my-playtime-wrong.html', '/contact.html', '/changelog.html', '/404.html', '/how-detection-works.html', '/head-to-head.html', '/roadmap.html', '/open-source.html', '/steam-backlog-calculator.html', '/burn-rate-calculator.html', '/compare.html'];
  for (const page of pages) {
    const html = readWeb(page);
    for (const match of html.matchAll(/<script[^>]+src="(\/[^"#?]+)"/g)) required.add(match[1]);
    for (const match of html.matchAll(/<link[^>]+href="(\/[^"#?]+)"[^>]*>/g)) {
      const tag = match[0];
      if (/rel="(?:stylesheet|icon|apple-touch-icon|preload)"/.test(tag)) required.add(match[1]);
    }
  }
  const css = readWeb('/css/site.css');
  for (const match of css.matchAll(/url\(['"]?(\/[^'")]+)['"]?\)/g)) required.add(match[1]);
  const manifest = JSON.parse(readWeb('/manifest.webmanifest'));
  for (const icon of manifest.icons) required.add(icon.src);
  for (const name of readdirSync(webUrl('/js/hashed'))) {
    if (!name.endsWith('.js')) continue;
    const js = readWeb(`/js/hashed/${name}`);
    for (const match of js.matchAll(/from\s*['"]\.\/([^'"]+)['"]/g)) required.add(`/js/hashed/${match[1]}`);
  }
  for (const path of required) {
    assert.ok(shell.has(path), `SHELL is missing ${path}`);
  }
});

test('every image under web/assets/img is referenced by a page, stylesheet, script, manifest or worker', () => {
  const imgDir = fileURLToPath(webUrl('/assets/img'));
  const files = walk(imgDir);
  assert.ok(files.length > 0, 'no images found');
  const sources = [
    ...['/index.html', '/login.html', '/dashboard.html', '/privacy.html', '/leaderboard.html', '/about.html', '/help/why-is-my-playtime-wrong.html', '/contact.html', '/changelog.html', '/404.html', '/how-detection-works.html', '/head-to-head.html', '/roadmap.html', '/open-source.html', '/steam-backlog-calculator.html', '/burn-rate-calculator.html', '/compare.html'].map(readWeb),
    readWeb('/css/site.css'),
    readWeb('/manifest.webmanifest'),
    readWeb('/sw.js'),
    ...readdirSync(webUrl('/js')).filter((name) => name.endsWith('.js')).map((name) => readWeb(`/js/${name}`)),
  ].join('\n');
  for (const path of files) {
    assert.ok(sources.includes(`/assets/img${path}`), `unreferenced image /assets/img${path}`);
  }
});

test('media and icons have a 30-day cache lifetime while CSS, JS and sw.js revalidate', () => {
  const headers = readWeb('/_headers');
  for (const path of ['/assets/img/*', '/assets/video/*', '/assets/icons/*', '/assets/icon-192.png', '/assets/icon-256.png', '/assets/icon-512.png', '/assets/icon.svg', '/favicon.ico', '/apple-touch-icon.png']) {
    const start = headers.indexOf(`${path}\n`);
    assert.notEqual(start, -1, `missing header block ${path}`);
    const next = headers.indexOf('\n\n', start);
    const block = headers.slice(start, next === -1 ? undefined : next);
    assert.match(block, /Cache-Control:\s*public,\s*max-age=2592000/);
  }
  assert.match(headers, /\/sw\.js\n\s+Cache-Control:\s*no-cache/);
  assert.match(headers, /\/\*\.html\n\s+Cache-Control:\s*public,\s*max-age=0,\s*must-revalidate/);
  assert.match(headers, /\/css\/hashed\/\*\n\s+Cache-Control:\s*public,\s*max-age=31536000,\s*immutable/);
  assert.match(headers, /\/js\/hashed\/\*\n\s+Cache-Control:\s*public,\s*max-age=31536000,\s*immutable/);
  assert.doesNotMatch(headers, /\/css\/\*|\/js\/\*/);
});

test('the icon script writes the 256px web favicon too', () => {
  const script = readFileSync(new URL('../scripts/gen_icon.py', import.meta.url), 'utf8');
  assert.match(script, /for px in \(192, 256, 512\):/);
  assert.match(script, /icon-256\.png/);
});

test('the launch film has an English captions track, no music credit on the site, and a 36 second VTT file', () => {
  const html = readWeb('/index.html');
  assert.match(html, /<track kind="captions" src="\/assets\/video\/gamehours-film\.vtt" srclang="en" label="English" default>/);
  assert.match(html, /Thirty-six seconds of Game Hours\./);
  assert.doesNotMatch(html, /36 seconds, 1080p|if it does not play here/i);
  assert.doesNotMatch(html, /incompetech|Somewhere Sunny|Kevin MacLeod|CC BY/i);
  assert.doesNotMatch(html, /Forty-six|forty-six|46 seconds/);
  const vtt = readWeb('/assets/video/gamehours-film.vtt');
  assert.match(vtt, /^WEBVTT/);
  assert.match(vtt, /00:00:36\.000/);
  assert.match(vtt, /00:57:45/);
  assert.doesNotMatch(vtt, /\[Music\]|incompetech|Kevin MacLeod|CC BY|NOTE/i);
});

test('the launch film file is a 36 second MP4 and the poster is a real WebP', () => {
  const mp4 = readFileSync(webUrl('/assets/video/gamehours-film.mp4'));
  assert.equal(mp4.toString('ascii', 4, 8), 'ftyp');
  const mvhd = mp4.indexOf(Buffer.from('mvhd'));
  assert.ok(mvhd > 0, 'MP4 must have a movie header');
  const version = mp4[mvhd + 4];
  const timescale = version === 1 ? mp4.readUInt32BE(mvhd + 24) : mp4.readUInt32BE(mvhd + 16);
  const duration = version === 1 ? Number(mp4.readBigUInt64BE(mvhd + 28)) : mp4.readUInt32BE(mvhd + 20);
  assert.equal(duration / timescale, 36);
  const poster = readFileSync(webUrl('/assets/video/gamehours-film-poster.webp'));
  assert.equal(poster.toString('ascii', 0, 4), 'RIFF');
  assert.equal(poster.toString('ascii', 8, 12), 'WEBP');
  assert.ok(poster.length > 10000, 'poster must hold the real frame');
});

test('old screenshot URLs redirect to the versioned replacements', () => {
  const lines = readWeb('/_redirects').split(/\r?\n/).filter((line) => line.trim() && !line.startsWith('#'));
  const rules = new Map();
  for (const line of lines) {
    const [from, to, code] = line.trim().split(/\s+/);
    if (from.startsWith('/dashboard/')) {
      assert.equal(code, '200', `${from} serves the dashboard shell`);
      assert.equal(to, '/dashboard', `${from} rewrite target uses the clean page URL`);
      assert.ok(existsSync(webUrl('/dashboard.html')), 'dashboard shell exists');
      continue;
    }
    assert.equal(code, '301', `${from} must use a permanent redirect`);
    assert.ok(existsSync(webUrl(to)), `${from} target ${to} must exist`);
    assert.equal(existsSync(webUrl(from)), false, `${from} old file must be deleted`);
    rules.set(from, to);
  }
  const families = [
    ['/assets/img/headers/01-live-timer', '/assets/img/shots/dashboard-phone-light-2026-12-20.webp'],
    ['/assets/img/headers/02-weekly-hours', '/assets/img/shots/dashboard-desktop-light-2026-12-20.webp'],
    ['/assets/img/headers/03-game-library', '/assets/img/shots/dashboard-desktop-dark-2026-12-20.webp'],
    ['/assets/img/headers/04-not-a-game', '/assets/img/shots/dashboard-phone-dark-2026-12-20.webp'],
    ['/assets/img/headers/05-phone-sync', '/assets/img/shots/login-desktop-light-2026-12-20.webp'],
  ];
  for (const [prefix, target] of families) {
    for (const suffix of ['', '-480', '-800', '-1200']) {
      assert.equal(rules.get(`${prefix}${suffix}.webp`), target, `${prefix}${suffix}.webp redirect`);
    }
  }
  const oldApp = ['settings', 'phone-signin-qr', 'dashboard-this-week', 'dashboard-stats-week', 'dashboard-rhythm', 'manual-session'];
  for (const name of oldApp) {
    assert.ok(rules.get(`/assets/img/app/${name}.webp`)?.startsWith('/assets/img/app/'), `${name}.webp redirect`);
  }
  assert.equal(rules.get('/assets/img/app/dashboard-stats-week.webp'), '/assets/img/app/dashboard-kpis-2026-12.webp');
  assert.equal(rules.get('/assets/img/pwa/dashboard-narrow.png'), '/assets/img/pwa/dashboard-narrow-2026-12-20.png');
  assert.equal(rules.get('/assets/img/pwa/dashboard-wide.png'), '/assets/img/pwa/dashboard-wide-2026-12-20.png');
  const replacedShots = {
    '/assets/img/shots/dashboard-desktop-dark-2026-12.webp': '/assets/img/shots/dashboard-desktop-dark-2026-12-20.webp',
    '/assets/img/shots/dashboard-desktop-light-2026-12.webp': '/assets/img/shots/dashboard-desktop-light-2026-12-20.webp',
    '/assets/img/shots/dashboard-phone-dark-2026-12.webp': '/assets/img/shots/dashboard-phone-dark-2026-12-20.webp',
    '/assets/img/shots/dashboard-phone-light-2026-12.webp': '/assets/img/shots/dashboard-phone-light-2026-12-20.webp',
    '/assets/img/shots/login-desktop-light-2026-12.webp': '/assets/img/shots/login-desktop-light-2026-12-20.webp',
    '/assets/img/pwa/dashboard-narrow-2026-12.png': '/assets/img/pwa/dashboard-narrow-2026-12-20.png',
    '/assets/img/pwa/dashboard-wide-2026-12.png': '/assets/img/pwa/dashboard-wide-2026-12-20.png',
  };
  for (const [from, to] of Object.entries(replacedShots)) {
    assert.equal(rules.get(from), to, `${from} replaced screenshot redirect`);
  }
  for (const name of ['social', 'about', 'contact', 'privacy', 'leaderboard']) {
    assert.equal(rules.get(`/assets/img/${name}-card.jpg`), `/assets/img/${name}-card-2026-12.jpg`, `${name} card redirect`);
    assert.equal(existsSync(webUrl(`/assets/img/${name}-card-2026-12.jpg`)), true, `${name} card replacement exists`);
  }
});

test('the landing page shows no capture notes near the screenshots or the video', () => {
  const html = readWeb('/index.html');
  assert.doesNotMatch(html, /Real captures/i);
  assert.doesNotMatch(html, /Data shown/i);
  assert.doesNotMatch(html, /taken on 19 December 2026|taken on 20 December 2026/i);
  assert.doesNotMatch(html, /scaled to fit the page/i);
  assert.doesNotMatch(html, /No mockups|no edited data/i);
  assert.doesNotMatch(html, /Manual session: play a game that is not tracked automatically\./);
  assert.doesNotMatch(html, /captured from Game Hours/i);
  assert.doesNotMatch(html, /shots__note/);
  assert.doesNotMatch(html, /3D phone mockups/);
  assert.doesNotMatch(html, /sketchfab\.com/);
  assert.ok(html.includes('src="/assets/img/app/manual-session-2026-12.webp"'), 'manual session screenshot stays');
  assert.match(html, /alt="Game Hours Now playing screen with a Start a session by hand card/, 'manual session alt text stays');
  assert.match(html, /<a href="\/assets\/video\/gamehours-film\.mp4">Open the video file<\/a>/, 'open-file link stays');
  const css = readWeb('/css/site.css');
  assert.doesNotMatch(css, /\.shots__note/);
});

test('the landing page shows the new dashboard screenshots at their real size', () => {
  const html = readWeb('/index.html');
  const shots = [
    ['/assets/img/shots/dashboard-desktop-light-2026-12-20.webp', 1280, 800],
    ['/assets/img/shots/dashboard-desktop-dark-2026-12-20.webp', 1280, 800],
    ['/assets/img/shots/dashboard-phone-light-2026-12-20.webp', 780, 488],
    ['/assets/img/shots/dashboard-phone-dark-2026-12-20.webp', 780, 488],
    ['/assets/img/shots/login-desktop-light-2026-12-20.webp', 1280, 800],
    ['/assets/img/shots/dashboard-library-desktop-light-2026-12-20.webp', 1280, 800],
    ['/assets/img/shots/dashboard-rhythm-desktop-dark-2026-12-20.webp', 1280, 800],
  ];
  for (const [src, width, height] of shots) {
    assert.ok(html.includes(`src="${src}"`), src);
    assert.ok(html.includes(`width="${width}" height="${height}"`), `${src} size`);
    const bytes = readFileSync(webUrl(src));
    assert.equal(bytes.toString('ascii', 0, 4), 'RIFF', src);
    assert.equal(bytes.toString('ascii', 8, 12), 'WEBP', src);
  }
});

test('the landing page shows the six real app screenshots at their real size', () => {
  const html = readWeb('/index.html');
  const shots = [
    ['/assets/img/app/settings-2026-12.webp', 1440, 900],
    ['/assets/img/app/phone-signin-qr-2026-12.webp', 448, 552],
    ['/assets/img/app/dashboard-this-week-2026-12.webp', 222, 232],
    ['/assets/img/app/dashboard-kpis-2026-12.webp', 1168, 122],
    ['/assets/img/app/dashboard-rhythm-2026-12.webp', 1033, 352],
    ['/assets/img/app/manual-session-2026-12.webp', 1166, 392],
  ];
  for (const [src, width, height] of shots) {
    assert.ok(html.includes(`src="${src}"`), src);
    assert.ok(html.includes(`width="${width}" height="${height}"`), `${src} size`);
    const bytes = readFileSync(webUrl(src));
    assert.equal(bytes.toString('ascii', 0, 4), 'RIFF', src);
    assert.equal(bytes.toString('ascii', 8, 12), 'WEBP', src);
  }
});

test('the film section keeps the open-file link and shows no music credit', () => {
  const html = readWeb('/index.html');
  assert.match(html, /<a href="\/assets\/video\/gamehours-film\.mp4">Open the video file<\/a>/);
  assert.doesNotMatch(html, /Music:|Somewhere Sunny|Kevin MacLeod|incompetech|CC BY/i);
});

test('every page shows the footer credit', () => {
  for (const page of ['/index.html', '/login.html', '/dashboard.html', '/privacy.html', '/leaderboard.html', '/about.html', '/help/why-is-my-playtime-wrong.html', '/contact.html', '/changelog.html', '/404.html', '/how-detection-works.html', '/head-to-head.html', '/roadmap.html', '/open-source.html', '/steam-backlog-calculator.html', '/burn-rate-calculator.html', '/compare.html']) {
    assert.match(readWeb(page), /Made by Parth and Aaradhya/, page);
  }
});
