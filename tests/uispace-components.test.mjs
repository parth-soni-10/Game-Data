// Tests for the website components rebuilt from uispace ideas in plain HTML,
// CSS and JS: the About FAQ accordion, the leaderboard period toggle group,
// the Top games data pager and the play-day heatmap tooltip.
// Run with: node --test tests/uispace-components.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const read = (path) => readFileSync(new URL(`../web/${path}`, import.meta.url), 'utf8');
const about = read('about.html');
const leaderboard = read('leaderboard.html');
const siteCss = read('css/site.css');
const recapCss = read('css/recap.css');
const siteJs = read('js/site.js');
const leaderboardJs = read('js/leaderboard.js');

function makeEl(tag = 'div') {
  let text = '';
  const attrs = new Map();
  const classes = new Set();
  const listeners = new Map();
  const el = {
    tagName: tag.toUpperCase(),
    dataset: {},
    hidden: false,
    disabled: false,
    value: '',
    href: '',
    isConnected: true,
    focused: false,
    tabIndex: -1,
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
    removeAttribute(name) { attrs.delete(name); },
    appendChild(child) { this.children.push(child); return child; },
    append(...items) { this.children.push(...items); },
    focus() { this.focused = true; },
    click() { this.dispatch('click'); },
    dispatch(type, event = { preventDefault() {} }) {
      for (const fn of listeners.get(type) || []) fn(event);
    },
  };
  Object.defineProperty(el, 'className', {
    get() { return [...classes].join(' '); },
    set(value) { classes.clear(); for (const name of String(value).split(/\s+/).filter(Boolean)) classes.add(name); },
  });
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

test('the About FAQ is a real accordion: each question is a button that controls its answer', () => {
  assert.match(about, /<script src="\/js\/site\.js" defer><\/script>/);
  const itemCount = (about.match(/class="faq__item"/g) || []).length;
  assert.equal(itemCount, 5, 'all five real FAQ items are in the accordion');
  const triggers = [...about.matchAll(/<button class="faq__trigger" type="button" id="(faq-q\d)" aria-expanded="(true|false)" aria-controls="(faq-a\d)">/g)];
  assert.equal(triggers.length, 5);
  assert.equal(triggers[0][2], 'true', 'the first answer starts open');
  for (const [, qid, , aid] of triggers) {
    assert.match(about, new RegExp(`<div class="faq__panel" id="${aid}" role="region" aria-labelledby="${qid}">`));
  }
  assert.match(about, /<h3>\s*<button class="faq__trigger"/, 'each header keeps the h3 heading order');
  assert.match(about, /<span>Is Game Hours free\?<\/span>/);
  assert.match(about, /<span>How do I remove my data\?<\/span>/);
  for (const question of ['Does Game Hours need an internet connection?', 'How does Game Hours detect games?', 'What data syncs to the website?']) {
    assert.ok(about.includes(`<span>${question}</span>`), `question kept: ${question}`);
  }
  assert.doesNotMatch(about, /<nav[^>]*class="faq"/, 'the accordion is not a nav');
  assert.ok(!/class="faq__panel"[^>]*hidden/.test(about), 'answers stay in the HTML before JavaScript runs');
});

test('the FAQ accordion opens one answer at a time, closes on a second press and hides the rest', () => {
  const triggers = ['q1', 'q2', 'q3', 'q4', 'q5'].map((id) => {
    const button = makeEl('button');
    button.setAttribute('id', `faq-${id}`);
    button.setAttribute('aria-controls', `faq-a${id.slice(1)}`);
    button.setAttribute('aria-expanded', id === 'q1' ? 'true' : 'false');
    return button;
  });
  const panels = Object.fromEntries(['a1', 'a2', 'a3', 'a4', 'a5'].map((id) => [`faq-${id}`, makeEl()]));
  const accordion = makeEl();
  accordion.querySelectorAll = (selector) => (selector === '.faq__trigger' ? triggers : []);
  const document = {
    getElementById(id) { return panels[id] || null; },
    querySelector() { return null; },
    querySelectorAll(selector) { return selector === '[data-accordion]' ? [accordion] : []; },
  };
  vm.runInNewContext(siteJs, {
    window: { matchMedia: () => ({ matches: false }) },
    document,
    Intl,
    console,
  }, { filename: 'site.js' });

  assert.equal(panels['faq-a1'].hidden, false);
  for (const id of ['a2', 'a3', 'a4', 'a5']) assert.equal(panels[`faq-${id}`].hidden, true, `${id} starts closed`);

  triggers[1].click();
  assert.equal(triggers[1].getAttribute('aria-expanded'), 'true');
  assert.equal(panels['faq-a2'].hidden, false);
  assert.equal(triggers[0].getAttribute('aria-expanded'), 'false');
  assert.equal(panels['faq-a1'].hidden, true, 'opening one closes the other');

  triggers[1].click();
  assert.equal(triggers[1].getAttribute('aria-expanded'), 'false');
  assert.equal(panels['faq-a2'].hidden, true, 'a second press closes the open answer');
  for (const id of ['a1', 'a3', 'a4', 'a5']) assert.equal(panels[`faq-${id}`].hidden, true);
});

test('the leaderboard period filter is a toggle group with a sliding pill and roving tab stop', () => {
  const group = leaderboard.match(/<div class="leaderboard-ranges"[^>]*>([\s\S]*?)<\/div>/)?.[0] || '';
  assert.match(group, /role="group" aria-label="Leaderboard period" data-active="all"/);
  assert.match(group, /<span class="leaderboard-ranges__pill" aria-hidden="true"><\/span>/);
  const buttons = [...group.matchAll(/<button class="leaderboard-range[^"]*" type="button" data-range="(week|month|all)" aria-pressed="(true|false)" tabindex="(-?1|0)"[^>]*>([^<]+)<\/button>/g)];
  assert.deepEqual(buttons.map((m) => m[1]), ['week', 'month', 'all']);
  assert.deepEqual(buttons.map((m) => m[2]), ['false', 'false', 'true']);
  assert.deepEqual(buttons.map((m) => m[3]), ['-1', '-1', '0']);
  assert.deepEqual(buttons.map((m) => m[4]), ['Week', 'Month', 'All time']);
});

test('the Top games pager is a labelled nav with page buttons, previous/next and a live status', () => {
  const pager = leaderboard.match(/<nav class="leaderboard-pager"[\s\S]*?<\/nav>/)?.[0] || '';
  assert.match(pager, /id="leaderboard-games-pager" aria-label="Top games pages" hidden>/);
  assert.match(pager, /id="leaderboard-games-prev" aria-label="Previous page of top games">Previous</);
  assert.match(pager, /<ul class="leaderboard-pager__pages" id="leaderboard-games-pages"><\/ul>/);
  assert.match(pager, /id="leaderboard-games-next" aria-label="Next page of top games">Next</);
  assert.match(pager, /id="leaderboard-games-status" role="status" aria-live="polite"><\/p>/);
});

test('the new components use the site colours, 44px targets and reduced motion', () => {
  const faq = siteCss.slice(siteCss.indexOf('.faq {'), siteCss.indexOf('/* Sign in page */'));
  assert.match(faq, /\.faq__trigger\s*\{[^}]*min-height:\s*3\.25rem/);
  assert.match(faq, /\.faq__trigger:focus-visible\s*\{[^}]*outline:\s*2\.5px solid var\(--ink\)/);
  assert.match(faq, /@media \(prefers-reduced-motion: no-preference\)[\s\S]*\.faq__panel:not\(\[hidden\]\)/);
  assert.match(faq, /@media \(prefers-reduced-motion: reduce\)[\s\S]*\.faq__panel:not\(\[hidden\]\)\s*\{[^}]*animation:\s*none/);
  assert.match(faq, /@keyframes faq-open/);

  const ranges = recapCss.slice(recapCss.indexOf('.leaderboard-ranges {'), recapCss.indexOf('/* Top games data pager'));
  assert.match(ranges, /display:\s*inline-grid/);
  assert.match(ranges, /grid-template-columns:\s*repeat\(3,\s*minmax\(0,\s*1fr\)\)/);
  assert.match(ranges, /\.leaderboard-ranges__pill\s*\{[^}]*background:\s*var\(--recap-accent-soft\)/);
  assert.match(ranges, /\.leaderboard-ranges__pill\s*\{[^}]*border:\s*1px solid var\(--recap-accent\)/);
  assert.match(ranges, /\.leaderboard-range\.is-active[^{]*\{[^}]*color:\s*var\(--recap-accent\)/);
  assert.match(ranges, /data-active='month'\]\s*\.leaderboard-ranges__pill\s*\{[^}]*translateX\(100%\)/);
  assert.match(ranges, /data-active='all'\]\s*\.leaderboard-ranges__pill\s*\{[^}]*translateX\(200%\)/);
  assert.match(ranges, /\.leaderboard-range\s*\{[^}]*min-height:\s*2\.75rem/);
  assert.match(ranges, /@media \(prefers-reduced-motion: no-preference\)\s*\{\s*\.leaderboard-ranges__pill\s*\{[^}]*transition:\s*transform/);

  const pager = recapCss.slice(recapCss.indexOf('.leaderboard-pager {'), recapCss.indexOf('/* Player profile popup'));
  assert.match(pager, /\.leaderboard-pager__btn,\s*\n\.leaderboard-pager__page\s*\{[^}]*min-height:\s*2\.75rem/);
  assert.match(pager, /\.leaderboard-pager__page\[aria-current='page'\]\s*\{[^}]*background:\s*var\(--recap-accent-soft\)/);
  assert.match(pager, /\.leaderboard-pager__page\[aria-current='page'\]\s*\{[^}]*border-color:\s*var\(--recap-accent\)/);
  assert.match(pager, /\.leaderboard-pager__btn:disabled\s*\{[^}]*opacity:/);

  const tip = recapCss.slice(recapCss.indexOf('.leaderboard-heatmap__tip {'), recapCss.indexOf('/* Store link overlays'));
  assert.match(tip, /position:\s*fixed/);
  assert.match(tip, /z-index:\s*90/);
  assert.match(tip, /\.leaderboard-heatmap__tip\[hidden\]\s*\{[^}]*display:\s*none/);
  assert.match(tip, /@media \(prefers-reduced-motion: no-preference\)/);
  assert.match(recapCss, /@media \(prefers-reduced-motion: reduce\)\s*\{[\s\S]*\.recap-page \*,\s*\n\s*\.recap-page \*::before,\s*\n\s*\.recap-page \*::after\s*\{[^}]*animation:\s*none !important;[^}]*transition:\s*none !important/);
});

function runLeaderboard(fetchImpl, { profile = false } = {}) {
  const ids = [
    'leaderboard-status', 'leaderboard-content', 'leaderboard-games', 'leaderboard-users',
    'leaderboard-games-empty', 'leaderboard-users-empty', 'leaderboard-range', 'leaderboard-foot',
    'theme-toggle', 'leaderboard-search', 'leaderboard-search-input', 'leaderboard-search-status',
    'leaderboard-search-results', 'leaderboard-profile', 'leaderboard-profile-name',
    'leaderboard-profile-body', 'leaderboard-profile-close', 'leaderboard-profile-backdrop',
    'leaderboard-games-pager', 'leaderboard-games-prev', 'leaderboard-games-next',
    'leaderboard-games-pages', 'leaderboard-games-status',
  ];
  const els = Object.fromEntries(ids.map((id) => [id, makeEl()]));
  for (const id of ids) els[id].id = id;
  els['leaderboard-search-results'].hidden = true;
  els['leaderboard-profile'].hidden = true;
  els['leaderboard-games-empty'].hidden = true;
  els['leaderboard-users-empty'].hidden = true;
  els['leaderboard-games-pager'].hidden = true;
  const group = makeEl();
  const rangeButtons = ['week', 'month', 'all'].map((value) => {
    const button = makeEl('button');
    button.dataset.range = value;
    button.setAttribute('aria-pressed', value === 'all' ? 'true' : 'false');
    button.setAttribute('tabindex', value === 'all' ? '0' : '-1');
    return button;
  });
  const document = {
    documentElement: makeEl('html'),
    activeElement: null,
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
    querySelector(selector) { return selector === '.leaderboard-ranges' ? group : null; },
    querySelectorAll(selector) {
      if (selector === '[data-range]') return rangeButtons;
      return [];
    },
  };
  const window = {
    matchMedia: () => ({ matches: false, addEventListener() {} }),
    location: { search: profile ? '?player=Parth_7' : '' },
    innerWidth: 390,
  };
  vm.runInNewContext(leaderboardJs, {
    window, document, localStorage: { getItem: () => null, setItem() {} },
    fetch: fetchImpl, AbortController, setTimeout, clearTimeout, console, Date, Map, Intl,
  }, { filename: 'leaderboard.js' });
  const settle = async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
    await new Promise((resolve) => setTimeout(resolve, 0));
  };
  return { els, group, rangeButtons, settle };
}

const board = {
  ok: true,
  range: 'all',
  rangeLabel: 'All time',
  games: Array.from({ length: 14 }, (_, i) => ({ rank: i + 1, name: `Game ${i + 1}`, seconds: (14 - i) * 600 })),
  players: [1, 2, 3].map((rank) => ({ rank, username: `Player_${rank}`, seconds: rank * 600 })),
};

test('the Top games pager shows ten real rows at a time and pages through the rest', async () => {
  const page = runLeaderboard(async () => ({ ok: true, status: 200, json: async () => board }));
  await page.settle();
  assert.equal(page.els['leaderboard-games'].children.length, 10);
  assert.equal(page.els['leaderboard-games-pager'].hidden, false);
  assert.equal(page.els['leaderboard-games-status'].textContent, '1\u201310 of 14 games');
  assert.equal(page.els['leaderboard-games-prev'].disabled, true);
  assert.equal(page.els['leaderboard-games-next'].disabled, false);
  assert.equal(page.els['leaderboard-games-pages'].children.length, 2);
  let first = page.els['leaderboard-games-pages'].children[0].children[0];
  let second = page.els['leaderboard-games-pages'].children[1].children[0];
  assert.equal(first.getAttribute('aria-current'), 'page');
  assert.equal(second.getAttribute('aria-current'), null);
  assert.equal(first.getAttribute('aria-label'), 'Top games page 1');
  assert.equal(page.els['leaderboard-users'].children.length, 3, 'three players fit one page');

  page.els['leaderboard-games-next'].click();
  assert.equal(page.els['leaderboard-games'].children.length, 4);
  assert.equal(page.els['leaderboard-games-status'].textContent, '11\u201314 of 14 games');
  assert.equal(page.els['leaderboard-games-prev'].disabled, false);
  assert.equal(page.els['leaderboard-games-next'].disabled, true);
  first = page.els['leaderboard-games-pages'].children[0].children[0];
  second = page.els['leaderboard-games-pages'].children[1].children[0];
  assert.equal(second.getAttribute('aria-current'), 'page');
  assert.equal(first.getAttribute('aria-current'), null);
  const lastRow = page.els['leaderboard-games'].children[3];
  assert.match(lastRow.getAttribute('aria-label'), /^14\. Game 14:/);
  const ranks = page.els['leaderboard-games'].children.map((row) => row.children[0].children[0].textContent);
  assert.deepEqual(ranks, ['11', '12', '13', '14']);

  first.click();
  assert.equal(page.els['leaderboard-games'].children.length, 10);
  assert.equal(page.els['leaderboard-games-status'].textContent, '1\u201310 of 14 games');
  assert.equal(page.els['leaderboard-games-pages'].children[0].children[0].getAttribute('aria-current'), 'page');

  page.els['leaderboard-games-prev'].click();
  assert.equal(page.els['leaderboard-games'].children.length, 10, 'previous on page one does nothing');
  assert.equal(page.els['leaderboard-games-status'].textContent, '1\u201310 of 14 games');
});

test('the pager hides for a short list and goes back to page one when the period changes', async () => {
  const short = runLeaderboard(async () => ({
    ok: true, status: 200,
    json: async () => ({ ok: true, rangeLabel: 'All time', games: board.games.slice(0, 4), players: board.players }),
  }));
  await short.settle();
  assert.equal(short.els['leaderboard-games'].children.length, 4);
  assert.equal(short.els['leaderboard-games-pager'].hidden, true);
  assert.equal(short.els['leaderboard-games-pages'].children.length, 0);

  const requests = [];
  const page = runLeaderboard(async (url) => {
    requests.push(String(url));
    if (String(url).includes('period=week')) {
      return { ok: true, status: 200, json: async () => ({ ok: true, range: 'week', rangeLabel: 'This week', games: board.games.slice(0, 12), players: board.players }) };
    }
    return { ok: true, status: 200, json: async () => board };
  });
  await page.settle();
  page.els['leaderboard-games-next'].click();
  assert.equal(page.els['leaderboard-games-status'].textContent, '11\u201314 of 14 games');
  page.rangeButtons[0].click();
  await page.settle();
  assert.match(requests.at(-1), /period=week$/);
  assert.equal(page.els['leaderboard-games-status'].textContent, '1\u201310 of 12 games');
  assert.equal(page.els['leaderboard-games-pages'].children[0].children[0].getAttribute('aria-current'), 'page');
});

test('the period toggle group moves with arrow, Home and End keys and keeps one tab stop', async () => {
  const requests = [];
  const page = runLeaderboard(async (url) => {
    requests.push(String(url));
    if (String(url).includes('period=week')) {
      return { ok: true, status: 200, json: async () => ({ ok: true, range: 'week', rangeLabel: 'This week', games: [], players: [] }) };
    }
    if (String(url).includes('period=month')) {
      return { ok: true, status: 200, json: async () => ({ ok: true, range: 'month', rangeLabel: 'This month', games: [], players: [] }) };
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, rangeLabel: 'All time', games: [], players: [] }) };
  });
  await page.settle();
  const [week, month, all] = page.rangeButtons;
  let prevented = false;
  all.dispatch('keydown', { key: 'ArrowRight', preventDefault() { prevented = true; } });
  await page.settle();
  assert.equal(prevented, true);
  assert.equal(week.focused, true, 'ArrowRight wraps to the first filter');
  assert.equal(week.getAttribute('aria-pressed'), 'true');
  assert.equal(week.getAttribute('tabindex'), '0');
  assert.equal(all.getAttribute('tabindex'), '-1');
  assert.equal(page.group.dataset.active, 'week');
  assert.match(requests.at(-1), /period=week$/);

  week.dispatch('keydown', { key: 'ArrowRight', preventDefault() {} });
  await page.settle();
  assert.equal(month.focused, true);
  assert.equal(month.getAttribute('aria-pressed'), 'true');
  assert.equal(page.group.dataset.active, 'month');
  assert.match(requests.at(-1), /period=month$/);

  month.dispatch('keydown', { key: 'End', preventDefault() {} });
  await page.settle();
  assert.equal(all.focused, true);
  assert.equal(all.getAttribute('aria-pressed'), 'true');
  assert.equal(page.group.dataset.active, 'all');
  assert.equal(requests.at(-1), '/api/leaderboard');

  all.dispatch('keydown', { key: 'Home', preventDefault() {} });
  await page.settle();
  assert.equal(week.focused, true);
  assert.equal(page.group.dataset.active, 'week');
  week.dispatch('keydown', { key: 'ArrowLeft', preventDefault() {} });
  await page.settle();
  assert.equal(all.focused, true, 'ArrowLeft wraps to the last filter');
  assert.equal(all.getAttribute('aria-pressed'), 'true');
  const before = requests.length;
  all.click();
  await page.settle();
  assert.equal(requests.length, before, 'the active filter does not refetch');
});

test('the heatmap tooltip opens on focus and hover, closes on Escape and blur, and arrow keys move between days', async () => {
  const today = new Date().toISOString().slice(0, 10);
  const threeAgo = new Date(Date.now() - 3 * 86400000).toISOString().slice(0, 10);
  const page = runLeaderboard(async (url) => {
    if (String(url).startsWith('/api/profile')) {
      return {
        ok: true, status: 200,
        json: async () => ({
          ok: true, public: true,
          profile: {
            displayName: 'Parth_7', totalSeconds: 9000, sessionCount: 12,
            topGames: [{ name: 'Hades II', seconds: 7200 }],
            recentActivity: [{ game: 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 600 }],
            playDays: [
              { date: today, seconds: 3600 },
              { date: threeAgo, seconds: 5880 },
              { date: '2026-01-01', seconds: 1200 },
            ],
          },
        }),
      };
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, rangeLabel: 'All time', games: [], players: board.players }) };
  }, { profile: true });
  await page.settle();
  const nodes = walk(page.els['leaderboard-profile-body']);
  const grid = nodes.find((n) => n.classList.contains('leaderboard-heatmap'));
  const tip = nodes.find((n) => n.classList.contains('leaderboard-heatmap__tip'));
  assert.ok(grid, 'heatmap grid exists');
  assert.ok(tip, 'one shared tooltip exists');
  assert.equal(grid.getAttribute('role'), 'group');
  assert.match(grid.getAttribute('aria-label'), /Use arrow keys to move between days/);
  assert.equal(tip.getAttribute('role'), 'tooltip');
  assert.equal(tip.id, 'leaderboard-heatmap-tip');
  assert.equal(tip.hidden, true);
  assert.equal(grid.children.length, 182);
  const playedToday = grid.children[181];
  const dayWords = '(Mon|Tue|Wed|Thu|Fri|Sat|Sun) \\d{1,2} (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)';
  assert.equal(playedToday.getAttribute('tabindex'), '0', 'the last played day is the single tab stop');
  assert.equal(playedToday.getAttribute('title'), null, 'no native title tooltip');
  assert.match(playedToday.getAttribute('aria-label'), new RegExp(`^${dayWords} · 1h$`));
  assert.match(grid.children[178].getAttribute('aria-label'), new RegExp(`^${dayWords} · 1h 38m$`), 'played day shows date and time');
  assert.match(grid.children[180].getAttribute('aria-label'), /^\d{1,2} (Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec) · 0m$/, 'empty day shows a plain zero line');
  assert.equal(grid.children[180].getAttribute('tabindex'), '-1');

  playedToday.dispatch('focus');
  assert.equal(tip.hidden, false);
  assert.equal(tip.textContent, playedToday.getAttribute('aria-label'));
  assert.equal(playedToday.getAttribute('aria-describedby'), 'leaderboard-heatmap-tip');

  let prevented = false;
  let stopped = false;
  playedToday.dispatch('keydown', { key: 'Escape', preventDefault() { prevented = true; }, stopPropagation() { stopped = true; } });
  assert.equal(prevented, true, 'Escape is handled by the tooltip');
  assert.equal(stopped, true, 'the open tooltip consumes Escape before the dialog');
  assert.equal(tip.hidden, true);
  assert.equal(playedToday.getAttribute('aria-describedby'), null);
  let secondPrevented = false;
  playedToday.dispatch('keydown', { key: 'Escape', preventDefault() { secondPrevented = true; } });
  assert.equal(secondPrevented, false, 'a second Escape with the tooltip closed bubbles to close the dialog');

  playedToday.dispatch('mouseenter');
  assert.equal(tip.hidden, false, 'hover opens the tooltip');
  playedToday.dispatch('mouseleave');
  assert.equal(tip.hidden, true, 'leaving closes the tooltip');

  playedToday.dispatch('click');
  assert.equal(tip.hidden, false, 'a tap opens the same tooltip');
  playedToday.dispatch('mouseleave');
  assert.equal(tip.hidden, false, 'a pinned tap tooltip stays open until a second tap');
  playedToday.dispatch('click');
  assert.equal(tip.hidden, true, 'a second tap closes the tooltip');
  assert.equal(playedToday.getAttribute('aria-describedby'), null);

  playedToday.dispatch('focus');
  playedToday.dispatch('blur');
  assert.equal(tip.hidden, true, 'blur closes the tooltip');

  playedToday.dispatch('keydown', { key: 'ArrowLeft', preventDefault() {} });
  const earlier = grid.children[174];
  assert.equal(earlier.focused, true, 'ArrowLeft moves a week back and focuses that day');
  assert.equal(earlier.getAttribute('tabindex'), '0');
  assert.equal(playedToday.getAttribute('tabindex'), '-1');
  earlier.dispatch('focus');
  assert.equal(tip.hidden, false);
  assert.match(tip.textContent, /· 0m$|· 1h$/);

  earlier.dispatch('keydown', { key: 'Home', preventDefault() {} });
  assert.equal(grid.children[0].focused, true);
  assert.equal(grid.children[0].getAttribute('tabindex'), '0');
  grid.children[0].dispatch('keydown', { key: 'End', preventDefault() {} });
  assert.equal(grid.children[181].focused, true);
  grid.children[0].dispatch('keydown', { key: 'ArrowUp', preventDefault() {} });
  assert.equal(grid.children[0].focused, true, 'ArrowUp on the first day stays in the grid');
});

test('the heatmap markup and script never inject names or dates as HTML', () => {
  assert.doesNotMatch(leaderboardJs, /innerHTML/);
  assert.match(leaderboardJs, /node\.setAttribute\('aria-label', text\)/);
  assert.match(leaderboardJs, /tip\.textContent = text/);
  assert.match(leaderboardJs, /role', 'tooltip'/);
  assert.match(leaderboardJs, /aria-describedby/);
});

test('the tooltip is not trapped off screen and clamps to the viewport on real layout', () => {
  assert.match(leaderboardJs, /Math\.max\(8, Math\.min\(left, viewport - width - 8\)\)/);
  assert.match(leaderboardJs, /rect\.top - height - 8/);
  assert.match(leaderboardJs, /rect\.bottom \+ 8/);
});
