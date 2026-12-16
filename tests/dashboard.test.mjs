// Tests for the dashboard client with a small fake DOM and node:vm.
// Run with: node --test tests/dashboard.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const rawSource = readFileSync(new URL('../web/js/dashboard.js', import.meta.url), 'utf8');
const source = rawSource.replace(/^import .*$/m, '');

function makeEl(tag = 'div') {
  let text = '';
  const attrs = new Map();
  const classes = new Set();
  const listeners = new Map();
  const el = {
    tagName: tag.toUpperCase(),
    id: '',
    className: '',
    hidden: false,
    disabled: false,
    title: '',
    type: '',
    href: '',
    download: '',
    isConnected: true,
    children: [],
    style: { setProperty() {} },
    dataset: {},
    focused: false,
    scrolled: false,
    _label: null,
    classList: {
      add(...names) { for (const name of names) classes.add(name); },
      remove(...names) { for (const name of names) classes.delete(name); },
      toggle(name, on) { if (on) classes.add(name); else classes.delete(name); },
      contains(name) { return classes.has(name); },
    },
    addEventListener(type, fn) { listeners.set(type, fn); },
    setAttribute(name, value) { attrs.set(name, String(value)); },
    removeAttribute(name) { attrs.delete(name); },
    getAttribute(name) { return attrs.has(name) ? attrs.get(name) : null; },
    hasAttribute(name) { return attrs.has(name); },
    appendChild(child) { this.children.push(child); return child; },
    querySelector(selector) { return selector === '.btn__text' ? this._label : null; },
    focus() { this.focused = true; },
    scrollIntoView() { this.scrolled = true; },
    click() { const fn = listeners.get('click'); if (fn) fn({ preventDefault() {} }); },
    remove() {},
  };
  Object.defineProperty(el, 'textContent', {
    get() { return text; },
    set(value) {
      text = String(value);
      if (text === '') el.children = [];
    },
  });
  return el;
}

function runDashboard({
  key = 'test-key',
  summary = null,
  status = 200,
  failSummary = false,
  failRule = false,
  confirmResult = true,
} = {}) {
  const ids = [
    'state-loading', 'loading-title', 'state-error', 'error-title', 'error-text', 'retry',
    'state-empty', 'empty-title', 'again', 'view-data', 'profile-name', 'stat-week',
    'stat-week-sr', 'stat-week-note', 'stat-total', 'stat-total-sr', 'truncated-note',
    'bars', 'games', 'games-title', 'sign-out', 'export-week', 'action-note',
  ];
  const els = Object.fromEntries(ids.map((id) => [id, makeEl()]));
  for (const id of ids) els[id].id = id;
  els.retry._label = makeEl('span');
  els.retry._label.textContent = 'Try again';
  els['state-error'].hidden = true;
  els['state-empty'].hidden = true;
  els['view-data'].hidden = true;
  els['truncated-note'].hidden = true;
  els['action-note'].hidden = true;

  const storage = new Map();
  if (key) storage.set('gamehours.key', key);
  const calls = { fetch: [], assign: [], replace: [], confirm: [] };
  const location = {
    assign(url) { calls.assign.push(url); },
    replace(url) { calls.replace.push(url); },
  };
  const localStorage = {
    getItem(name) { return storage.has(name) ? storage.get(name) : null; },
    setItem(name, value) { storage.set(name, String(value)); },
    removeItem(name) { storage.delete(name); },
  };
  const document = {
    activeElement: null,
    body: { appendChild() {} },
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
    createElementNS(_ns, tag) { return makeEl(tag); },
  };
  const window = {
    matchMedia: () => ({ matches: true }),
    confirm(message) {
      calls.confirm.push(message);
      return confirmResult;
    },
  };
  const sandbox = {
    window,
    document,
    location,
    localStorage,
    fetch: async (url, init = {}) => {
      calls.fetch.push({ url, method: init.method || 'GET', body: init.body ? JSON.parse(init.body) : null });
      if (url === '/api/summary') {
        if (failSummary) throw new Error('offline');
        return {
          status,
          ok: status >= 200 && status < 300,
          json: async () => summary,
        };
      }
      if (url === '/api/app-rule') {
        if (failRule) return { status: 500, ok: false, json: async () => ({}) };
        return { status: 200, ok: true, json: async () => ({ ok: true }) };
      }
      return { status: 404, ok: false, json: async () => ({}) };
    },
    AbortController,
    setTimeout,
    clearTimeout,
    requestAnimationFrame() { return 1; },
    cancelAnimationFrame() {},
    performance: { now: () => 0 },
    Intl,
    Blob,
    URL: { createObjectURL: () => 'blob:test', revokeObjectURL() {} },
    weekExportName: () => 'week.json',
    weekExportText: () => '{}',
    console,
  };
  vm.runInNewContext(source, sandbox, { filename: 'dashboard.js' });
  const settle = async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
    await new Promise((resolve) => setTimeout(resolve, 0));
  };
  return { els, calls, storage, settle };
}

const SUMMARY = {
  profile: { name: 'Player' },
  today: '2026-12-16',
  weekStart: '2026-12-14',
  totalSeconds: 3600,
  weekSeconds: 1800,
  days: [
    { date: '2026-12-10', seconds: 0 },
    { date: '2026-12-11', seconds: 600 },
    { date: '2026-12-12', seconds: 0 },
    { date: '2026-12-13', seconds: 0 },
    { date: '2026-12-14', seconds: 900 },
    { date: '2026-12-15', seconds: 300 },
    { date: '2026-12-16', seconds: 600 },
  ],
  games: [
    {
      name: 'Hades II',
      source: 'Steam',
      seconds: 3600,
      days: [0, 600, 0, 0, 900, 300, 600],
      exe: 'hades2.exe',
      pathPattern: '*\\hades2.exe',
    },
  ],
  truncated: true,
};

test('the dashboard sends the key and timezone, shows data and uses the default name fallback', async () => {
  const page = runDashboard({ summary: SUMMARY });
  await page.settle();
  assert.equal(page.calls.fetch[0].url, '/api/summary');
  assert.equal(page.calls.fetch[0].method, 'POST');
  assert.equal(page.calls.fetch[0].body.key, 'test-key');
  assert.equal(typeof page.calls.fetch[0].body.tzOffset, 'number');
  assert.equal(typeof page.calls.fetch[0].body.timeZone, 'string');
  assert.equal(page.els['profile-name'].textContent, 'Signed in');
  assert.equal(page.els['view-data'].hidden, false);
  assert.equal(page.els['truncated-note'].hidden, false);
  assert.equal(page.els['stat-week'].textContent, '30m');
  assert.equal(page.els['stat-week-sr'].textContent, '30m');
  assert.equal(page.els['stat-total'].textContent, '1h');
  assert.equal(page.els['stat-total-sr'].textContent, '1h');
});

test('game rows describe the game, confirm both actions and announce success', async () => {
  const page = runDashboard({ summary: SUMMARY });
  await page.settle();
  const row = page.els.games.children[0];
  const summary = row.children.find((child) => child.id === 'game-summary-0');
  const actions = row.children.find((child) => child.className === 'game__actions');
  assert.ok(summary, 'missing hidden game summary');
  assert.ok(actions, 'missing game actions');
  assert.ok(row.children.indexOf(summary) < row.children.indexOf(actions), 'summary must come before actions');
  const [ignoreButton, deleteButton] = actions.children;
  assert.equal(ignoreButton.hasAttribute('aria-label'), false);
  assert.equal(deleteButton.hasAttribute('aria-label'), false);
  assert.equal(ignoreButton.getAttribute('aria-describedby'), 'game-summary-0');
  assert.equal(deleteButton.getAttribute('aria-describedby'), 'game-summary-0');

  ignoreButton.click();
  await page.settle();
  assert.match(page.calls.confirm[0], /Hide Hades II on your dashboard and desktop app\? You can undo this in the desktop app under Settings\./);
  assert.equal(page.calls.fetch[1].url, '/api/app-rule');
  assert.equal(page.calls.fetch[1].body.action, 'ignore');
  assert.match(page.els['action-note'].textContent, /You can undo this in the desktop app under Settings\./);
  assert.equal(page.els['action-note'].hidden, false);
  assert.equal(page.els['action-note'].classList.contains('is-ok'), true);
  assert.equal(page.els['games-title'].focused, true);

  const secondRow = page.els.games.children[0];
  const secondActions = secondRow.children.find((child) => child.className === 'game__actions');
  secondActions.children[1].click();
  await page.settle();
  assert.match(page.calls.confirm[1], /Delete Hades II from your web profile now\?/);
  assert.match(page.calls.confirm[1], /desktop app keeps its local copy/);
  assert.doesNotMatch(page.calls.confirm[1], /for good|cannot be undone/i);
});

test('a cancelled confirm sends no rule request', async () => {
  const page = runDashboard({ summary: SUMMARY, confirmResult: false });
  await page.settle();
  const row = page.els.games.children[0];
  const actions = row.children.find((child) => child.className === 'game__actions');
  actions.children[0].click();
  await page.settle();
  assert.equal(page.calls.fetch.length, 1);
  assert.equal(page.calls.confirm.length, 1);
});

test('an action error shows the error note and scrolls it into view', async () => {
  const page = runDashboard({ summary: SUMMARY, failRule: true });
  await page.settle();
  const row = page.els.games.children[0];
  const actions = row.children.find((child) => child.className === 'game__actions');
  actions.children[0].click();
  await page.settle();
  assert.equal(page.els['action-note'].textContent, 'Could not save the rule. Try again.');
  assert.equal(page.els['action-note'].hidden, false);
  assert.equal(page.els['action-note'].scrolled, true);
  assert.equal(page.els['action-note'].classList.contains('is-ok'), false);
});

test('sign out removes the key and goes to the clean login path', async () => {
  const page = runDashboard({ summary: SUMMARY });
  await page.settle();
  page.els['sign-out'].click();
  assert.equal(page.storage.has('gamehours.key'), false);
  assert.deepEqual(page.calls.assign, ['/login']);
});

test('an empty dashboard shows the empty state and focuses its heading', async () => {
  const page = runDashboard({ summary: { ...SUMMARY, totalSeconds: 0, weekSeconds: 0, games: [] } });
  await page.settle();
  assert.equal(page.els['state-empty'].hidden, false);
  assert.equal(page.els['view-data'].hidden, true);
  assert.equal(page.els['empty-title'].focused, true);
});

test('a failed load shows the error state and focuses its heading', async () => {
  const page = runDashboard({ failSummary: true });
  await page.settle();
  assert.equal(page.els['state-error'].hidden, false);
  assert.equal(page.els['error-title'].textContent, 'Could not load your hours.');
  assert.equal(page.els['error-title'].focused, true);
});

test('a missing key goes to login without a request', async () => {
  const page = runDashboard({ key: '' });
  await page.settle();
  assert.deepEqual(page.calls.replace, ['/login']);
  assert.equal(page.calls.fetch.length, 0);
});
