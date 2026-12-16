// Tests for the landing download button: a second click while the first click
// is still starting the download is ignored, and the label is put back once.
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

function deferred() {
  let resolve;
  const promise = new Promise((done) => {
    resolve = done;
  });
  return { promise, resolve };
}

function runSite() {
  const label = element({ textContent: 'Download for Windows' });
  const button = element({
    href: 'https://example.test/gamehours.exe',
    querySelector: () => label,
  });
  const counter = element({ hidden: true });
  const downloads = [];
  const fetches = [];
  const post = deferred();

  const document = {
    body: { appendChild() {} },
    getElementById(id) {
      return { download: button, 'download-count': counter }[id] || null;
    },
    querySelector() {
      return null;
    },
    querySelectorAll() {
      return [];
    },
    createElement(tag) {
      assert.equal(tag, 'a');
      return {
        href: '',
        click() {
          downloads.push({ href: this.href, download: this.download });
        },
        setAttribute(name, value) {
          this[name] = String(value);
        },
        remove() {},
      };
    },
  };
  const window = {
    matchMedia: () => ({ matches: true }),
  };
  const sandbox = {
    window,
    document,
    fetch: async (url, init) => {
      fetches.push({ url, method: init.method });
      if (init.method === 'POST') {
        const body = await post.promise;
        return { ok: true, status: 200, json: async () => body };
      }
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
  const click = () => button.listeners.get('click')({
    metaKey: false,
    ctrlKey: false,
    shiftKey: false,
    altKey: false,
    button: 0,
    preventDefault() {},
  });
  const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
  return { button, counter, label, downloads, fetches, post, click, settle };
}

test('a second click on Download while busy does not count or download twice', async () => {
  const page = runSite();
  await page.settle();
  assert.equal(page.counter.textContent, '42 downloads');

  page.click();
  page.click();
  assert.equal(page.fetches.filter((call) => call.method === 'POST').length, 1);
  assert.equal(page.label.textContent, 'Starting download…');
  assert.equal(page.button.classList.contains('is-busy'), true);
  assert.equal(page.button.getAttribute('aria-busy'), 'true');
  assert.equal(page.button.getAttribute('aria-disabled'), 'true');
  assert.equal(page.downloads.length, 0);

  page.post.resolve({ downloads: 43 });
  await page.settle();
  await page.settle();
  assert.equal(page.downloads.length, 1);
  assert.equal(page.downloads[0].href, 'https://example.test/gamehours.exe');
  assert.equal(page.downloads[0].download, '');
  assert.equal(page.label.textContent, 'Download for Windows');
  assert.equal(page.button.classList.contains('is-busy'), false);
  assert.equal(page.button.hasAttribute('aria-busy'), false);
  assert.equal(page.button.hasAttribute('aria-disabled'), false);
  assert.equal(page.counter.textContent, '43 downloads');
});
