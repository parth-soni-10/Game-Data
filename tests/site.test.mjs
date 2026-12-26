// Tests for the landing download button: the native link starts at once, the
// click count is sent in the background, and a second click while the first
// count request is still running is ignored.
// Run with: node --test tests/site.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const source = readFileSync(new URL('../web/js/site.js', import.meta.url), 'utf8');

function element(extra = {}) {
  const attrs = new Map();
  const classes = new Set();
  return {
    hidden: false,
    textContent: '',
    listeners: new Map(),
    addEventListener(type, fn) {
      this.listeners.set(type, fn);
    },
    setAttribute(name, value) {
      attrs.set(name, String(value));
    },
    removeAttribute(name) {
      attrs.delete(name);
    },
    hasAttribute(name) {
      return attrs.has(name);
    },
    getAttribute(name) {
      return attrs.has(name) ? attrs.get(name) : null;
    },
    classList: {
      add(name) {
        classes.add(name);
      },
      remove(name) {
        classes.delete(name);
      },
      contains(name) {
        return classes.has(name);
      },
    },
    ...extra,
  };
}

function richElement(extra = {}) {
  const attrs = new Map();
  const el = {
    className: '',
    hidden: false,
    children: [],
    _text: '',
    setAttribute(name, value) { attrs.set(name, String(value)); },
    getAttribute(name) { return attrs.has(name) ? attrs.get(name) : null; },
    append(...nodes) { this.children.push(...nodes); },
    appendChild(node) { this.children.push(node); return node; },
    ...extra,
  };
  Object.defineProperty(el, 'textContent', {
    get() { return el._text + el.children.map((child) => child.textContent).join(''); },
    set(value) {
      el._text = String(value);
      if (value === '') el.children = [];
    },
  });
  return el;
}

function deferred() {
  let resolve;
  const promise = new Promise((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

const BAKED_RELEASE = 'Version: v2.18.0-build.230 · Release date: 25 Dec 2026 · Signature: unsigned';

function runSite({ getFails = false, releaseFails = false, release = null, baked = BAKED_RELEASE, releaseDom = false } = {}) {
  const label = element({ textContent: 'Download for Windows' });
  const button = element({
    href: 'https://example.test/gamehours.exe',
    querySelector: () => label,
  });
  const counter = element({ hidden: false });
  const releaseInfo = releaseDom
    ? richElement({ hidden: false, textContent: baked })
    : element({ hidden: false, textContent: baked });
  const releaseData = release || {
    tag_name: 'v2.7.0-build.155',
    published_at: '2026-12-19T23:17:13Z',
    body: 'Automated Windows build from main. Code signature: unsigned.',
  };
  const fetches = [];
  const post = deferred();

  const document = {
    body: { appendChild() {} },
    getElementById(id) {
      return { download: button, 'download-count': counter, 'release-info': releaseInfo }[id] || null;
    },
    querySelector() {
      return null;
    },
    querySelectorAll() {
      return [];
    },
  };
  if (releaseDom) {
    document.createElement = (tag) => richElement({ tagName: String(tag).toUpperCase() });
    document.createTextNode = (text) => ({ nodeType: 3, textContent: String(text) });
  }
  const window = {
    matchMedia: () => ({ matches: true }),
  };
  const sandbox = {
    window,
    document,
    fetch: async (url, init) => {
      fetches.push({ url, method: init.method, keepalive: init.keepalive, headers: init.headers });
      if (url === '/api/release') {
        if (releaseFails) return { ok: false, status: 502, json: async () => ({ error: 'unavailable' }) };
        return { ok: true, status: 200, json: async () => releaseData };
      }
      if (init.method === 'POST') {
        const body = await post.promise;
        return { ok: true, status: 200, json: async () => body };
      }
      if (getFails) return { ok: false, status: 500, json: async () => ({}) };
      return { ok: true, status: 200, json: async () => ({ downloads: 42 }) };
    },
    AbortController,
    cancelAnimationFrame() {},
    setTimeout,
    clearTimeout,
    Intl,
    console,
  };
  vm.runInNewContext(source, sandbox, { filename: 'site.js' });
  const click = () => {
    const event = {
      metaKey: false,
      ctrlKey: false,
      shiftKey: false,
      altKey: false,
      button: 0,
      defaultPrevented: false,
      preventDefault() {
        this.defaultPrevented = true;
      },
    };
    button.listeners.get('click')(event);
    return event;
  };
  const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
  return { button, counter, releaseInfo, label, fetches, post, click, settle };
}

test('the home download area explains the unsigned-build warning and links the hash and report pages', () => {
  const html = readFileSync(new URL('../web/index.html', import.meta.url), 'utf8');
  const note = html.match(/<p class="hero__note">([\s\S]*?)<\/p>/)?.[1] || '';
  assert.match(note, /Portable app/);
  assert.match(note, /Windows SmartScreen or antivirus software may warn/);
  assert.match(note, /not code signed/);
  assert.match(note, /real Game Hours build/);
  assert.match(note, /compare its hash/);
  assert.match(note, /false positive/);
  assert.match(
    note,
    /href="https:\/\/github\.com\/parth-soni-10\/Game-Data\/releases\/latest\/download\/gamehours-windows-x64\.sha256"[^>]*>SHA-256 file<\/a>/,
  );
  assert.match(note, /href="\/contact"[^>]*>contact page<\/a>/);
  assert.match(note, /href="https:\/\/github\.com\/parth-soni-10\/Game-Data\/issues"[^>]*>GitHub<\/a>/);
  const download = html.indexOf('id="download"');
  const noteAt = html.indexOf('class="hero__note"');
  const shot = html.indexOf('<figure class="hero__shot">');
  assert.ok(download !== -1 && download < noteAt && noteAt < shot, 'note sits next to the download button');
});

test('the content security policy allows IGDB and Steam poster images', () => {
  const headers = readFileSync(new URL('../web/_headers', import.meta.url), 'utf8');
  const csp = headers.split('\n').find((line) => line.includes('Content-Security-Policy'));
  assert.ok(csp, 'CSP header missing');
  const imgSrc = csp.match(/img-src([^;]+)/);
  assert.ok(imgSrc, 'img-src missing');
  assert.match(imgSrc[1], /https:\/\/images\.igdb\.com/);
  assert.match(imgSrc[1], /https:\/\/cdn\.cloudflare\.steamstatic\.com/);
  const connectSrc = csp.match(/connect-src([^;]+)/);
  assert.ok(connectSrc, 'connect-src missing');
  assert.match(connectSrc[1], /https:\/\/api\.github\.com/);
  const privacy = readFileSync(new URL('../web/privacy.html', import.meta.url), 'utf8');
  assert.match(privacy, /Poster search[^<]*Steam[^<]*store search[^<]*IGDB/);
});

test('the content security policy allows the Cloudflare Web Analytics beacon without loosening other rules', () => {
  const headers = readFileSync(new URL('../web/_headers', import.meta.url), 'utf8');
  const csp = headers.split('\n').find((line) => line.includes('Content-Security-Policy'));
  assert.ok(csp, 'CSP header missing');
  const scriptSrc = csp.match(/script-src([^;]+)/);
  assert.ok(scriptSrc, 'script-src missing');
  assert.match(scriptSrc[1], /https:\/\/static\.cloudflareinsights\.com/);
  assert.doesNotMatch(scriptSrc[1], /unsafe-inline|unsafe-eval|\*/);
  const connectSrc = csp.match(/connect-src([^;]+)/);
  assert.ok(connectSrc, 'connect-src missing');
  assert.match(connectSrc[1], /https:\/\/api\.github\.com/);
  assert.match(connectSrc[1], /https:\/\/cloudflareinsights\.com/);
  assert.match(csp, /default-src 'self'/);
  assert.match(csp, /worker-src 'self'/);
  assert.match(csp, /base-uri 'none'/);
  assert.match(csp, /form-action 'self' https:\/\/github\.com/);
  assert.match(csp, /frame-ancestors 'none'/);
});

test('privacy and about disclose Cloudflare Web Analytics and do not claim the site has no analytics', () => {
  for (const file of ['../web/privacy.html', '../web/about.html']) {
    const html = readFileSync(new URL(file, import.meta.url), 'utf8');
    assert.match(html, /Cloudflare Web Analytics/);
    assert.match(html, /static\.cloudflareinsights\.com/);
    assert.match(html, /without cookies/);
    assert.doesNotMatch(html, /no analytics/i);
    assert.doesNotMatch(html, /no third-party scripts/i);
  }
  const llms = readFileSync(new URL('../web/llms.txt', import.meta.url), 'utf8');
  assert.match(llms, /Cloudflare Web Analytics/);
  assert.doesNotMatch(llms, /no analytics/i);
});

test('privacy lists all local data files and login explains how to find or reset the key', () => {
  const privacy = readFileSync(new URL('../web/privacy.html', import.meta.url), 'utf8');
  for (const file of [
    'sessions.db',
    'sessions.json',
    'config.json',
    'games.json',
    'posters.json',
    'window.json',
    'active_sessions.json',
    'active_manual.json',
    'upload_queue.json',
    'upload_deleted_games.json',
    'identity.json',
    'covers/',
    'backups/',
    'logs/',
  ]) {
    assert.ok(privacy.includes(`<code>${file}</code>`), `privacy page must list ${file}`);
  }
  assert.match(privacy, /Settings → Web sign-in/);
  assert.match(privacy, /Local-only mode is off by default for new installs/);
  assert.doesNotMatch(privacy, /Local-only mode is on by default/);

  const login = readFileSync(new URL('../web/login.html', import.meta.url), 'utf8');
  assert.match(login, /Settings → Web sign-in/);
  assert.match(login, /Copy key/);
  assert.match(login, /reset the key/i);
  assert.match(login, /old key stops working/);
});

test('the hero shows a labelled download count and the latest release line', async () => {
  const page = runSite();
  await page.settle();
  assert.equal(page.counter.textContent, 'Downloads: 42');
  assert.equal(page.releaseInfo.textContent, 'Version: v2.7.0-build.155 · Release date: 19 Dec 2026 · Signature: unsigned');
  const releaseCall = page.fetches.find((call) => call.url === '/api/release');
  assert.ok(releaseCall, 'the release line reads the site endpoint');
  assert.equal(releaseCall.method, 'GET');
  assert.equal(releaseCall.headers.accept, 'application/json');
  assert.equal(page.fetches.some((call) => String(call.url).includes('api.github.com')), false, 'the browser never calls GitHub directly');
});

test('the release line keeps each item and its dot in one unbreakable span', async () => {
  const page = runSite({ releaseDom: true });
  await page.settle();
  const el = page.releaseInfo;
  assert.equal(el.textContent, 'Version: v2.7.0-build.155 · Release date: 19 Dec 2026 · Signature: unsigned');
  const items = el.children.filter((child) => child.className === 'hero__release-item');
  assert.equal(items.length, 3, 'version, release date and signature are separate items');
  assert.equal(items[0].textContent, 'Version: v2.7.0-build.155 ·');
  assert.equal(items[1].textContent, 'Release date: 19 Dec 2026 ·');
  assert.equal(items[2].textContent, 'Signature: unsigned');
  for (const item of items.slice(0, 2)) {
    const dot = item.children.find((child) => child.className === 'hero__release-sep');
    assert.ok(dot, 'the separator dot lives inside the item before it');
    assert.equal(dot.textContent, ' ·');
    assert.equal(dot.getAttribute('aria-hidden'), 'true');
  }
  assert.equal(items[2].children.length, 0, 'the last item has no trailing dot');
  assert.equal(el.children.filter((child) => child.nodeType === 3 && child.textContent === ' ').length, 2, 'spaces between items are the only break points');
});

test('the release line reports a signed build when the release notes say signed', async () => {
  const page = runSite({
    release: {
      tag_name: 'v2.7.0-build.160',
      published_at: '2026-12-20T01:05:00Z',
      body: 'Automated Windows build from main. Code signature: signed.',
    },
  });
  await page.settle();
  assert.equal(page.releaseInfo.textContent, 'Version: v2.7.0-build.160 · Release date: 20 Dec 2026 · Signature: signed');
});

test('a release without a signature statement does not invent one', async () => {
  const page = runSite({
    release: { tag_name: 'v2.7.0-build.155', published_at: '2026-12-20T01:05:00Z', body: 'Automated Windows build.' },
  });
  await page.settle();
  assert.equal(page.releaseInfo.textContent, 'Version: v2.7.0-build.155 · Release date: 20 Dec 2026 · Signature: not stated');
});

test('a release answer with a bad date keeps the baked deploy-time fallback', async () => {
  const page = runSite({
    release: { tag_name: 'v2.7.0-build.155', published_at: 'not a date', body: 'Automated Windows build.' },
  });
  await page.settle();
  assert.equal(page.releaseInfo.textContent, BAKED_RELEASE);
});

test('a click starts the native download at once and counts it in the background', async () => {
  const page = runSite();
  await page.settle();
  assert.equal(page.counter.textContent, 'Downloads: 42');

  const first = page.click();
  assert.equal(first.defaultPrevented, false, 'the native download link must not be blocked');
  assert.equal(page.fetches.filter((call) => call.method === 'POST').length, 1);
  const postCall = page.fetches.find((call) => call.method === 'POST');
  assert.equal(postCall.url, '/api/downloads');
  assert.equal(postCall.keepalive, true);
  assert.equal(postCall.headers.accept, 'application/json');
  assert.equal(postCall.headers['content-type'], 'application/json');

  const second = page.click();
  assert.equal(second.defaultPrevented, false, 'a rapid second click still starts the native download');
  assert.equal(page.fetches.filter((call) => call.method === 'POST').length, 1);

  page.post.resolve({ downloads: 43 });
  await page.settle();
  await page.settle();
  assert.equal(page.counter.textContent, 'Downloads: 43');
  assert.equal(page.counter.hidden, false);

  const third = page.click();
  assert.equal(third.defaultPrevented, false, 'the guard clears after the count request');
  assert.equal(page.fetches.filter((call) => call.method === 'POST').length, 2);
});

test('a failed release request keeps the baked fallback while a failed count says unavailable', async () => {
  const page = runSite({ getFails: true, releaseFails: true });
  await page.settle();
  assert.equal(page.counter.textContent, 'Downloads: unavailable');
  assert.equal(page.counter.hidden, false);
  assert.equal(page.releaseInfo.textContent, BAKED_RELEASE);
  assert.doesNotMatch(page.releaseInfo.textContent, /unavailable/i);
});

test('a count of one keeps the same labelled format', async () => {
  const page = runSite();
  await page.settle();
  page.post.resolve({ downloads: 1 });
  page.click();
  await page.settle();
  await page.settle();
  assert.equal(page.counter.textContent, 'Downloads: 1');
});
