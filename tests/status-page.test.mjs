// Status page client, markup and discovery checks.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { SITEMAP_PAGES } from '../scripts/stamp-sitemap.mjs';
import {
  formatStatusTime,
  initStatusPage,
  releaseStatusText,
  renderStatusData,
  statusSummaryText,
} from '../web/js/status.js';

const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const html = read('web/status.html');
const ASSET_URL = 'https://github.com/parth-soni-10/Game-Data/releases/download/v2.21.0-build.276/gamehours-windows-x64.exe';
const RELEASE_URL = 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.21.0-build.276';

class El {
  constructor(tag = 'div') {
    this.tagName = tag.toUpperCase();
    this.children = [];
    this.hidden = false;
    this.className = '';
    this._text = '';
    this.listeners = {};
    this.attrs = {};
    this.href = '';
    const classes = new Set();
    this.classList = {
      add: (...names) => { for (const name of names) classes.add(name); },
      remove: (...names) => { for (const name of names) classes.delete(name); },
      contains: (name) => classes.has(name),
      toggle: (name, force) => {
        const on = force === undefined ? !classes.has(name) : Boolean(force);
        if (on) classes.add(name); else classes.delete(name);
        return on;
      },
    };
  }
  get textContent() { return this._text; }
  set textContent(value) {
    this._text = String(value ?? '');
    if (this._text === '') this.children = [];
  }
  appendChild(child) { this.children.push(child); return child; }
  setAttribute(key, value) { this.attrs[key] = String(value); }
  getAttribute(key) { return this.attrs[key] ?? null; }
  removeAttribute(key) { delete this.attrs[key]; }
  addEventListener(type, fn) { this.listeners[type] = fn; }
}

function fakeDoc() {
  const ids = ['status-loading', 'status-error', 'status-content', 'status-summary', 'status-list', 'status-release-text', 'status-release-link', 'status-checked', 'status-retry', 'status-error-text'];
  const els = Object.fromEntries(ids.map((id) => [id, new El()]));
  for (const id of ids) els[id].id = id;
  els['status-loading'].hidden = false;
  els['status-error'].hidden = true;
  els['status-content'].hidden = true;
  els['status-release-link'].hidden = true;
  return {
    els,
    doc: {
      getElementById: (id) => els[id] || null,
      createElement: (tag) => new El(tag),
    },
  };
}

const GOOD_STATUS = {
  ok: true,
  checkedAt: '2026-12-28T12:00:00.000Z',
  release: {
    tag: 'v2.21.0-build.276',
    publishedAt: '2026-12-28T03:04:55.000Z',
    url: RELEASE_URL,
    downloadUrl: ASSET_URL,
    assetName: 'gamehours-windows-x64.exe',
    sha256: 'a'.repeat(64),
    source: 'github',
  },
  components: {
    site: { ok: true, detail: 'Website responded with HTTP 200' },
    dashboard: { ok: true, detail: 'Dashboard page and summary API responded (HTTP 200 and 405)' },
    download: { ok: true, detail: 'gamehours-windows-x64.exe answered HTTP 200', url: ASSET_URL },
  },
};

test('the status page has honest markup, discovery links and a hashed module script', () => {
  assert.match(html, /<title>Game Hours status: site, dashboard and download<\/title>/);
  assert.match(html, /<meta name="description" content="[^"]{130,160}">/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours\.pages\.dev\/status">/);
  assert.match(html, /<h1>Game Hours status<\/h1>/);
  assert.match(html, /id="status-summary" role="status" aria-live="polite"/);
  assert.match(html, /id="status-list" role="list" aria-label="Service availability"/);
  assert.match(html, /id="status-release-text"/);
  assert.match(html, /id="status-release-link"/);
  assert.match(html, /id="status-checked"/);
  assert.match(html, /id="status-retry"/);
  assert.match(html, /<script type="module" src="\/js\/hashed\/status\.[0-9a-f]{12}\.js"><\/script>/);
  assert.match(html, /href="\/releases"/);
  assert.match(html, /href="\/changelog"/);
  assert.ok(SITEMAP_PAGES.some((entry) => entry.loc === 'https://gamehours.pages.dev/status' && entry.file === 'web/status.html'));
  assert.match(read('web/sitemap.xml'), /<loc>https:\/\/gamehours\.pages\.dev\/status<\/loc>/);
  assert.match(read('web/llms.txt'), /https:\/\/gamehours\.pages\.dev\/status/);
  assert.match(read('web/help/updates.html'), /href="\/status"/);
});

test('status formatting and summary text stay plain and honest', () => {
  assert.equal(formatStatusTime('not-a-date'), '');
  assert.match(formatStatusTime('2026-12-28T03:04:55Z'), /2026/);
  assert.equal(statusSummaryText(GOOD_STATUS), 'All checked services are available.');
  assert.equal(statusSummaryText({ ok: false }), 'One or more checked services are unavailable right now.');
  assert.match(releaseStatusText(GOOD_STATUS.release), /Last release: v2\.21\.0-build\.276 published /);
  assert.equal(releaseStatusText(null), 'Last release publish time is not available right now.');
  assert.match(releaseStatusText({ tag: 'v1', publishedAt: '2026-12-28T03:04:55Z', source: 'baked' }), /release\.json fallback/);
});

test('the status page renders real checks, release publish time and safe download/release links', async () => {
  const { els, doc } = fakeDoc();
  const calls = [];
  const result = await initStatusPage(doc, async (url, init) => {
    calls.push({ url, init });
    return { ok: true, status: 200, json: async () => GOOD_STATUS };
  });
  assert.equal(result.ok, true);
  assert.equal(calls[0].url, '/api/status');
  assert.equal(calls[0].init.headers.accept, 'application/json');
  assert.equal(calls[0].init.cache, 'no-store');
  assert.equal(els['status-loading'].hidden, true);
  assert.equal(els['status-error'].hidden, true);
  assert.equal(els['status-content'].hidden, false);
  assert.equal(els['status-summary'].textContent, 'All checked services are available.');
  assert.equal(els['status-summary'].classList.contains('is-ok'), true);
  const items = els['status-list'].children;
  assert.equal(items.length, 3);
  assert.equal(items[0].className, 'status-item is-ok');
  assert.equal(items[0].children[0].children[0].textContent, 'Website');
  assert.equal(items[0].children[0].children[1].textContent, 'Operational');
  assert.equal(items[0].children[1].textContent, 'Website responded with HTTP 200');
  assert.equal(items[1].children[0].children[0].textContent, 'Web dashboard');
  assert.equal(items[2].children[0].children[0].textContent, 'Windows download');
  const downloadLink = items[2].children[2];
  assert.equal(downloadLink.href, ASSET_URL);
  assert.equal(downloadLink.getAttribute('rel'), 'noopener noreferrer');
  assert.match(els['status-release-text'].textContent, /v2\.21\.0-build\.276/);
  assert.equal(els['status-release-link'].hidden, false);
  assert.equal(els['status-release-link'].href, RELEASE_URL);
  assert.match(els['status-release-link'].textContent, /Read the v2\.21\.0-build\.276 release notes/);
  assert.match(els['status-checked'].textContent, /^Checked .*Refreshes each time this page loads\.$/);
});

test('unavailable components, unsafe URLs and failed loads show no fake green state', async () => {
  const { els, doc } = fakeDoc();
  const bad = {
    ok: false,
    checkedAt: '2026-12-28T12:00:00.000Z',
    release: null,
    components: {
      site: { ok: false, detail: 'Website answered HTTP 503' },
      dashboard: { ok: true, detail: 'Dashboard page and summary API responded' },
      download: { ok: false, detail: 'Download answered HTTP 503', url: 'javascript:alert(1)' },
    },
  };
  assert.equal(renderStatusData(doc, bad), true);
  assert.equal(els['status-summary'].textContent, 'One or more checked services are unavailable right now.');
  assert.equal(els['status-summary'].classList.contains('is-bad'), true);
  const items = els['status-list'].children;
  assert.equal(items[0].className, 'status-item is-bad');
  assert.equal(items[0].children[0].children[1].textContent, 'Unavailable');
  assert.equal(items[1].className, 'status-item is-ok');
  assert.equal(items[2].className, 'status-item is-bad');
  assert.equal(items[2].children.length, 2, 'unsafe download URL gets no link');
  assert.equal(els['status-release-text'].textContent, 'Last release publish time is not available right now.');
  assert.equal(els['status-release-link'].hidden, true);

  const failed = fakeDoc();
  const failedResult = await initStatusPage(failed.doc, async () => ({ ok: false, status: 502, json: async () => ({}) }));
  assert.deepEqual(failedResult, { ok: false, error: 'unavailable' });
  assert.equal(failed.els['status-loading'].hidden, true);
  assert.equal(failed.els['status-error'].hidden, false);
  assert.equal(failed.els['status-content'].hidden, true);
  assert.equal(typeof failed.els['status-retry'].listeners.click, 'function');

  const offline = fakeDoc();
  const offlineResult = await initStatusPage(offline.doc, null);
  assert.deepEqual(offlineResult, { ok: false, error: 'offline' });
  assert.equal(offline.els['status-error'].hidden, false);
});
