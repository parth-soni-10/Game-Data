// Tests for the recap dashboard client with a small fake DOM and node:vm.
// Run with: node --test tests/dashboard.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import { clampSeconds, formatDuration, formatFull } from '../web/js/duration.js';
import { gameStoreUrl } from '../web/js/store-links.js';
import { appendGameMeta, renderPlayHeatmap } from '../web/js/dashboard-meta.js';
import { recapImageData, recapImageName, drawRecapImage } from '../web/js/recap-image.js';

const rawSource = readFileSync(new URL('../web/js/dashboard.js', import.meta.url), 'utf8');
const source = rawSource.replace(/^import .*$/gm, '');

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
    prepend(child) { this.children.unshift(child); },
    append(...children) { this.children.push(...children); },
    querySelector(selector) { return selector === '.btn__text' ? this._label : null; },
    querySelectorAll(selector) {
      if (selector === '[role="menuitem"]') return this._menuItems || [];
      if (selector.includes('button')) return this._focusables || [];
      return [];
    },
    contains(target) { return target === this || Boolean(this._contains && this._contains(target)); },
    focus() { this.focused = true; },
    scrollIntoView() { this.scrolled = true; },
    dispatch(type, event = {}) {
      const fn = listeners.get(type);
      if (fn) return fn(event);
    },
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
  initialAccount = { username: '', displayName: 'Player-abc123', leaderboardOptIn: false },
  taken = [],
  boardStatus = 200,
  boardData = null,
  posterResults = null,
  posterStatus = 200,
  posterMatchedQuery = null,
  posterCover = null,
  initialStorage = null,
  pathname = '/dashboard',
  hash = '',
  reduceMotion = true,
  startViewTransition = null,
} = {}) {
  const ids = [
    'main', 'recap-page-title', 'state-loading', 'loading-title', 'state-error', 'error-title', 'error-text', 'retry',
    'state-empty', 'empty-title', 'again', 'recap-view', 'recap-controls',
    'period-prev', 'period-next', 'recap-hero', 'hero-art', 'recap-period-label', 'recap-subtitle',
    'recap-heading', 'recap-total', 'stat-total', 'stat-games', 'stat-finished', 'stat-rating',
    'side-week-card', 'side-week-total', 'side-week-range', 'side-week-bars',
    'mobile-week', 'mobile-week-total', 'mobile-week-range', 'mobile-week-bars',
    'mobile-goal', 'mobile-goal-status', 'mobile-goal-bar', 'mobile-goal-fill', 'mobile-goal-note',
    'side-goal', 'side-goal-status', 'side-goal-bar',
    'side-goal-fill', 'side-goal-note', 'goal-card', 'goal-status', 'goal-bar', 'goal-fill',
    'goal-note', 'period-change', 'profile-name', 'recap-freshness', 'last-updated',
    'stale-note', 'empty-freshness', 'empty-last-updated', 'empty-stale-note',
    'recap-content', 'period-empty',
    'again-period', 'recap-bars', 'busiest-label', 'play-heatmap', 'play-heatmap-note', 'play-heatmap-empty',
    'game-count', 'game-count-word', 'recap-games',
    'games', 'games-title', 'games-empty', 'hide-zero-games', 'nav-manage-count', 'truncated-note', 'sign-out', 'export-week', 'action-note',
    'account', 'account-button', 'account-menu', 'confirm-dialog', 'confirm-title',
    'confirm-message', 'confirm-panel', 'confirm-ok', 'confirm-cancel', 'confirm-close',
    'confirm-backdrop',
    'leaderboard', 'username-form', 'leaderboard-username', 'save-username',
    'leaderboard-account-note', 'leaderboard-lock-note', 'leaderboard-opt-in', 'leaderboard-current',
    'leaderboard-games', 'leaderboard-games-empty', 'leaderboard-users',
    'leaderboard-users-empty', 'leaderboard-status', 'theme-toggle',
  ];
  const els = Object.fromEntries(ids.map((id) => [id, makeEl()]));
  for (const id of ids) els[id].id = id;
  els.main.dataset.page = 'recap';
  els['game-count-word'].textContent = 'games';
  els.retry._label = makeEl('span');
  els.retry._label.textContent = 'Try again';
  els['state-error'].hidden = true;
  els['state-empty'].hidden = true;
  els['recap-view'].hidden = true;
  els['recap-controls'].hidden = true;
  els['truncated-note'].hidden = true;
  els['games-empty'].hidden = true;
  els['action-note'].hidden = true;
  els['account-menu'].hidden = true;
  els['confirm-dialog'].hidden = true;
  els['side-week-card'].hidden = true;
  els['mobile-week'].hidden = true;
  els['mobile-goal'].hidden = true;
  els['leaderboard'].hidden = true;
  els['leaderboard-account-note'].hidden = true;
  els['leaderboard-lock-note'].hidden = true;
  els['leaderboard-games-empty'].hidden = true;
  els['leaderboard-users-empty'].hidden = true;
  els['leaderboard-status'].hidden = true;
  const accountState = {
    usernameLocked: false,
    usernameLockedUntil: null,
    ...initialAccount,
  };
  const takenNames = new Set(taken.map((name) => name.toLowerCase()));
  const board = boardData || {
    ok: true,
    range: 'all',
    rangeLabel: 'All time',
    games: [{ rank: 1, name: 'Hades II', seconds: 3600 }],
    players: [{ rank: 1, username: 'Parth_7', seconds: 7200 }],
  };
  const menuItems = ['home', 'privacy', 'sign-out'].map((name) => {
    const item = makeEl(name === 'sign-out' ? 'button' : 'a');
    item.dataset.menu = name;
    return item;
  });
  els['account-menu']._menuItems = menuItems;
  els['account']._contains = (target) => target === els['account'] || target === els['account-button'] || menuItems.includes(target);
  els['confirm-panel']._focusables = [els['confirm-close'], els['confirm-cancel'], els['confirm-ok']];
  const tabs = ['week', 'month', 'year'].map((period) => {
    const tab = makeEl('button');
    tab.dataset.period = period;
    return tab;
  });

  const storage = new Map();
  if (initialStorage) {
    for (const [storageKey, value] of Object.entries(initialStorage)) {
      storage.set(storageKey, String(value));
    }
  }
  if (key) storage.set('gamehours.key', key);
  const calls = { fetch: [], assign: [], replace: [], confirm: [], pushState: [], replaceState: [] };
  const location = {
    pathname,
    hash,
    assign(url) { calls.assign.push(url); },
    replace(url) { calls.replace.push(url); },
  };
  const history = {
    state: null,
    pushState(state, title, url) {
      calls.pushState.push(url);
      const parsed = new URL(url, 'https://gamehours.pages.dev');
      location.pathname = parsed.pathname;
      location.hash = parsed.hash;
      this.state = state;
    },
    replaceState(state, title, url) {
      calls.replaceState.push(url);
      const parsed = new URL(url, 'https://gamehours.pages.dev');
      location.pathname = parsed.pathname;
      location.hash = parsed.hash;
      this.state = state;
    },
  };
  const navPages = ['recap', 'overview', 'rhythm', 'games', 'insights', 'leaderboard', 'manage'];
  const navLinks = [];
  for (const name of navPages) {
    for (const className of ['recap-nav__row', 'recap-mobilenav__row']) {
      const link = makeEl('a');
      link.className = className;
      link.setAttribute('href', `/dashboard/${name}`);
      link.setAttribute('data-nav', name);
      link.dataset.nav = name;
      navLinks.push(link);
    }
  }
  const bodyClasses = new Set();
  const localStorage = {
    getItem(name) { return storage.has(name) ? storage.get(name) : null; },
    setItem(name, value) { storage.set(name, String(value)); },
    removeItem(name) { storage.delete(name); },
  };
  const document = {
    title: 'Your recap: Game Hours',
    activeElement: null,
    documentElement: makeEl('html'),
    body: {
      appendChild() {},
      classList: {
        add(...names) { for (const name of names) bodyClasses.add(name); },
        remove(...names) { for (const name of names) bodyClasses.delete(name); },
        contains(name) { return bodyClasses.has(name); },
      },
    },
    addEventListener() {},
    getElementById(id) { return els[id] || null; },
    querySelectorAll(selector) {
      if (selector === '[data-period]') return tabs;
      if (selector === '[data-nav]') return navLinks;
      return [];
    },
    createElement(tag) { return makeEl(tag); },
    createElementNS(_ns, tag) { return makeEl(tag); },
  };
  if (startViewTransition) document.startViewTransition = startViewTransition;
  const winListeners = new Map();
  const window = {
    history,
    GHProfilePopup: {
      link(name) {
        const link = makeEl('a');
        link.className = 'leaderboard-player-row';
        link.setAttribute('href', `/leaderboard?player=${encodeURIComponent(name)}`);
        link.addEventListener('click', (event) => {
          if (event && (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey)) return;
          if (event && event.button !== undefined && event.button !== 0) return;
          if (event && typeof event.preventDefault === 'function') event.preventDefault();
          if (window.GHProfilePopup && typeof window.GHProfilePopup.open === 'function') window.GHProfilePopup.open(name, link);
        });
        return link;
      },
    },
    matchMedia(query) {
      const q = String(query || '');
      if (q.includes('prefers-reduced-motion')) return { matches: reduceMotion, addEventListener() {} };
      if (q.includes('prefers-color-scheme: dark')) return { matches: true, addEventListener() {} };
      return { matches: true, addEventListener() {} };
    },
    confirm(message) {
      calls.confirm.push(message);
      return confirmResult;
    },
    crypto: crypto.webcrypto,
    TextEncoder,
    addEventListener(type, fn) {
      if (!winListeners.has(type)) winListeners.set(type, []);
      winListeners.get(type).push(fn);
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
      if (url === '/api/posters') {
        const body = JSON.parse(init.body || '{}');
        const name = String(body.name || '');
        const results = typeof posterResults === 'function'
          ? (posterResults(name) || [])
          : ((posterResults && posterResults[name]) || []);
        const posterReplyStatus = typeof posterStatus === 'function' ? posterStatus(name) : posterStatus;
        const matchedQuery = typeof posterMatchedQuery === 'function'
          ? posterMatchedQuery(name)
          : ((posterMatchedQuery && posterMatchedQuery[name]) || name);
        const cover = typeof posterCover === 'function'
          ? posterCover(name)
          : ((posterCover && posterCover[name]) || null);
        return {
          status: posterReplyStatus,
          ok: posterReplyStatus >= 200 && posterReplyStatus < 300,
          json: async () => ({ query: name, matchedQuery, results, cover }),
        };
      }
      if (url === '/api/leaderboard') {
        if (boardStatus !== 200) {
          return { status: boardStatus, ok: false, json: async () => ({ error: 'unavailable' }) };
        }
        return { status: 200, ok: true, json: async () => board };
      }
      if (url === '/api/account') {
        const body = JSON.parse(init.body || '{}');
        const action = body.action || 'get';
        const reply = (status, data) => ({
          status,
          ok: status >= 200 && status < 300,
          json: async () => data,
        });
        if (action === 'get') return reply(200, { ok: true, account: { ...accountState } });
        if (action === 'check') {
          const name = String(body.username || '').trim();
          if (name.length < 3 || name.length > 20 || !/^[A-Za-z0-9_]+$/.test(name)) {
            return reply(400, { error: 'invalid_username' });
          }
          const lower = name.toLowerCase();
          const available = lower === accountState.username.toLowerCase() || !takenNames.has(lower);
          return reply(200, { ok: true, available, username: name });
        }
        if (action === 'username') {
          const name = String(body.username || '').trim();
          const lower = name.toLowerCase();
          const current = String(accountState.username || '');
          const changing = !current || lower !== current.toLowerCase();
          const lockMs = Date.parse(accountState.usernameLockedUntil || '');
          if (changing && accountState.usernameLocked === true && Number.isFinite(lockMs) && lockMs > Date.now()) {
            return reply(423, {
              error: 'username_locked',
              message: `Username is locked until ${accountState.usernameLockedUntil}.`,
              unlockAt: accountState.usernameLockedUntil,
              account: { ...accountState },
            });
          }
          if (takenNames.has(lower) && lower !== current.toLowerCase()) {
            return reply(409, { error: 'username_taken' });
          }
          if (changing) {
            accountState.usernameLocked = true;
            accountState.usernameLockedUntil = new Date(Date.now() + 15 * 24 * 60 * 60 * 1000).toISOString();
          }
          accountState.username = name;
          accountState.displayName = name;
          return reply(200, { ok: true, account: { ...accountState } });
        }
        if (action === 'leaderboard') {
          accountState.leaderboardOptIn = body.leaderboardOptIn === true;
          return reply(200, { ok: true, account: { ...accountState } });
        }
        return reply(400, { error: 'bad_request' });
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
    clampSeconds,
    formatDuration,
    formatFull,
    weekExportName: () => 'week.json',
    weekExportText: () => '{}',
    gameStoreUrl,
    appendGameMeta,
    renderPlayHeatmap,
    recapImageData,
    recapImageName,
    drawRecapImage,
    console,
  };
  vm.runInNewContext(source, sandbox, { filename: 'dashboard.js' });
  const settle = async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
    await new Promise((resolve) => setTimeout(resolve, 0));
  };
  return {
    window,
    els,
    tabs,
    calls,
    storage,
    bodyClasses,
    menuItems,
    root: document.documentElement,
    settle,
    document,
    accountState,
    takenNames,
    navLinks,
    location,
    history,
    winListeners,
    fire(type, event = {}) {
      for (const fn of winListeners.get(type) || []) fn(event);
    },
  };
}

async function waitFor(check, message = 'condition was not met') {
  for (let i = 0; i < 100; i += 1) {
    if (check()) return;
    await new Promise((resolve) => setTimeout(resolve, 5));
  }
  assert.fail(message);
}

const PERIOD = {
  kind: 'month',
  label: 'December 2026',
  hasSessions: true,
  totalSeconds: 3600,
  gamesPlayed: 1,
  finished: 0,
  averageRating: null,
  ratedCount: 0,
  previousSeconds: 0,
  changePercent: null,
  previousLabel: 'November',
  heroArtUrl: '',
  heroPosterUrl: '',
  buckets: [
    { date: '2026-12-14', label: '14', seconds: 3600 },
    { date: '2026-12-15', label: '15', seconds: 0 },
  ],
  busiest: { index: 0, label: 'Monday 14', seconds: 3600 },
  games: [{ name: 'Hades II', seconds: 3600, posterUrl: '' }],
};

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
      pathPattern: '*\\\\hades2.exe',
    },
  ],
  recap: {
    anchor: '2026-12-16',
    week: { ...PERIOD, kind: 'week', label: 'Dec 14 – 20, 2026' },
    month: PERIOD,
    year: { ...PERIOD, kind: 'year', label: '2026' },
  },
  truncated: true,
};

test('the daily goal shows today progress and minutes left in the sidebar and mobile card', async () => {
  const page = runDashboard({ summary: { ...SUMMARY, dailyGoalMinutes: 30 } });
  await page.settle();
  assert.equal(page.els['side-goal'].hidden, false);
  assert.equal(page.els['goal-card'].hidden, false);
  assert.equal(page.els['side-goal-bar'].getAttribute('aria-valuenow'), '33');
  assert.equal(page.els['goal-bar'].getAttribute('aria-valuenow'), '33');
  assert.match(page.els['side-goal-note'].textContent, /10m of 30m/);
  assert.match(page.els['goal-note'].textContent, /20m left/);
  assert.equal(page.els['side-goal-status'].textContent, 'In progress');
  assert.equal(page.els['goal-status'].textContent, 'In progress');
  assert.equal(page.els['mobile-goal'].hidden, false);
  assert.equal(page.els['mobile-goal-status'].textContent, 'In progress');
  assert.match(page.els['mobile-goal-note'].textContent, /20m left/);
  assert.equal(page.els['mobile-goal-bar'].getAttribute('aria-valuenow'), '33');
});

test('the daily goal shows a goal met state and stays hidden when off', async () => {
  const met = runDashboard({ summary: { ...SUMMARY, dailyGoalMinutes: 10, profile: { name: 'Player', dailyGoalMinutes: 10 } } });
  await met.settle();
  assert.equal(met.els['goal-bar'].getAttribute('aria-valuenow'), '100');
  assert.equal(met.els['goal-status'].textContent, 'Goal met');
  assert.match(met.els['goal-note'].textContent, /goal met/);
  assert.equal(met.els['goal-status'].classList.contains('recap-chip--good'), true);

  const off = runDashboard({ summary: SUMMARY });
  await off.settle();
  assert.equal(off.els['side-goal'].hidden, true);
  assert.equal(off.els['goal-card'].hidden, true);
});

test('the dashboard sends the key and timezone, shows the recap and uses the default name fallback', async () => {
  const page = runDashboard({ summary: SUMMARY });
  await page.settle();
  assert.equal(page.calls.fetch[0].url, '/api/summary');
  assert.equal(page.calls.fetch[0].method, 'POST');
  assert.equal(page.calls.fetch[0].body.key, 'test-key');
  assert.equal(typeof page.calls.fetch[0].body.tzOffset, 'number');
  assert.equal(typeof page.calls.fetch[0].body.timeZone, 'string');
  assert.equal(page.els['profile-name'].textContent, 'Played on Game Hours');
  assert.equal(page.els['recap-view'].hidden, false);
  assert.equal(page.els['recap-total'].textContent, '1h 00m 00s');
  assert.equal(page.els['stat-total'].textContent, '1h 00m 00s');
  assert.equal(page.els['side-week-total'].textContent, '30m 00s');
  assert.equal(page.els['side-week-range'].textContent, 'Dec 14 – 16');
  assert.equal(page.els['side-week-card'].hidden, false);
  assert.equal(page.els['mobile-week'].hidden, false);
  assert.equal(page.els['mobile-week-total'].textContent, '30m 00s');
  assert.equal(page.els['mobile-week-range'].textContent, 'Dec 14 – 16');
  assert.equal(page.els['mobile-week-bars'].children.length, 1);
  assert.equal(page.els['mobile-week-bars'].children[0].children.length, 3, 'week bars exclude days before weekStart');
  assert.equal(page.els['mobile-goal'].hidden, true);
  assert.equal(page.els['recap-subtitle'].textContent, '1 game · 1h 00m 00s played');
  assert.equal(page.els['recap-heading'].getAttribute('aria-label'), 'Total play time: 1h 00m 00s');
  assert.equal(page.els['stat-games'].textContent, '1');
  assert.equal(page.els['truncated-note'].hidden, false);
  assert.equal(page.els['period-change'].textContent, 'No play time November');
  assert.equal(page.els['games'].children.length, 1);
  assert.equal(page.els['recap-games'].children.length, 1);
  assert.equal(page.els['game-count'].textContent, '1');
  assert.equal(page.els['game-count-word'].textContent, 'game', 'one game uses the singular');
  assert.equal(page.els['stat-rating'].textContent, '—');
  assert.equal(page.els['leaderboard'].hidden, true, 'the leaderboard is on its own page');
  assert.equal(page.els['leaderboard-lock-note'].hidden, true);
  assert.equal(page.els['main'].dataset.page, 'recap');
});

test('game cards show status dates and half-star review and notes from real summary data', async () => {
    const detail = {
      status: 'completed',
      startedOn: '2026-12-01',
      finishedOn: '2026-12-20',
      halfStars: 9,
      verdict: 'Great bosses',
      notes: 'Finish the epilogue',
    };
    const period = { ...PERIOD, games: [{ ...PERIOD.games[0], ...detail }] };
    const summary = {
      ...SUMMARY,
      games: [{ ...SUMMARY.games[0], ...detail }],
      recap: { ...SUMMARY.recap, month: period },
    };
    const page = runDashboard({ summary });
    await page.settle();
    const tile = page.els['recap-games'].children[0];
    assert.equal(tile.children.find((child) => child.className === 'poster-tile__meta').textContent, 'Completed · started 2026-12-01 · finished 2026-12-20');
    assert.equal(tile.children.find((child) => child.className === 'poster-tile__review').textContent, '4.5 / 5 stars · Great bosses');
    assert.equal(tile.children.find((child) => child.className === 'poster-tile__notes').textContent, 'Finish the epilogue');
    const row = page.els.games.children[0];
    const text = row.children.find((child) => child.className === 'game__main').children.find((child) => child.className === 'game__text');
    assert.equal(text.children.find((child) => child.className === 'game__meta').textContent, 'Completed · started 2026-12-01 · finished 2026-12-20');
    assert.equal(text.children.find((child) => child.className === 'game__review').textContent, '4.5 / 5 stars · Great bosses');
    assert.equal(text.children.find((child) => child.className === 'game__notes').textContent, 'Finish the epilogue');
  });

  test('the weekday by hour heatmap draws 168 real cells, levels, labels and empty state', async () => {
    const heatmap = Array.from({ length: 7 }, () => Array(24).fill(0));
    heatmap[0][9] = 3600;
    heatmap[0][10] = 1800;
    heatmap[1][23] = 7200;
    const page = runDashboard({ summary: { ...SUMMARY, heatmap } });
    await page.settle();
    const grid = page.els['play-heatmap'];
    assert.equal(grid.hidden, false);
    const rows = grid.children.filter((child) => String(child.className).includes('week-heatmap__row'));
    assert.equal(rows.length, 8, 'hour header row plus seven weekday rows');
    const cells = rows.flatMap((row) => row.children.filter((child) => String(child.className).includes('week-heatmap__cell')));
    assert.equal(cells.length, 168);
    const mondayNine = cells[9];
    assert.match(mondayNine.getAttribute('aria-label'), /^Monday 09:00: 1h/);
    assert.equal(String(mondayNine.className).includes('is-level-2'), true);
    assert.equal(String(cells[10].className).includes('is-level-1'), true);
    const tuesdayLate = cells[24 + 23];
    assert.equal(String(tuesdayLate.className).includes('is-level-4'), true);
    assert.match(grid.getAttribute('aria-label'), /Busiest: Tuesday 23:00/);
    assert.equal(page.els['play-heatmap-empty'].hidden, true);
    mondayNine.dispatch('keydown', { key: 'ArrowRight', preventDefault() {} });
    assert.equal(cells[10].getAttribute('tabindex'), '0');

    const empty = runDashboard({ summary: { ...SUMMARY, heatmap: Array.from({ length: 7 }, () => Array(24).fill(0)) } });
    await empty.settle();
    assert.equal(empty.els['play-heatmap'].hidden, true);
    assert.equal(empty.els['play-heatmap-empty'].hidden, false);
    assert.match(empty.els['play-heatmap-note'].textContent, /No play time recorded yet/);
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
  assert.match(summary.textContent, /Hades II/);
  const [ignoreButton, deleteButton] = actions.children;
  assert.equal(ignoreButton.hasAttribute('aria-label'), false);
  assert.equal(deleteButton.hasAttribute('aria-label'), false);
  assert.equal(ignoreButton.getAttribute('aria-describedby'), 'game-summary-0');
  assert.equal(deleteButton.getAttribute('aria-describedby'), 'game-summary-0');

  ignoreButton.click();
  assert.equal(page.els['confirm-dialog'].hidden, false, 'the custom confirm dialog opens');
  assert.equal(page.els['confirm-dialog'].dataset.action, 'ignore');
  assert.equal(page.els['confirm-title'].textContent, 'Hide Hades II?');
  assert.match(
    page.els['confirm-message'].textContent,
    /Hide Hades II on your dashboard and desktop app\? You can undo this in the desktop app under Settings\./,
  );
  assert.equal(page.els['confirm-cancel'].focused, true, 'focus starts on the safe action');
  assert.equal(page.els['confirm-ok'].textContent, 'Hide app');
  page.els['confirm-ok'].click();
  await page.settle();
  assert.equal(page.els['confirm-dialog'].hidden, true);
  assert.equal(page.calls.confirm.length, 0, 'the native window.confirm is no longer used');
  const ruleCall = page.calls.fetch.find((call) => call.url === '/api/app-rule');
  assert.ok(ruleCall, 'rule request was sent');
  assert.equal(ruleCall.url, '/api/app-rule');
  assert.equal(ruleCall.body.action, 'ignore');
  assert.match(page.els['action-note'].textContent, /You can undo this in the desktop app under Settings\./);
  assert.equal(page.els['action-note'].hidden, false);
  assert.equal(page.els['action-note'].classList.contains('is-ok'), true);
  assert.equal(page.els['games-title'].focused, true);

  const secondRow = page.els.games.children[0];
  const secondActions = secondRow.children.find((child) => child.className === 'game__actions');
  secondActions.children[1].click();
  assert.equal(page.els['confirm-dialog'].hidden, false);
  assert.equal(page.els['confirm-dialog'].dataset.action, 'delete');
  assert.equal(page.els['confirm-title'].textContent, 'Delete Hades II from your library?');
  assert.match(page.els['confirm-message'].textContent, /Delete Hades II from your web profile now\?/);
  assert.match(page.els['confirm-message'].textContent, /desktop app keeps its local copy/);
  assert.doesNotMatch(page.els['confirm-message'].textContent, /for good|cannot be undone/i);
  assert.equal(page.els['confirm-ok'].textContent, 'Delete from library');
  assert.match(page.els['confirm-ok'].className, /recap-button--danger/);
  page.els['confirm-ok'].click();
  await page.settle();
  const deleteCall = page.calls.fetch.filter((call) => call.url === '/api/app-rule').at(-1);
  assert.equal(deleteCall.body.action, 'delete');
});

test('the hide zero play time button starts off and keeps every manage row visible', async () => {
  const games = [
    { name: 'Hades II', source: 'Steam', seconds: 3600, days: [0, 600, 0, 0, 900, 300, 600], exe: 'hades2.exe', pathPattern: '*\\hades2.exe' },
    { name: 'Zero Play Game', source: 'Other', seconds: 0, days: [0, 0, 0, 0, 0, 0, 0], exe: 'zero.exe', pathPattern: '*\\zero.exe' },
    { name: 'Zero Play App', source: '', seconds: 0, days: [], exe: 'zeroapp.exe', pathPattern: '*\\zeroapp.exe' },
  ];
  const page = runDashboard({ summary: { ...SUMMARY, games }, pathname: '/dashboard/manage' });
  await page.settle();
  const button = page.els['hide-zero-games'];
  assert.equal(button.getAttribute('aria-pressed'), 'false');
  assert.equal(button.textContent, 'Hide games with 0 play time');
  const rows = page.els.games.children;
  assert.equal(rows.length, 3);
  assert.deepEqual(rows.map((row) => row.hidden), [false, false, false], 'all rows are visible by default');
  assert.equal(page.els['games-empty'].hidden, true);
  assert.equal(page.els['nav-manage-count'].textContent, '3', 'the manage count includes every game');
});

test('the hide zero play time button hides zero rows, keeps actions and turns back off', async () => {
  const games = [
    { name: 'Hades II', source: 'Steam', seconds: 3600, days: [600], exe: 'hades2.exe', pathPattern: '*\\hades2.exe' },
    { name: 'Zero Play Game', source: 'Other', seconds: 0, days: [0], exe: 'zero.exe', pathPattern: '*\\zero.exe' },
    { name: 'Second Played Game', source: 'Steam', seconds: 120, days: [60], exe: 'second.exe', pathPattern: '*\\second.exe' },
  ];
  const page = runDashboard({ summary: { ...SUMMARY, games }, pathname: '/dashboard/manage' });
  await page.settle();
  const button = page.els['hide-zero-games'];
  button.click();
  assert.equal(button.getAttribute('aria-pressed'), 'true');
  assert.equal(button.textContent, 'Show all games');
  const rows = page.els.games.children;
  assert.deepEqual(rows.map((row) => row.hidden), [false, true, false], 'only the zero-play-time row is hidden');
  assert.equal(page.els['games-empty'].hidden, true, 'there are still played games to show');
  assert.equal(page.els['nav-manage-count'].textContent, '3', 'the game count still counts all games');
  const names = rows.map((row) => {
    const main = row.children.find((child) => child.className === 'game__main');
    const text = main.children.find((child) => child.className === 'game__text');
    return text.children[0].textContent;
  });
  assert.deepEqual(names, ['Hades II', 'Zero Play Game', 'Second Played Game'], 'row order is unchanged');

  const actions = rows[0].children.find((child) => child.className === 'game__actions');
  actions.children[0].click();
  assert.equal(page.els['confirm-dialog'].hidden, false, 'visible row actions still work while filtering');
  assert.equal(page.els['confirm-title'].textContent, 'Hide Hades II?');
  page.els['confirm-cancel'].click();
  assert.equal(page.els['confirm-dialog'].hidden, true);

  button.click();
  assert.equal(button.getAttribute('aria-pressed'), 'false');
  assert.equal(button.textContent, 'Hide games with 0 play time');
  assert.deepEqual(page.els.games.children.map((row) => row.hidden), [false, false, false], 'turning it off restores every row');
  assert.equal(page.els['games-empty'].hidden, true);
  assert.equal(page.els['nav-manage-count'].textContent, '3');
});

test('the hide zero play time button shows an empty note when every game has no play time', async () => {
  const games = [
    { name: 'Zero Play Game', source: 'Other', seconds: 0, days: [0], exe: 'zero.exe', pathPattern: '*\\zero.exe' },
    { name: 'Another Zero Game', source: '', seconds: 0, days: [], exe: 'another.exe', pathPattern: '*\\another.exe' },
  ];
  const page = runDashboard({ summary: { ...SUMMARY, games }, pathname: '/dashboard/manage' });
  await page.settle();
  const button = page.els['hide-zero-games'];
  button.click();
  assert.equal(button.getAttribute('aria-pressed'), 'true');
  assert.equal(button.textContent, 'Show all games');
  assert.deepEqual(page.els.games.children.map((row) => row.hidden), [true, true], 'every zero-play-time row is hidden');
  assert.equal(page.els['games-empty'].hidden, false, 'the empty note is shown when no played games remain');
  assert.equal(page.els['nav-manage-count'].textContent, '2', 'the count still includes hidden games');
  button.click();
  assert.equal(button.getAttribute('aria-pressed'), 'false');
  assert.deepEqual(page.els.games.children.map((row) => row.hidden), [false, false]);
  assert.equal(page.els['games-empty'].hidden, true);
});

test('a rule action keeps the period the visitor is looking at', async () => {
  const page = runDashboard({ summary: SUMMARY });
  await page.settle();
  page.els['period-prev'].click();
  await page.settle();
  const first = page.calls.fetch.filter((call) => call.url === '/api/summary').at(-1);
  assert.equal(first.body.anchor, '2026-11-16');

  const row = page.els.games.children[0];
  const actions = row.children.find((child) => child.className === 'game__actions');
  actions.children[0].click();
  page.els['confirm-ok'].click();
  await page.settle();
  const afterRule = page.calls.fetch.filter((call) => call.url === '/api/summary').at(-1);
  assert.equal(afterRule.body.anchor, '2026-11-16', 'the reload keeps the chosen month');

  page.els['period-prev'].click();
  await page.settle();
  const second = page.calls.fetch.filter((call) => call.url === '/api/summary').at(-1);
  assert.equal(second.body.anchor, '2026-10-16', 'the next step starts from the kept month');
});

test('a game with no stored poster gets a matching poster after the lookup', async () => {
  const poster = 'https://images.igdb.com/igdb/image/upload/t_cover_big_2x/co1r5q.jpg';
  const page = runDashboard({
    summary: SUMMARY,
    posterResults: { 'Hades II': [{ name: 'Hades II', posterUrl: poster }] },
  });
  await waitFor(
    () => page.calls.fetch.some((call) => call.url === '/api/posters'),
    'poster lookup was not sent',
  );
  await waitFor(
    () => page.storage.has('gamehours.poster-cache.v1'),
    'poster lookup was not cached',
  );
  const posterCall = page.calls.fetch.find((call) => call.url === '/api/posters');
  assert.equal(posterCall.method, 'POST');
  assert.equal(posterCall.body.name, 'Hades II');
  assert.equal(posterCall.body.keyHash, crypto.createHash('sha256').update('test-key', 'utf8').digest('hex'));
  const tile = page.els['recap-games'].children[0];
  const art = tile.children.find((child) => child.className === 'poster-tile__art');
  const placeholder = art.children.find((child) => child.className === 'poster-placeholder');
  const img = art.children.find((child) => child.tagName === 'IMG');
  assert.ok(img, 'lookup result was not added to the tile');
  assert.equal(img.src, poster);
  assert.equal(img.alt, 'Hades II cover art', 'cover art has descriptive alt text');
  assert.equal(placeholder.hidden, false, 'letter placeholder stays visible while the image loads');
  assert.equal(art.classList.contains('is-loaded'), false, 'image stays transparent until it loads');
  img.dispatch('load');
  assert.equal(img.hidden, false);
  assert.equal(placeholder.hidden, true);
  assert.equal(art.classList.contains('is-loaded'), true);
  assert.equal(art.classList.contains('is-placeholder'), false);
});

test('an unsure poster match keeps the letter placeholder and is not looked up again', async () => {
  const page = runDashboard({
    summary: SUMMARY,
    posterResults: { 'Hades II': [{ name: 'Hades', posterUrl: 'https://images.igdb.com/igdb/image/upload/t_cover_big_2x/co1r5q.jpg' }] },
  });
  await waitFor(
    () => page.storage.has('gamehours.poster-cache.v1'),
    'poster miss was not cached',
  );
  const tile = page.els['recap-games'].children[0];
  const art = tile.children.find((child) => child.className === 'poster-tile__art');
  const placeholder = art.children.find((child) => child.className === 'poster-placeholder');
  assert.ok(placeholder, 'placeholder is missing');
  assert.equal(placeholder.hidden, false, 'placeholder must stay visible');
  assert.equal(placeholder.textContent, 'HI');
  assert.equal(art.children.some((child) => child.tagName === 'IMG'), false, 'a non-match must not show an image');
  assert.equal(page.calls.fetch.filter((call) => call.url === '/api/posters').length, 1);

  page.els['period-prev'].click();
  await waitFor(
    () => page.calls.fetch.filter((call) => call.url === '/api/summary').length >= 2,
    'period reload did not happen',
  );
  await page.settle();
  assert.equal(page.calls.fetch.filter((call) => call.url === '/api/posters').length, 1, 'cached miss must not be looked up again');
});

test('a cached poster lookup is not sent again on the next render', async () => {
  const poster = 'https://cdn.cloudflare.steamstatic.com/steam/apps/367520/library_600x900.jpg';
  const page = runDashboard({
    summary: SUMMARY,
    posterResults: { 'Hades II': [{ name: 'Hades II', posterUrl: poster }] },
  });
  await waitFor(
    () => page.storage.has('gamehours.poster-cache.v1'),
    'poster lookup was not cached',
  );
  assert.equal(page.calls.fetch.filter((call) => call.url === '/api/posters').length, 1);
  page.els['period-prev'].click();
  await waitFor(
    () => page.calls.fetch.filter((call) => call.url === '/api/summary').length >= 2,
    'period reload did not happen',
  );
  await page.settle();
  assert.equal(page.calls.fetch.filter((call) => call.url === '/api/posters').length, 1, 'cached poster must not be looked up again');
  const tile = page.els['recap-games'].children[0];
  const art = tile.children.find((child) => child.className === 'poster-tile__art');
  const img = art.children.find((child) => child.tagName === 'IMG');
  assert.ok(img, 'cached poster was not drawn');
  assert.equal(img.src, poster);
});

test('cancelling the confirm dialog sends no rule request and returns focus', async () => {
  const page = runDashboard({ summary: SUMMARY });
  await page.settle();
  await waitFor(
    () => page.calls.fetch.some((call) => call.url === '/api/posters'),
    'initial poster lookup did not finish',
  );
  await page.settle();
  const row = page.els.games.children[0];
  const actions = row.children.find((child) => child.className === 'game__actions');
  const trigger = actions.children[0];
  const before = page.calls.fetch.length;
  trigger.click();
  assert.equal(page.els['confirm-dialog'].hidden, false);
  page.els['confirm-cancel'].click();
  await page.settle();
  assert.equal(page.els['confirm-dialog'].hidden, true);
  assert.equal(page.calls.fetch.length, before);
  assert.equal(trigger.focused, true, 'focus returns to the action that opened the dialog');

  trigger.click();
  let prevented = false;
  page.els['confirm-dialog'].dispatch('keydown', {
    key: 'Escape',
    preventDefault() { prevented = true; },
  });
  assert.equal(prevented, true);
  assert.equal(page.els['confirm-dialog'].hidden, true, 'Escape closes the dialog');
  assert.equal(trigger.focused, true);
  assert.equal(page.calls.fetch.length, before);
});

test('the confirm dialog traps Tab between its buttons and ignores non-focusable SVG uses', async () => {
  const page = runDashboard({ summary: SUMMARY });
  await page.settle();
  const actions = page.els.games.children[0].children.find((child) => child.className === 'game__actions');
  actions.children[0].click();
  const dialog = page.els['confirm-dialog'];
  const useEl = makeEl('use');
  useEl.tabIndex = -1;
  page.els['confirm-panel']._focusables = [useEl, page.els['confirm-close'], page.els['confirm-cancel'], page.els['confirm-ok']];
  page.document.activeElement = page.els['confirm-ok'];
  let prevented = false;
  dialog.dispatch('keydown', {
    key: 'Tab',
    shiftKey: false,
    preventDefault() { prevented = true; },
  });
  assert.equal(prevented, true, 'Tab on the last button wraps inside the dialog');
  assert.equal(page.els['confirm-close'].focused, true, 'the SVG <use> is skipped');
  page.document.activeElement = page.els['confirm-close'];
  dialog.dispatch('keydown', {
    key: 'Tab',
    shiftKey: true,
    preventDefault() {},
  });
  assert.equal(page.els['confirm-ok'].focused, true, 'Shift+Tab on the first button wraps to the last');
});

test('the account menu supports arrow keys, Escape and focus return', async () => {
  const page = runDashboard({ summary: SUMMARY });
  await page.settle();
  const button = page.els['account-button'];
  const menu = page.els['account-menu'];
  button.click();
  assert.equal(menu.hidden, false);
  assert.equal(button.getAttribute('aria-expanded'), 'true');
  assert.equal(page.menuItems[0].focused, true);
  page.document.activeElement = page.menuItems[0];
  menu.dispatch('keydown', { key: 'ArrowDown', preventDefault() {} });
  assert.equal(page.menuItems[1].focused, true);
  page.document.activeElement = page.menuItems[1];
  menu.dispatch('keydown', { key: 'End', preventDefault() {} });
  assert.equal(page.menuItems[2].focused, true);
  page.document.activeElement = page.menuItems[2];
  menu.dispatch('keydown', { key: 'ArrowDown', preventDefault() {} });
  assert.equal(page.menuItems[0].focused, true, 'ArrowDown wraps to the first item');
  menu.dispatch('keydown', { key: 'Escape', preventDefault() {} });
  assert.equal(menu.hidden, true);
  assert.equal(button.getAttribute('aria-expanded'), 'false');
  assert.equal(button.focused, true);
});

test('an action error shows the error note and scrolls it into view', async () => {
  const page = runDashboard({ summary: SUMMARY, failRule: true });
  await page.settle();
  const row = page.els.games.children[0];
  const actions = row.children.find((child) => child.className === 'game__actions');
  actions.children[0].click();
  page.els['confirm-ok'].click();
  await page.settle();
  assert.equal(page.els['action-note'].textContent, 'Could not save the rule. Try again.');
  assert.equal(page.els['action-note'].hidden, false);
  assert.equal(page.els['action-note'].scrolled, true);
  assert.equal(page.els['action-note'].focused, true, 'focus moves to the error note');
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
  assert.equal(page.els['recap-view'].hidden, true);
  assert.equal(page.els['empty-title'].focused, true);
});

test('a failed load shows the error state and focuses its heading', async () => {
  const page = runDashboard({ failSummary: true });
  await page.settle();
  assert.equal(page.els['state-error'].hidden, false);
  assert.equal(page.els['error-title'].textContent, 'Could not load your recap.');
  assert.equal(page.els['error-title'].focused, true);
});

test('a missing key goes to login without a request', async () => {
  const page = runDashboard({ key: '' });
  await page.settle();
  assert.deepEqual(page.calls.replace, ['/login']);
  assert.equal(page.calls.fetch.length, 0);
});

test('the leaderboard page loads the account and public lists after the recap', async () => {
  const page = runDashboard({
    summary: SUMMARY,
    pathname: '/dashboard/leaderboard',
    initialAccount: { username: 'Parth_7', displayName: 'Parth_7', leaderboardOptIn: true },
  });
  await page.settle();
  assert.equal(page.els['leaderboard'].hidden, false, 'leaderboard shows in the data state');
  const accountCall = page.calls.fetch.find((call) => call.url === '/api/account');
  assert.equal(accountCall.method, 'POST');
  assert.equal(accountCall.body.key, 'test-key');
  assert.equal(page.els['leaderboard-username'].value, 'Parth_7');
  assert.equal(page.els['leaderboard-opt-in'].checked, true);
  assert.match(page.els['leaderboard-current'].textContent, /Shown on the public leaderboard as Parth_7\./);
  assert.ok(page.calls.fetch.some((call) => call.url === '/api/leaderboard'));
  assert.equal(page.els['leaderboard-games'].children.length, 1);
  assert.equal(page.els['leaderboard-users'].children.length, 1);
  assert.equal(page.els['leaderboard-games-empty'].hidden, true);
  assert.equal(page.els['leaderboard-users-empty'].hidden, true);
  const firstGame = page.els['leaderboard-games'].children[0];
  assert.match(firstGame.children[0].children.map((child) => child.textContent).join(' '), /Hades II/);
  assert.equal(firstGame.children[0].children[2].textContent, '1h 00m 00s');
  assert.equal(firstGame.getAttribute('aria-label'), '1. Hades II: 1h 00m 00s');
  const firstPlayer = page.els['leaderboard-users'].children[0];
  const playerLink = firstPlayer.children[0];
  assert.equal(playerLink.tagName, 'A');
  assert.equal(playerLink.className, 'leaderboard-player-row');
  assert.equal(playerLink.getAttribute('href'), '/leaderboard?player=Parth_7');
  assert.equal(playerLink.children[0].children[2].textContent, '2h 00m 00s');
});

test('dashboard top player rows open the shared public profile popup and the popup name stays plain', async () => {
  const page = runDashboard({
    summary: SUMMARY,
    pathname: '/dashboard/leaderboard',
    initialAccount: { username: 'Parth_7', displayName: 'Parth_7', leaderboardOptIn: true },
  });
  await page.settle();
  const opened = [];
  page.window.GHProfilePopup = { open(name, trigger) { opened.push({ name, trigger }); } };
  const link = page.els['leaderboard-users'].children[0].children[0];
  let prevented = false;
  link.dispatch('click', { preventDefault() { prevented = true; }, button: 0 });
  assert.equal(prevented, true, 'plain click opens the popup instead of leaving the page');
  assert.deepEqual(opened.map((item) => item.name), ['Parth_7']);
  assert.equal(opened[0].trigger, link);
  const gameLink = page.els['leaderboard-games'].children[0].children[0];
  assert.equal(gameLink.tagName, 'DIV', 'game names stay plain, only usernames open profiles');
  const html = readFileSync(new URL('../web/dashboard.html', import.meta.url), 'utf8');
  assert.match(html, /<p class="recap-note leaderboard-profile__name" id="leaderboard-profile-name"><\/p>/);
  assert.match(html, /<h2 id="leaderboard-profile-title">Player profile<\/h2>/);
  assert.match(html, /id="leaderboard-profile-close" aria-label="Close player profile"/);
});

test('the dashboard totals show the full exact time for every summary card', async () => {
  const period = { ...PERIOD, totalSeconds: 6190 };
  const summary = {
    ...SUMMARY,
    weekSeconds: 3730,
    recap: { ...SUMMARY.recap, month: period },
  };
  const page = runDashboard({ summary });
  await page.settle();
  assert.equal(page.els['recap-total'].textContent, '1h 43m 10s');
  assert.equal(page.els['stat-total'].textContent, '1h 43m 10s');
  assert.equal(page.els['side-week-total'].textContent, '1h 02m 10s');
  assert.equal(page.els['recap-subtitle'].textContent, '1 game · 1h 43m 10s played');
  assert.equal(page.els['recap-heading'].getAttribute('aria-label'), 'Total play time: 1h 43m 10s');
  assert.match(page.els['side-week-bars'].getAttribute('aria-label'), /Total 1h 02m 10s\.$/);
});

test('the leaderboard page also shows with an empty recap', async () => {
  const page = runDashboard({
    summary: { ...SUMMARY, totalSeconds: 0, weekSeconds: 0, games: [] },
    pathname: '/dashboard/leaderboard',
  });
  await page.settle();
  assert.equal(page.els['state-empty'].hidden, false);
  assert.equal(page.els['leaderboard'].hidden, false);
  assert.equal(page.els['leaderboard-games'].children.length, 1);
});

test('a taken username shows the error and never sends a save', async () => {
  const page = runDashboard({ summary: SUMMARY, taken: ['Taken_Name'], pathname: '/dashboard/leaderboard' });
  await page.settle();
  page.els['leaderboard-username'].value = '  taken_name ';
  await page.els['username-form'].dispatch('submit', { preventDefault() {} });
  await page.settle();
  const accountCalls = page.calls.fetch.filter((call) => call.url === '/api/account');
  const check = accountCalls.find((call) => call.body.action === 'check');
  assert.ok(check, 'availability lookup runs before saving');
  assert.equal(check.body.username, 'taken_name');
  assert.equal(accountCalls.some((call) => call.body.action === 'username'), false, 'taken name is not saved');
  assert.equal(page.els['leaderboard-account-note'].textContent, 'That username is already taken.');
  assert.equal(page.els['leaderboard-account-note'].hidden, false);
  assert.equal(page.els['leaderboard-account-note'].classList.contains('is-error'), true);
  assert.equal(page.els['leaderboard-username'].focused, true);
  assert.equal(page.accountState.username, '');
});

test('a free username is checked, saved, and the page shows the 15-day lock', async () => {
  const page = runDashboard({ summary: SUMMARY, taken: ['Other_Name'], pathname: '/dashboard/leaderboard' });
  await page.settle();
  page.els['leaderboard-username'].value = '  New_Name ';
  await page.els['username-form'].dispatch('submit', { preventDefault() {} });
  await page.settle();
  const accountCalls = page.calls.fetch.filter((call) => call.url === '/api/account');
  const save = accountCalls.find((call) => call.body.action === 'username');
  assert.ok(save, 'free name is saved');
  assert.equal(save.body.username, 'New_Name');
  assert.equal(page.accountState.username, 'New_Name');
  assert.equal(page.els['leaderboard-username'].value, 'New_Name');
  assert.equal(page.els['leaderboard-account-note'].textContent, 'Username saved as New_Name.');
  assert.equal(page.els['leaderboard-account-note'].classList.contains('is-ok'), true);
  assert.equal(page.els['leaderboard-lock-note'].hidden, false, 'lock note appears after saving');
  const until = new Date(page.accountState.usernameLockedUntil).toLocaleDateString(undefined, { year: 'numeric', month: 'long', day: 'numeric' });
  assert.match(page.els['leaderboard-lock-note'].textContent, new RegExp(`Username locked until ${until}`));
  assert.equal(page.els['leaderboard-username'].readOnly, true);
  assert.equal(page.els['save-username'].disabled, true);
  assert.equal(page.els['leaderboard-opt-in'].disabled, false, 'the leaderboard toggle stays usable');
});

test('the opt-in toggle sends the account flag and turning it off hides the user at once', async () => {
  const page = runDashboard({ summary: SUMMARY, pathname: '/dashboard/leaderboard' });
  await page.settle();
  assert.equal(page.els['leaderboard-opt-in'].checked, false, 'off by default');
  assert.match(page.els['leaderboard-current'].textContent, /Not on the public leaderboard/);

  page.els['leaderboard-opt-in'].checked = true;
  await page.els['leaderboard-opt-in'].dispatch('change');
  await page.settle();
  let accountCalls = page.calls.fetch.filter((call) => call.url === '/api/account');
  let toggle = accountCalls.find((call) => call.body.action === 'leaderboard');
  assert.equal(toggle.body.leaderboardOptIn, true);
  assert.equal(page.accountState.leaderboardOptIn, true);
  assert.equal(page.els['leaderboard-opt-in'].checked, true);
  assert.match(page.els['leaderboard-current'].textContent, /Shown on the public leaderboard as Player-abc123\./);
  assert.equal(page.els['leaderboard-account-note'].textContent, 'You are on the public leaderboard.');

  page.els['leaderboard-opt-in'].checked = false;
  await page.els['leaderboard-opt-in'].dispatch('change');
  await page.settle();
  accountCalls = page.calls.fetch.filter((call) => call.url === '/api/account');
  toggle = accountCalls.filter((call) => call.body.action === 'leaderboard').at(-1);
  assert.equal(toggle.body.leaderboardOptIn, false);
  assert.equal(page.accountState.leaderboardOptIn, false);
  assert.equal(page.els['leaderboard-opt-in'].checked, false);
  assert.match(page.els['leaderboard-current'].textContent, /Not on the public leaderboard/);
  assert.match(page.els['leaderboard-account-note'].textContent, /You are off the public leaderboard/);
});

test('a failed leaderboard request shows a status note', async () => {
  const page = runDashboard({ summary: SUMMARY, boardStatus: 502, pathname: '/dashboard/leaderboard' });
  await page.settle();
  assert.equal(page.els['leaderboard-status'].hidden, false);
  assert.equal(page.els['leaderboard-status'].textContent, 'Could not load the leaderboard right now.');
});

test('the dashboard shows a fresh last updated time without a stale note', async () => {
  const fresh = new Date(Date.now() - 60 * 60 * 1000).toISOString();
  const page = runDashboard({ summary: { ...SUMMARY, lastUpdated: fresh } });
  await page.settle();
  assert.equal(page.els['recap-freshness'].hidden, false);
  assert.match(page.els['last-updated'].textContent, /^Last updated /);
  assert.equal(page.els['stale-note'].hidden, true);
});

test('the dashboard shows a gentle stale note when the last upload is over a day old', async () => {
  const old = new Date(Date.now() - 48 * 60 * 60 * 1000).toISOString();
  const page = runDashboard({ summary: { ...SUMMARY, lastUpdated: old } });
  await page.settle();
  assert.equal(page.els['recap-freshness'].hidden, false);
  assert.match(page.els['last-updated'].textContent, /^Last updated /);
  assert.equal(page.els['stale-note'].hidden, false);
  const html = readFileSync(new URL('../web/dashboard.html', import.meta.url), 'utf8');
  assert.match(html, /id="stale-note"[^>]*>[^<]*over a day/);
});

test('the dashboard says the totals cover every device signed in with the key', () => {
  const html = readFileSync(new URL('../web/dashboard.html', import.meta.url), 'utf8');
  assert.match(html, /id="devices-note"[^>]*>[^<]*every device signed in with your key/);
  assert.match(html, /id="devices-note"[^>]*>[^<]*desktop app shows only this PC/);
  assert.match(html, /id="devices-note"[^>]*>[^<]*web week total can be higher/);
  assert.match(html, /id="devices-note"[^>]*>[^<]*sessions were uploaded from another device/);
  assert.match(html, /id="devices-note"[^>]*>[^<]*not in the PC's local copy/);
});

test('the dashboard hides freshness when the summary has no valid timestamp', async () => {
  for (const lastUpdated of [undefined, null, '', 'bad-date']) {
    const page = runDashboard({ summary: { ...SUMMARY, lastUpdated } });
    await page.settle();
    assert.equal(page.els['recap-freshness'].hidden, true, String(lastUpdated));
    assert.equal(page.els['empty-freshness'].hidden, true, String(lastUpdated));
  }
});

test('the empty dashboard still shows when the desktop last uploaded', async () => {
  const recent = new Date(Date.now() - 30 * 60 * 1000).toISOString();
  const page = runDashboard({
    summary: { ...SUMMARY, totalSeconds: 0, lastUpdated: recent },
  });
  await page.settle();
  assert.equal(page.els['state-empty'].hidden, false);
  assert.equal(page.els['empty-freshness'].hidden, false);
  assert.match(page.els['empty-last-updated'].textContent, /^Last updated /);
  assert.equal(page.els['empty-stale-note'].hidden, true);
});

test('the mobile week card keeps its space while loading and after a failed summary request', async () => {
  const page = runDashboard({ summary: SUMMARY, status: 500 });
  assert.equal(page.els['side-week-card'].hidden, true);
  assert.equal(page.els['mobile-week'].hidden, false, 'mobile week card stays in the layout while loading');
  assert.equal(page.els['mobile-week'].getAttribute('aria-busy'), 'true');
  assert.equal(page.bodyClasses.has('recap-loading'), true, 'loading hides the footer without removing its layout space');
  await page.settle();
  assert.equal(page.els['state-error'].hidden, false);
  assert.equal(page.els['side-week-card'].hidden, true);
  assert.equal(page.els['mobile-week'].hidden, false);
  assert.equal(page.els['mobile-week'].getAttribute('aria-busy'), 'false');
  assert.equal(page.bodyClasses.has('recap-loading'), false);
});

test('the dashboard reserves the loading, header and mobile week space to avoid layout shift', () => {
  const html = readFileSync(new URL('../web/dashboard.html', import.meta.url), 'utf8');
  const css = readFileSync(new URL('../web/css/recap.css', import.meta.url), 'utf8');
  assert.match(html, /<body class="recap-page recap-loading">/);
  const week = html.match(/<aside class="recap-mobile-week"[^>]*>/)?.[0] || '';
  assert.ok(week.includes('id="mobile-week"'), 'mobile week card exists');
  assert.doesNotMatch(week, /\shidden(?:\s|>|=)/, 'mobile week card is in the layout from first paint');
  assert.match(css, /\.recap-controls\[hidden\]\s*\{[^}]*display:\s*flex\s*!important/);
  assert.match(css, /\.recap-controls\[hidden\]\s*\{[^}]*min-width:\s*30\.25rem/);
  assert.match(css, /\.recap-body\s*\{[^}]*scrollbar-gutter:\s*stable/);
  assert.match(css, /#recap-subtitle:empty::before\s*\{[^}]*visibility:\s*hidden/);
  assert.match(css, /\.recap-page\.recap-loading\s+\.recap-footer,\s*\n\.recap-page\.recap-loading\s+#gh-suggest\s*\{[^}]*visibility:\s*hidden/);
  assert.match(css, /\.recap-mobile-week\s+\.recap-side__bars\s*\{[^}]*min-height:\s*3\.3rem/);
  assert.match(css, /\.recap-top__sub\s*\{[^}]*flex-basis:\s*100%/);
});

test('leaderboard rows with blank names show the empty note', async () => {
  const page = runDashboard({
    summary: SUMMARY,
    pathname: '/dashboard/leaderboard',
    boardData: {
      ok: true,
      range: 'all',
      rangeLabel: 'All time',
      games: [{ rank: 1, name: '   ', seconds: 3600 }],
      players: [{ rank: 1, username: '', seconds: 3600 }],
    },
  });
  await page.settle();
  assert.equal(page.els['leaderboard-games'].children.length, 0);
  assert.equal(page.els['leaderboard-users'].children.length, 0);
  assert.equal(page.els['leaderboard-games-empty'].hidden, false);
  assert.equal(page.els['leaderboard-users-empty'].hidden, false);
});

test('the game heading uses plural for several games and keeps the period order', async () => {
  const games = [
    { name: 'Counter-Strike 2', seconds: 8842, days: [] },
    { name: 'Euro Truck Simulator 2 Latest', seconds: 491, days: [] },
    { name: 'Steam Deck Check', seconds: 17, days: [] },
  ];
  const period = { ...PERIOD, gamesPlayed: 3, games };
  const summary = { ...SUMMARY, recap: { ...SUMMARY.recap, month: period } };
  const page = runDashboard({ summary });
  await page.settle();
  assert.equal(page.els['game-count'].textContent, '3');
  assert.equal(page.els['game-count-word'].textContent, 'games');
  assert.equal(page.els['recap-games'].children.length, 3);
  const names = page.els['recap-games'].children.map((tile) => (
    tile.children.find((child) => child.className === 'poster-tile__name').textContent
  ));
  assert.deepEqual(names, ['Counter-Strike 2', 'Euro Truck Simulator 2 Latest', 'Steam Deck Check']);
  assert.equal(page.els['recap-games'].children[0].getAttribute('data-tooltip'), 'Counter-Strike 2', 'poster tiles use the shared tooltip');
  const topRow = page.els['top-games'] && page.els['top-games'].children[0];
  if (topRow) assert.match(topRow.getAttribute('data-tooltip') || '', /Counter-Strike 2/, 'ranked rows use the shared tooltip');
});

test('a cover from the summary shows with alt text and no extra poster lookup', async () => {
  const poster = 'https://cdn.cloudflare.steamstatic.com/steam/apps/730/library_600x900.jpg';
  const period = { ...PERIOD, games: [{ ...PERIOD.games[0], posterUrl: poster }] };
  const summary = { ...SUMMARY, recap: { ...SUMMARY.recap, month: period } };
  const page = runDashboard({ summary });
  await page.settle();
  const tile = page.els['recap-games'].children[0];
  const art = tile.children.find((child) => child.className === 'poster-tile__art');
  const img = art.children.find((child) => child.tagName === 'IMG');
  assert.ok(img, 'stored cover was not drawn');
  assert.equal(img.src, poster);
  assert.equal(img.alt, 'Hades II cover art');
  assert.equal(page.calls.fetch.some((call) => call.url === '/api/posters'), false);
});

test('the client accepts a cover matched by the server base title', async () => {
  const poster = 'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_600x900.jpg';
  const period = {
    ...PERIOD,
    games: [{ name: 'Euro Truck Simulator 2 Latest', seconds: 491, posterUrl: '', days: [] }],
  };
  const summary = { ...SUMMARY, recap: { ...SUMMARY.recap, month: period } };
  const page = runDashboard({
    summary,
    posterResults: { 'Euro Truck Simulator 2 Latest': [{ name: 'Euro Truck Simulator 2', posterUrl: poster }] },
    posterMatchedQuery: { 'Euro Truck Simulator 2 Latest': 'Euro Truck Simulator 2' },
  });
  await waitFor(
    () => page.storage.has('gamehours.poster-cache.v1'),
    'fallback poster lookup was not cached',
  );
  const tile = page.els['recap-games'].children[0];
  const art = tile.children.find((child) => child.className === 'poster-tile__art');
  const img = art.children.find((child) => child.tagName === 'IMG');
  assert.ok(img, 'matched cover was not shown');
  assert.equal(img.src, poster);
  assert.equal(img.alt, 'Euro Truck Simulator 2 Latest cover art');
});

test('an old cached placeholder is looked up again and replaced with the new cover', async () => {
  const poster = 'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_600x900.jpg';
  const period = {
    ...PERIOD,
    games: [{ name: 'Euro Truck Simulator 2 Latest', seconds: 491, posterUrl: '', days: [] }],
  };
  const summary = { ...SUMMARY, recap: { ...SUMMARY.recap, month: period } };
  const page = runDashboard({
    summary,
    // This is the old cache shape: no version, and a cached placeholder miss.
    initialStorage: {
      'gamehours.poster-cache.v1': JSON.stringify({
        'euro truck simulator 2 latest': { url: '', at: Date.now() },
      }),
    },
    posterResults: {
      'Euro Truck Simulator 2 Latest': [
        { name: 'Euro Truck Simulator 2', posterUrl: poster },
      ],
    },
  });
  await waitFor(
    () => {
      const tile = page.els['recap-games'].children[0];
      const art = tile && tile.children.find((child) => child.className === 'poster-tile__art');
      return Boolean(art && art.children.find((child) => child.tagName === 'IMG'));
    },
    'old cached placeholder was not refreshed',
  );
  const tile = page.els['recap-games'].children[0];
  const art = tile.children.find((child) => child.className === 'poster-tile__art');
  const img = art.children.find((child) => child.tagName === 'IMG');
  assert.equal(img.src, poster);
  assert.equal(page.calls.fetch.filter((call) => call.url === '/api/posters').length, 1);
  const cache = JSON.parse(page.storage.get('gamehours.poster-cache.v1'));
  assert.equal(cache['euro truck simulator 2 latest'].url, poster);
  assert.equal(cache['euro truck simulator 2 latest'].v, 2);
});

test('a cover sent with the summary replaces a cached placeholder without another lookup', async () => {
  const poster = 'https://cdn.cloudflare.steamstatic.com/steam/apps/1145350/library_600x900.jpg';
  const period = {
    ...PERIOD,
    games: [{ name: 'Hades II', seconds: 3600, posterUrl: poster, days: [] }],
  };
  const summary = { ...SUMMARY, recap: { ...SUMMARY.recap, month: period } };
  const page = runDashboard({
    summary,
    initialStorage: {
      'gamehours.poster-cache.v1': JSON.stringify({
        'hades ii': { url: '', at: Date.now(), v: 2 },
      }),
    },
  });
  await page.settle();
  const tile = page.els['recap-games'].children[0];
  const art = tile.children.find((child) => child.className === 'poster-tile__art');
  const img = art.children.find((child) => child.tagName === 'IMG');
  assert.ok(img, 'summary cover was not drawn');
  assert.equal(img.src, poster);
  assert.equal(page.calls.fetch.some((call) => call.url === '/api/posters'), false);
  const cache = JSON.parse(page.storage.get('gamehours.poster-cache.v1'));
  assert.equal(cache['hades ii'].url, poster);
  assert.equal(cache['hades ii'].v, 2);
});

test('a game with no cover anywhere keeps its clean initials placeholder', async () => {
  const period = {
    ...PERIOD,
    games: [{ name: 'Mystery Game', seconds: 120, posterUrl: '', days: [] }],
  };
  const summary = { ...SUMMARY, recap: { ...SUMMARY.recap, month: period } };
  const page = runDashboard({
    summary,
    posterResults: { 'Mystery Game': [] },
    posterMatchedQuery: { 'Mystery Game': 'Mystery Game' },
  });
  await waitFor(
    () => page.calls.fetch.some((call) => call.url === '/api/posters'),
    'poster lookup was not made',
  );
  await page.settle();
  const tile = page.els['recap-games'].children[0];
  const art = tile.children.find((child) => child.className === 'poster-tile__art');
  const placeholder = art.children.find((child) => child.className === 'poster-placeholder');
  assert.equal(placeholder.textContent, 'MG');
  assert.equal(art.children.some((child) => child.tagName === 'IMG'), false);
  const cache = JSON.parse(page.storage.get('gamehours.poster-cache.v1'));
  assert.equal(cache['mystery game'].url, '');
  assert.equal(cache['mystery game'].v, 2);
});

test('the client matches an edition suffix from the server result without a base matchedQuery', async () => {
  const poster = 'https://cdn.cloudflare.steamstatic.com/steam/apps/1245620/library_600x900.jpg';
  const period = {
    ...PERIOD,
    games: [{ name: 'Elden Ring Deluxe Edition', seconds: 600, posterUrl: '', days: [] }],
  };
  const summary = { ...SUMMARY, recap: { ...SUMMARY.recap, month: period } };
  const page = runDashboard({
    summary,
    posterResults: {
      'Elden Ring Deluxe Edition': [{ name: 'ELDEN RING', posterUrl: poster }],
    },
    posterMatchedQuery: { 'Elden Ring Deluxe Edition': 'Elden Ring Deluxe Edition' },
  });
  await waitFor(
    () => {
      const tile = page.els['recap-games'].children[0];
      const art = tile && tile.children.find((child) => child.className === 'poster-tile__art');
      return Boolean(art && art.children.find((child) => child.tagName === 'IMG'));
    },
    'edition suffix cover was not matched',
  );
  const tile = page.els['recap-games'].children[0];
  const art = tile.children.find((child) => child.className === 'poster-tile__art');
  const img = art.children.find((child) => child.tagName === 'IMG');
  assert.equal(img.src, poster);
  assert.equal(img.alt, 'Elden Ring Deluxe Edition cover art');
});

const PAGE_EXPECTATIONS = [
  ['recap', 'Your recap'],
  ['overview', 'Overview'],
  ['rhythm', 'Rhythm'],
  ['games', 'Games'],
  ['insights', 'Insights'],
  ['leaderboard', 'Leaderboard'],
  ['manage', 'Manage games'],
];

test('each sidebar item has its own clean URL, title, heading and active nav state', async () => {
  for (const [pageName, heading] of PAGE_EXPECTATIONS) {
    const page = runDashboard({ summary: SUMMARY, pathname: `/dashboard/${pageName}` });
    await page.settle();
    assert.equal(page.els.main.dataset.page, pageName, pageName);
    assert.equal(page.document.title, `${heading}: Game Hours`, pageName);
    assert.equal(page.els['recap-page-title'].textContent, heading, pageName);
    const active = page.navLinks.filter((link) => link.classList.contains('is-active'));
    assert.equal(active.length, 2, `sidebar and phone nav are active for ${pageName}`);
    assert.ok(active.every((link) => link.getAttribute('data-nav') === pageName), pageName);
    assert.equal(
      page.els['leaderboard'].hidden,
      pageName !== 'leaderboard' && pageName !== 'insights',
      `leaderboard visibility on ${pageName}`,
    );
  }
});

test('/dashboard opens Recap without changing the URL', async () => {
  const page = runDashboard({ summary: SUMMARY, pathname: '/dashboard' });
  await page.settle();
  assert.equal(page.els.main.dataset.page, 'recap');
  assert.equal(page.location.pathname, '/dashboard');
  assert.deepEqual(page.calls.pushState, []);
  assert.deepEqual(page.calls.replaceState, []);
});

test('clicking a sidebar link switches pages instantly without another summary request', async () => {
  const page = runDashboard({ summary: SUMMARY, pathname: '/dashboard/recap' });
  await page.settle();
  const summariesBefore = page.calls.fetch.filter((call) => call.url === '/api/summary').length;
  const gamesLink = page.navLinks.find((link) => (
    link.getAttribute('data-nav') === 'games' && link.className.includes('recap-nav__row')
  ));
  gamesLink.click();
  assert.equal(page.els.main.dataset.page, 'games');
  assert.equal(page.document.title, 'Games: Game Hours');
  assert.equal(page.els['recap-page-title'].textContent, 'Games');
  assert.deepEqual(page.calls.pushState, ['/dashboard/games']);
  assert.equal(page.location.pathname, '/dashboard/games');
  assert.equal(page.calls.fetch.filter((call) => call.url === '/api/summary').length, summariesBefore);
  assert.equal(
    page.navLinks.filter((link) => link.getAttribute('data-nav') === 'games' && link.classList.contains('is-active')).length,
    2,
  );
  assert.equal(page.els['leaderboard'].hidden, true);

  const leaderboardLink = page.navLinks.find((link) => (
    link.getAttribute('data-nav') === 'leaderboard' && link.className.includes('recap-nav__row')
  ));
  leaderboardLink.click();
  await page.settle();
  assert.equal(page.els.main.dataset.page, 'leaderboard');
  assert.equal(page.els['leaderboard'].hidden, false);
  assert.ok(page.calls.fetch.some((call) => call.url === '/api/leaderboard'));
});

test('Back and Forward restore the page from the URL with popstate', async () => {
  const page = runDashboard({ summary: SUMMARY, pathname: '/dashboard/rhythm' });
  await page.settle();
  assert.equal(page.els.main.dataset.page, 'rhythm');

  page.location.pathname = '/dashboard/overview';
  page.location.hash = '';
  page.fire('popstate', {});
  assert.equal(page.els.main.dataset.page, 'overview');
  assert.equal(page.document.title, 'Overview: Game Hours');
  assert.equal(page.navLinks.filter((link) => link.getAttribute('data-nav') === 'overview' && link.classList.contains('is-active')).length, 2);

  page.location.pathname = '/dashboard/manage';
  page.fire('popstate', {});
  assert.equal(page.els.main.dataset.page, 'manage');
  assert.equal(page.els['recap-content'].hidden, false);

  page.location.pathname = '/dashboard/rhythm';
  page.fire('popstate', {});
  assert.equal(page.els.main.dataset.page, 'rhythm');
  assert.equal(page.document.title, 'Rhythm: Game Hours');
});

test('old hash links map to the new clean URLs and remove the hash', async () => {
  const map = [
    ['#recap', 'recap'],
    ['#overview', 'overview'],
    ['#rhythm', 'rhythm'],
    ['#library', 'games'],
    ['#games', 'games'],
    ['#insights', 'insights'],
    ['#leaderboard', 'leaderboard'],
    ['#manage', 'manage'],
  ];
  for (const [legacy, expected] of map) {
    const page = runDashboard({ summary: SUMMARY, pathname: '/dashboard', hash: legacy });
    await page.settle();
    assert.equal(page.els.main.dataset.page, expected, legacy);
    assert.equal(page.location.pathname, `/dashboard/${expected}`, legacy);
    assert.equal(page.location.hash, '', `${legacy} hash is removed`);
    assert.deepEqual(page.calls.replaceState, [`/dashboard/${expected}`], legacy);
  }
});

test('a hash change after load also maps to the clean page', async () => {
  const page = runDashboard({ summary: SUMMARY, pathname: '/dashboard/recap' });
  await page.settle();
  page.location.hash = '#library';
  page.fire('hashchange', {});
  assert.equal(page.els.main.dataset.page, 'games');
  assert.equal(page.location.pathname, '/dashboard/games');
  assert.deepEqual(page.calls.replaceState, ['/dashboard/games']);
});

test('an unknown dashboard path falls back to Recap with a clean URL', async () => {
  const page = runDashboard({ summary: SUMMARY, pathname: '/dashboard/unknown' });
  await page.settle();
  assert.equal(page.els.main.dataset.page, 'recap');
  assert.equal(page.location.pathname, '/dashboard/recap');
  assert.deepEqual(page.calls.replaceState, ['/dashboard/recap']);
});

test('a locked username shows the real unlock date and disables only the username edit', async () => {
  const until = '2027-01-04T12:00:00.000Z';
  const page = runDashboard({
    summary: SUMMARY,
    pathname: '/dashboard/leaderboard',
    initialAccount: {
      username: 'Sparta',
      displayName: 'Sparta',
      leaderboardOptIn: true,
      usernameLocked: true,
      usernameLockedUntil: until,
    },
  });
  await page.settle();
  const label = new Date(until).toLocaleDateString(undefined, { year: 'numeric', month: 'long', day: 'numeric' });
  assert.equal(page.els['leaderboard-lock-note'].hidden, false);
  assert.match(page.els['leaderboard-lock-note'].textContent, new RegExp(`Username locked until ${label}`));
  assert.equal(page.els['leaderboard-username'].readOnly, true);
  assert.equal(page.els['save-username'].disabled, true);
  assert.equal(page.els['leaderboard-opt-in'].disabled, false);
  const before = page.calls.fetch.length;
  await page.els['username-form'].dispatch('submit', { preventDefault() {} });
  await page.settle();
  assert.equal(page.calls.fetch.length, before, 'a locked form sends no account request');
  assert.match(page.els['leaderboard-account-note'].textContent, /locked/i);
});

test('turning the leaderboard off works while the username is locked', async () => {
  const until = '2027-01-04T12:00:00.000Z';
  const page = runDashboard({
    summary: SUMMARY,
    pathname: '/dashboard/leaderboard',
    initialAccount: {
      username: 'Sparta',
      displayName: 'Sparta',
      leaderboardOptIn: true,
      usernameLocked: true,
      usernameLockedUntil: until,
    },
  });
  await page.settle();
  page.els['leaderboard-opt-in'].checked = false;
  await page.els['leaderboard-opt-in'].dispatch('change');
  await page.settle();
  const toggle = page.calls.fetch.filter((call) => call.url === '/api/account').find((call) => call.body.action === 'leaderboard');
  assert.ok(toggle, 'leaderboard toggle request was sent');
  assert.equal(toggle.body.leaderboardOptIn, false);
  assert.equal(page.accountState.leaderboardOptIn, false);
  assert.equal(page.els['leaderboard-opt-in'].checked, false);
  assert.equal(page.els['leaderboard-opt-in'].disabled, false);
  assert.equal(page.els['leaderboard-username'].readOnly, true);
  assert.equal(page.els['save-username'].disabled, true);
  assert.equal(page.els['leaderboard-lock-note'].hidden, false);
  assert.match(page.els['leaderboard-account-note'].textContent, /You are off the public leaderboard/);
});

test('a server lock reply shows the unlock date and locks the form', async () => {
  const page = runDashboard({ summary: SUMMARY, pathname: '/dashboard/leaderboard' });
  await page.settle();
  const until = '2027-01-04T12:00:00.000Z';
  page.accountState.usernameLocked = true;
  page.accountState.usernameLockedUntil = until;
  page.els['leaderboard-username'].value = 'Another_Name';
  await page.els['username-form'].dispatch('submit', { preventDefault() {} });
  await page.settle();
  const label = new Date(until).toLocaleDateString(undefined, { year: 'numeric', month: 'long', day: 'numeric' });
  assert.equal(page.els['leaderboard-lock-note'].hidden, false);
  assert.match(page.els['leaderboard-lock-note'].textContent, new RegExp(`Username locked until ${label}`));
  assert.equal(page.els['leaderboard-account-note'].hidden, false);
  assert.match(page.els['leaderboard-account-note'].textContent, new RegExp(`Username is locked until ${label}`));
  assert.equal(page.els['leaderboard-username'].readOnly, true);
  assert.equal(page.els['save-username'].disabled, true);
  assert.equal(page.els['leaderboard-opt-in'].disabled, false);
  assert.equal(page.accountState.username, '');
});

test('chart zones are buttons with roving tabindex and arrow key navigation', async () => {
  const page = runDashboard({ summary: SUMMARY });
  await page.settle();
  const zones = [];
  const walk = (node) => {
    if (!node || !node.children) return;
    if (String(node.className || '').split(/\s+/).includes('rhythm__zone')) zones.push(node);
    for (const child of node.children) walk(child);
  };
  walk(page.els['recap-bars']);
  assert.ok(zones.length > 1, 'expected chart day zones');
  assert.equal(zones[0].tagName, 'BUTTON');
  assert.equal(zones[0].getAttribute('tabindex'), '0');
  assert.equal(zones[1].getAttribute('tabindex'), '-1');
  assert.match(zones[0].getAttribute('aria-label'), /: /);
  zones[0].dispatch('keydown', { key: 'ArrowRight', preventDefault() {} });
  assert.equal(zones[0].getAttribute('tabindex'), '-1');
  assert.equal(zones[1].getAttribute('tabindex'), '0');
  assert.equal(zones[1].focused, true);
  zones[1].dispatch('keydown', { key: 'Home', preventDefault() {} });
  assert.equal(zones[0].getAttribute('tabindex'), '0');
  assert.equal(zones[0].focused, true);
});

test('a game icon shows instead of initials and falls back cleanly when the image fails', async () => {
  const icon = 'data:image/png;base64,iVBORw0KGgo=';
  const period = {
    ...PERIOD,
    games: [{ name: 'Counter-Strike 2', seconds: 3600, posterUrl: '', iconUrl: icon }],
  };
  const summary = {
    ...SUMMARY,
    games: [{ name: 'Counter-Strike 2', source: 'Steam', seconds: 3600, days: [], iconUrl: icon }],
    recap: { ...SUMMARY.recap, month: period },
  };
  const page = runDashboard({ summary });
  await page.settle();
  const tile = page.els['recap-games'].children[0];
  const art = tile.children.find((child) => child.className === 'poster-tile__art');
  const placeholder = art.children.find((child) => child.className === 'poster-placeholder');
  assert.equal(placeholder.textContent, 'C2');
  const iconImg = placeholder.children.find((child) => child.className === 'poster-placeholder__icon');
  assert.ok(iconImg, 'missing poster icon');
  assert.equal(iconImg.src, icon);
  assert.equal(iconImg.loading, 'lazy');
  assert.equal(iconImg.decoding, 'async');
  assert.equal(iconImg.alt, '', 'decorative icon has empty alt');
  assert.equal(iconImg.hidden, true, 'icon waits for load');
  assert.equal(placeholder.classList.contains('has-icon'), false);
  iconImg.dispatch('load');
  assert.equal(iconImg.hidden, false);
  assert.equal(placeholder.classList.contains('has-icon'), true, 'initials hide after the icon loads');
  iconImg.dispatch('error');
  assert.equal(iconImg.hidden, true, 'broken image is hidden');
  assert.equal(placeholder.classList.contains('has-icon'), false, 'initials return after an error');

  const row = page.els.games.children[0];
  const main = row.children.find((child) => child.className === 'game__main');
  const avatar = main.children.find((child) => child.className === 'game__avatar');
  assert.equal(avatar.textContent, 'C2');
  const avatarImg = avatar.children.find((child) => child.className === 'game__avatar__icon');
  assert.ok(avatarImg, 'missing manage list icon');
  assert.equal(avatarImg.src, icon);
  avatarImg.dispatch('load');
  assert.equal(avatar.classList.contains('has-icon'), true);
  avatarImg.dispatch('error');
  assert.equal(avatar.classList.contains('has-icon'), false);
});

test('an old Steam row gets a capsule icon and an unsafe icon value is ignored', async () => {
  const poster = 'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_600x900.jpg';
  const period = {
    ...PERIOD,
    games: [
      { name: 'Euro Truck Simulator 2 Latest', seconds: 491, posterUrl: poster, days: [] },
      { name: 'Unsafe Game', seconds: 17, posterUrl: '', iconUrl: 'javascript:alert(1)', days: [] },
    ],
  };
  const summary = { ...SUMMARY, recap: { ...SUMMARY.recap, month: period } };
  const page = runDashboard({ summary });
  await page.settle();
  const art = (tile) => tile.children.find((child) => child.className === 'poster-tile__art');
  const placeholderIcon = (tile) => {
    const placeholder = art(tile).children.find((child) => child.className === 'poster-placeholder');
    return placeholder.children.find((child) => child.className === 'poster-placeholder__icon');
  };
  const steamTile = page.els['recap-games'].children[0];
  const steamIcon = placeholderIcon(steamTile);
  assert.ok(steamIcon, 'Steam capsule icon was not drawn');
  assert.equal(
    steamIcon.src,
    'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/capsule_231x87.jpg',
  );
  const unsafeTile = page.els['recap-games'].children[1];
  assert.equal(placeholderIcon(unsafeTile), undefined, 'unsafe icon URL must not make an image');
  const unsafePlaceholder = art(unsafeTile).children.find((child) => child.className === 'poster-placeholder');
  assert.equal(unsafePlaceholder.textContent, 'UG');
});

test('the dashboard theme wipe disables transitions until the view transition finishes and ignores extra clicks', async () => {
  let release;
  const finished = new Promise((resolve) => { release = resolve; });
  let calls = 0;
  const page = runDashboard({
    summary: SUMMARY,
    reduceMotion: false,
    initialStorage: { 'gamehours.theme': 'dark' },
    startViewTransition(commit) {
      calls += 1;
      commit();
      return { finished };
    },
  });
  await page.settle();
  page.els['theme-toggle'].dispatch('click', { clientX: 20, clientY: 20 });
  assert.equal(calls, 1);
  assert.equal(page.root.classList.contains('theme-switching'), true);
  assert.equal(page.root.classList.contains('theme-wipe'), true);
  assert.equal(page.root.dataset.theme, 'light');
  assert.equal(page.els['theme-toggle'].getAttribute('aria-label'), 'Switch to dark theme');
  page.els['theme-toggle'].dispatch('click');
  assert.equal(calls, 1, 'a second click during the wipe is ignored');
  assert.equal(page.root.dataset.theme, 'light');
  assert.equal(page.root.classList.contains('theme-switching'), true);
  release();
  await page.settle();
  assert.equal(page.root.classList.contains('theme-switching'), false);
  assert.equal(page.root.classList.contains('theme-wipe'), false);
});

test('a thrown dashboard view transition still switches theme and clears the switching class', async () => {
  const page = runDashboard({
    summary: SUMMARY,
    reduceMotion: false,
    initialStorage: { 'gamehours.theme': 'dark' },
    startViewTransition() { throw new Error('view transition failed'); },
  });
  await page.settle();
  page.els['theme-toggle'].dispatch('click');
  assert.equal(page.storage.get('gamehours.theme'), 'light');
  assert.equal(page.root.dataset.theme, 'light');
  assert.equal(page.root.classList.contains('theme-switching'), false);
  assert.equal(page.root.classList.contains('theme-wipe'), false);
});

test('switching the period reuses the manage games rows instead of rebuilding them', async () => {
  const page = runDashboard({ summary: SUMMARY });
  await page.settle();
  const rows = page.els.games.children;
  assert.ok(rows.length > 0, 'the manage list has rows');
  const firstRow = rows[0];
  const before = rows.length;
  page.els['period-prev'].click();
  await page.settle();
  const summaryCalls = page.calls.fetch.filter((call) => call.url === '/api/summary').length;
  assert.ok(summaryCalls >= 2, 'the period switch loaded fresh summary data');
  assert.equal(page.els.games.children.length, before);
  assert.equal(page.els.games.children[0], firstRow, 'the existing row element is reused');
});

test('switching the period keeps week bars, freshness and goal nodes when the summary is unchanged', async () => {
  const page = runDashboard({ summary: { ...SUMMARY, dailyGoalMinutes: 30 } });
  await page.settle();
  const weekBars = page.els['side-week-bars'].children[0];
  const mobileBars = page.els['mobile-week-bars'].children[0];
  assert.ok(weekBars && mobileBars, 'week bars rendered');
  page.els['period-prev'].click();
  await page.settle();
  assert.equal(page.els['side-week-bars'].children[0], weekBars, 'desktop week bars are reused');
  assert.equal(page.els['mobile-week-bars'].children[0], mobileBars, 'mobile week bars are reused');
  assert.equal(page.els['side-goal'].hidden, false);
  assert.equal(page.els['mobile-goal'].hidden, false);
});
