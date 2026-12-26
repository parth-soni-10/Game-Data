// Tests for the leaderboard player popup, play-day heatmap and period filters.
// Run with: node --test tests/leaderboard-popup.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const html = readFileSync(new URL('../web/leaderboard.html', import.meta.url), 'utf8');
const source = readFileSync(new URL('../web/js/leaderboard.js', import.meta.url), 'utf8');

function makeEl(tag = 'div') {
  let text = '';
  const attrs = new Map();
  const classes = new Set();
  const listeners = new Map();
  const el = {
    tagName: tag.toUpperCase(),
    dataset: {},
    hidden: false,
    value: '',
    href: '',
    isConnected: true,
    focused: false,
    children: [],
    style: { setProperty() {} },
    classList: {
      add(...names) { for (const name of names) classes.add(name); },
      remove(...names) { for (const name of names) classes.delete(name); },
      toggle(name, on) { if (on) classes.add(name); else classes.delete(name); },
      contains(name) { return classes.has(name); },
    },
    addEventListener(type, fn) {
      if (!listeners.has(type)) listeners.set(type, []);
      listeners.get(type).push(fn);
    },
    setAttribute(name, value) { attrs.set(name, String(value)); },
    getAttribute(name) { return attrs.has(name) ? attrs.get(name) : null; },
    appendChild(child) { this.children.push(child); return child; },
    append(...items) { this.children.push(...items); },
    focus() { this.focused = true; },
    dispatch(type, event = { preventDefault() {} }) {
      for (const fn of listeners.get(type) || []) fn(event);
    },
  };
  Object.defineProperty(el, 'textContent', {
    get() { return text; },
    set(value) { text = String(value); if (text === '') el.children = []; },
  });
  return el;
}

function walk(node, out = []) {
  if (!node) return out;
  out.push(node);
  for (const child of node.children || []) walk(child, out);
  return out;
}

function textOf(node) {
  return walk(node).map((n) => String(n.textContent || '')).join(' ').trim();
}

const ids = [
  'leaderboard-status', 'leaderboard-content', 'leaderboard-games', 'leaderboard-users',
  'leaderboard-games-empty', 'leaderboard-users-empty', 'leaderboard-range', 'leaderboard-foot',
  'leaderboard-games-note', 'leaderboard-users-note',
  'theme-toggle', 'leaderboard-search', 'leaderboard-search-input', 'leaderboard-search-status',
  'leaderboard-search-results', 'leaderboard-profile', 'leaderboard-profile-name',
  'leaderboard-profile-body', 'leaderboard-profile-close', 'leaderboard-profile-backdrop',
];

function runPage(fetchImpl, { search = '' } = {}) {
  const els = Object.fromEntries(ids.map((id) => [id, makeEl()]));
  for (const id of ids) els[id].id = id;
  els['leaderboard-search-results'].hidden = true;
  els['leaderboard-profile'].hidden = true;
  els['leaderboard-games-empty'].hidden = true;
  els['leaderboard-users-empty'].hidden = true;
  const rangeButtons = ['week', 'month', 'all'].map((value) => {
    const button = makeEl('button');
    button.dataset.range = value;
    button.setAttribute('aria-pressed', value === 'all' ? 'true' : 'false');
    return button;
  });
  const document = {
    documentElement: makeEl('html'),
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
    querySelectorAll(selector) {
      if (selector === '[data-range]') return rangeButtons;
      return [];
    },
  };
  const window = { matchMedia: () => ({ matches: false, addEventListener() {} }), location: { search } };
  vm.runInNewContext(source, {
    window, document, localStorage: { getItem: () => null, setItem() {} },
    fetch: fetchImpl, AbortController, setTimeout, clearTimeout, console, Date, Map,
  }, { filename: 'leaderboard.js' });
  const settle = async () => {
    await new Promise((r) => setTimeout(r, 0));
    await new Promise((r) => setTimeout(r, 0));
  };
  return { els, rangeButtons, settle };
}

const profilePayload = {
  ok: true,
  public: true,
  profile: {
    displayName: 'Parth_7',
    totalSeconds: 9000,
    sessionCount: 12,
    topGames: [{ name: 'Hades II', seconds: 7200 }],
    recentActivity: [{ game: 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 600 }],
    playDays: [
      { date: new Date().toISOString().slice(0, 10), seconds: 3600 },
      { date: '2026-01-01', seconds: 1200 },
    ],
  },
};

function boardFetch(profileCalls) {
  return async (url) => {
    const text = String(url);
    if (text.startsWith('/api/profile')) {
      profileCalls.push(text);
      return { ok: true, status: 200, json: async () => profilePayload };
    }
    if (text.startsWith('/api/leaderboard?period=')) {
      const period = text.split('=')[1];
      return {
        ok: true, status: 200,
        json: async () => ({ ok: true, range: period, rangeLabel: period === 'week' ? 'This week' : 'This month', games: [], players: [] }),
      };
    }
    return {
      ok: true, status: 200,
      json: async () => ({
        ok: true, range: 'all', rangeLabel: 'All time', games: [],
        players: [{ rank: 1, username: 'Parth_7', seconds: 9000 }],
      }),
    };
  };
}

test('the popup markup is a keyboard reachable modal with close button and backdrop', () => {
  assert.match(html, /id="leaderboard-profile"[^>]*hidden/);
  assert.match(html, /class="[^"]*leaderboard-profile__panel"[^>]*role="dialog" aria-modal="true" aria-labelledby="leaderboard-profile-title"/);
  assert.match(html, /id="leaderboard-profile-close" aria-label="Close player profile"/);
  assert.match(html, /id="leaderboard-profile-backdrop"/);
  assert.match(html, /id="leaderboard-profile-body"/);
});

test('clicking a top player opens the popup with details and the play-day heatmap', async () => {
  const profileCalls = [];
  const page = runPage(boardFetch(profileCalls));
  await page.settle();
  const playerLink = page.els['leaderboard-users'].children[0].children[0];
  let prevented = false;
  playerLink.dispatch('click', { preventDefault() { prevented = true; }, button: 0 });
  await page.settle();
  assert.equal(prevented, true, 'plain click opens the popup instead of leaving the page');
  assert.deepEqual(profileCalls, ['/api/profile?name=Parth_7']);
  assert.equal(page.els['leaderboard-profile'].hidden, false);
  assert.equal(page.els['leaderboard-profile-name'].textContent, 'Parth_7');
  const body = textOf(page.els['leaderboard-profile-body']);
  assert.match(body, /Total play time/);
  assert.match(body, /2h 30m 00s/);
  assert.match(body, /Sessions/);
  assert.match(body, /Top games/);
  assert.match(body, /Hades II/);
  assert.match(body, /Recent activity/);
  assert.match(body, /Play days/);
  const nodes = walk(page.els['leaderboard-profile-body']);
  const grid = nodes.find((n) => n.className === 'leaderboard-heatmap' || (n.classList && n.classList.contains('leaderboard-heatmap')));
  assert.ok(grid, 'heatmap grid exists');
  assert.equal(grid.children.length, 182, '26 weeks of days');
  assert.match(grid.getAttribute('aria-label'), /day with play time|days with play time/);
  const playedToday = grid.children[181];
  assert.equal(playedToday.classList.contains('is-played'), true, 'today with play time is marked');
  assert.match(playedToday.className, /is-level-4/, 'the highest day gets the strongest level');
  assert.match(grid.children[180].className, /is-level-0/, 'a day without play time is level 0');
  assert.match(playedToday.getAttribute('aria-label'), /^(Mon|Tue|Wed|Thu|Fri|Sat|Sun) \d{1,2} (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec) · 1h$/);
  assert.match(grid.children[180].getAttribute('aria-label'), /^\d{1,2} (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec) · 0m$/);
  assert.equal(playedToday.getAttribute('data-tooltip'), playedToday.getAttribute('aria-label'), 'heatmap cells use the shared tooltip');
  assert.equal(nodes.some((n) => n.className === 'leaderboard-heatmap__tip'), false, 'the old heatmap-only tip is gone');
  assert.equal(page.els['leaderboard-profile-close'].focused, true, 'focus moves into the popup');
});

test('the popup closes with X, Escape and a click outside, and returns focus', async () => {
  for (const how of ['close', 'escape', 'backdrop']) {
    const page = runPage(boardFetch([]));
    await page.settle();
    const link = page.els['leaderboard-users'].children[0].children[0];
    link.dispatch('click', { preventDefault() {}, button: 0 });
    await page.settle();
    assert.equal(page.els['leaderboard-profile'].hidden, false);
    if (how === 'close') page.els['leaderboard-profile-close'].dispatch('click');
    if (how === 'escape') {
      let prevented = false;
      page.els['leaderboard-profile'].dispatch('keydown', { key: 'Escape', preventDefault() { prevented = true; } });
      assert.equal(prevented, true);
    }
    if (how === 'backdrop') page.els['leaderboard-profile-backdrop'].dispatch('click');
    assert.equal(page.els['leaderboard-profile'].hidden, true, `${how} closes the popup`);
    assert.equal(link.focused, true, `${how} returns focus to the player row`);
  }
});

test('the full player row is one link, and an open profile makes the rest of the page inert', async () => {
  assert.match(source, /row\.className = 'leaderboard-player-row'/);
  assert.match(source, /row\.append\(line, track\)/);
  assert.match(source, /setProfileBackgroundInert\(true\)/);
  assert.match(source, /setProfileBackgroundInert\(false\)/);
  const page = runPage(boardFetch([]));
  await page.settle();
  const row = page.els['leaderboard-users'].children[0].children[0];
  assert.equal(row.className, 'leaderboard-player-row');
  assert.equal(row.getAttribute('href'), '/leaderboard?player=Parth_7');
  const line = row.children[0];
  assert.equal(line.children[0].textContent, '1');
  assert.equal(line.children[1].textContent, 'Parth_7');
  assert.ok(row.children[1].className.includes('ranked__track'), 'the bar is part of the clickable row');
  const header = makeEl('header');
  page.els['leaderboard-profile'].parentElement = { children: [header, page.els['leaderboard-profile']] };
  row.dispatch('click', { preventDefault() {}, button: 0 });
  await page.settle();
  assert.equal(page.els['leaderboard-profile'].hidden, false);
  assert.equal(header.inert, true, 'page behind the dialog is inert while it is open');
  page.els['leaderboard-profile-close'].dispatch('click');
  assert.equal(header.inert, false, 'inert is removed when the dialog closes');
});

test('search results open the same popup and a private profile shows the notice inside it', async () => {
  const profileCalls = [];
  const page = runPage(async (url) => {
    const text = String(url);
    if (text.startsWith('/api/profile')) {
      profileCalls.push(text);
      return { ok: true, status: 200, json: async () => ({ ok: true, public: false }) };
    }
    if (text.startsWith('/api/leaderboard?q=')) {
      return { ok: true, status: 200, json: async () => ({ ok: true, query: 'par', matches: [{ rank: 1, username: 'Parth_7', seconds: 9000 }] }) };
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, games: [], players: [] }) };
  });
  await page.settle();
  page.els['leaderboard-search-input'].value = 'par';
  await page.els['leaderboard-search'].dispatch('submit', { preventDefault() {} });
  await page.settle();
  const link = page.els['leaderboard-search-results'].children[0].children[0];
  link.dispatch('click', { preventDefault() {}, button: 0 });
  await page.settle();
  assert.deepEqual(profileCalls, ['/api/profile?name=Parth_7']);
  assert.equal(page.els['leaderboard-profile'].hidden, false);
  assert.equal(textOf(page.els['leaderboard-profile-body']), 'This profile is private. Its stats are hidden.');
});

test('period filter buttons fetch week, month and all time and update the label', async () => {
  const urls = [];
  const page = runPage(async (url) => {
    urls.push(String(url));
    const text = String(url);
    if (text.includes('period=week')) {
      return { ok: true, status: 200, json: async () => ({ ok: true, range: 'week', rangeLabel: 'This week', games: [], players: [] }) };
    }
    if (text.includes('period=month')) {
      return { ok: true, status: 200, json: async () => ({ ok: true, range: 'month', rangeLabel: 'This month', games: [], players: [] }) };
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, range: 'all', rangeLabel: 'All time', games: [], players: [] }) };
  });
  await page.settle();
  assert.deepEqual(urls, ['/api/leaderboard']);
  const [week, month, all] = page.rangeButtons;
  week.dispatch('click');
  await page.settle();
  assert.match(urls.at(-1), /^\/api\/leaderboard\?period=week$/);
  assert.match(page.els['leaderboard-range'].textContent, /^This week play time/);
  assert.equal(page.els['leaderboard-games-note'].textContent, 'Most played this week.');
  assert.equal(page.els['leaderboard-users-note'].textContent, 'Most play time this week.');
  assert.equal(week.getAttribute('aria-pressed'), 'true');
  assert.equal(all.getAttribute('aria-pressed'), 'false');
  month.dispatch('click');
  await page.settle();
  assert.match(urls.at(-1), /^\/api\/leaderboard\?period=month$/);
  assert.match(page.els['leaderboard-range'].textContent, /^This month play time/);
  assert.equal(page.els['leaderboard-games-note'].textContent, 'Most played this month.');
  assert.equal(page.els['leaderboard-users-note'].textContent, 'Most play time this month.');
  all.dispatch('click');
  await page.settle();
  assert.equal(urls.at(-1), '/api/leaderboard');
  assert.match(page.els['leaderboard-range'].textContent, /^All time play time/);
  assert.equal(page.els['leaderboard-games-note'].textContent, 'Most played, all time.');
  assert.equal(page.els['leaderboard-users-note'].textContent, 'Most play time, all time.');
  const before = urls.length;
  all.dispatch('click');
  await page.settle();
  assert.equal(urls.length, before, 'the active filter does not refetch');
});

test('closing the popup before the profile loads keeps it closed', async () => {
  let release;
  const pending = new Promise((resolve) => { release = resolve; });
  const page = runPage(async (url) => {
    if (String(url).startsWith('/api/profile')) {
      await pending;
      return { ok: true, status: 200, json: async () => profilePayload };
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, range: 'all', rangeLabel: 'All time', games: [], players: [{ rank: 1, username: 'Parth_7', seconds: 9000 }] }) };
  });
  await page.settle();
  const link = page.els['leaderboard-users'].children[0].children[0];
  link.dispatch('click', { preventDefault() {}, button: 0 });
  page.els['leaderboard-profile-close'].dispatch('click');
  release();
  await page.settle();
  await page.settle();
  assert.equal(page.els['leaderboard-profile'].hidden, true, 'the late response must not reopen the closed popup');
  assert.equal(page.els['leaderboard-profile-body'].textContent, '');
});

test('a failed period switch keeps its label and notes in step and lets the same filter retry', async () => {
  let failWeek = true;
  let weekRequests = 0;
  const page = runPage(async (url) => {
    const text = String(url);
    if (text.includes('period=week')) {
      weekRequests += 1;
      if (failWeek) return { ok: false, status: 502, json: async () => ({ error: 'unavailable' }) };
      return { ok: true, status: 200, json: async () => ({ ok: true, range: 'week', rangeLabel: 'This week', games: [], players: [] }) };
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, range: 'all', rangeLabel: 'All time', games: [], players: [] }) };
  });
  await page.settle();
  const [week] = page.rangeButtons;
  week.dispatch('click');
  await page.settle();
  assert.equal(weekRequests, 1);
  assert.equal(page.els['leaderboard-content'].hidden, true);
  assert.equal(page.els['leaderboard-status'].textContent, 'Could not load the leaderboard right now. Try again soon.');
  assert.match(page.els['leaderboard-range'].textContent, /^This week play time/);
  assert.equal(page.els['leaderboard-games-note'].textContent, 'Most played this week.');
  assert.equal(page.els['leaderboard-users-note'].textContent, 'Most play time this week.');
  assert.equal(week.getAttribute('aria-pressed'), 'true');
  failWeek = false;
  week.dispatch('click');
  await page.settle();
  assert.equal(weekRequests, 2, 'the failed filter can be retried by clicking it again');
  assert.equal(page.els['leaderboard-content'].hidden, false);
  assert.equal(page.els['leaderboard-status'].textContent, '');
  assert.equal(page.els['leaderboard-status'].hidden, true);
});

test('a direct ?player= URL still opens the popup for that player', async () => {
  const page = runPage(boardFetch([]), { search: '?player=Parth_7' });
  await page.settle();
  assert.equal(page.els['leaderboard-profile'].hidden, false);
  assert.equal(page.els['leaderboard-profile-name'].textContent, 'Parth_7');
});
