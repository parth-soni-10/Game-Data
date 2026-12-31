// Tests for consistent username profile popups across the leaderboard,
// dashboard leaderboards and friends lists.
// Run with: node --test tests/username-profile-popup.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const read = (rel) => readFileSync(new URL(`../${rel}`, import.meta.url), 'utf8');
const leaderboardHtml = read('web/leaderboard.html');
const dashboardHtml = read('web/dashboard.html');
const popupSource = read('web/js/profile-popup.js');
const friendsSource = read('web/js/friends.js');
const dashboardSource = read('web/js/dashboard.js');
const leaderboardSource = read('web/js/leaderboard.js');
const recapCss = read('web/css/recap.css');
const leaderboardCss = read('web/css/leaderboard.css');

function makeEl(tag = 'div') {
  let text = '';
  const attrs = new Map();
  const classes = new Set();
  const listeners = new Map();
  const el = {
    tagName: tag.toUpperCase(),
    id: '',
    dataset: {},
    hidden: false,
    disabled: false,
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
  if (!node || typeof node === 'string') return out;
  out.push(node);
  for (const child of node.children || []) walk(child, out);
  return out;
}

function textOf(node) {
  return walk(node).map((child) => (typeof child === 'string' ? child : String(child.textContent || ''))).join(' ').trim();
}

const settle = async () => {
  await new Promise((resolve) => setTimeout(resolve, 0));
  await new Promise((resolve) => setTimeout(resolve, 0));
};

function popupBlock(html) {
  const match = html.match(/<div class="recap-dialog leaderboard-profile-dialog" id="leaderboard-profile"[\s\S]*?<div class="leaderboard-profile__body" id="leaderboard-profile-body"><\/div>\s*<\/div>\s*<\/div>/);
  return match ? match[0].replace(/\s+/g, ' ').trim() : '';
}

test('dashboard and leaderboard carry the exact same profile popup markup and the popup name is not a control', () => {
  const leaderboardPopup = popupBlock(leaderboardHtml);
  assert.ok(leaderboardPopup, 'leaderboard popup markup exists');
  assert.equal(popupBlock(dashboardHtml), leaderboardPopup, 'dashboard reuses the same popup markup');
  assert.match(leaderboardPopup, /<p class="recap-note leaderboard-profile__name" id="leaderboard-profile-name"><\/p>/);
  assert.doesNotMatch(leaderboardPopup, /<(?:a|button)[^>]*id="leaderboard-profile-name"/);
  assert.match(read('web/js/dashboard-guard.js'), /'\/js\/profile-popup\.js'/);
  for (const text of ['Player profile', 'Close player profile']) {
    assert.ok(leaderboardHtml.includes(text), `leaderboard has ${text}`);
    assert.ok(dashboardHtml.includes(text), `dashboard has ${text}`);
  }
  for (const text of ['Loading the profile…', 'This profile is private. Its stats are hidden.', 'Could not load this profile right now. Try again soon.']) {
    assert.ok(leaderboardSource.includes(text), `leaderboard popup has ${text}`);
    assert.ok(popupSource.includes(text), `shared popup has ${text}`);
  }
});

test('all username triggers use real link semantics with 44px targets and reduced-motion-safe styling', () => {
  assert.match(leaderboardSource, /const player = playerRow\(name\);\s*player\.append\(line\);/, 'game board usernames use the shared player row link');
  assert.match(popupSource, /link\.className = className \|\| 'leaderboard-player-row'/);
  assert.match(dashboardSource, /const link = window\.GHProfilePopup\.link\(name\)/);
  assert.match(dashboardSource, /if \(nameKey === 'username'\) \{\s*const link = window\.GHProfilePopup\.link\(name\);/, 'dashboard only wraps usernames, not game names');
  assert.match(friendsSource, /friends-row__main friends-row__main--link/);
  assert.match(friendsSource, /aria-label', `Open player profile for \$\{name\}`/);
  assert.match(recapCss, /\.friends-row__main--link\s*\{[^}]*min-height:\s*44px/s);
  assert.match(recapCss, /\.friends-row__main--link:hover \.friends-row__name,\s*\n\.friends-row__main--link:focus-visible \.friends-row__name\s*\{[^}]*text-decoration:\s*underline/s);
  for (const css of [recapCss, leaderboardCss]) {
    assert.match(css, /\.leaderboard-game-dialog\s*\{\s*z-index:\s*60;/, 'profile popup stays above the game board');
  }
});

test('the shared popup loads the public profile, shows the private notice and returns focus to the username', async () => {
  const ids = [
    'leaderboard-profile', 'leaderboard-profile-name', 'leaderboard-profile-body',
    'leaderboard-profile-close', 'leaderboard-profile-backdrop',
  ];
  const els = Object.fromEntries(ids.map((id) => [id, makeEl(id === 'leaderboard-profile-name' ? 'p' : 'div')]));
  for (const id of ids) els[id].id = id;
  els['leaderboard-profile'].hidden = true;
  const trigger = makeEl('a');
  const document = {
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
    querySelectorAll() { return []; },
  };
  const payloads = {
    Parth_7: {
      ok: true, public: true,
      profile: {
        displayName: 'Parth_7', totalSeconds: 9000, sessionCount: 12,
        topGames: [{ name: 'Hades II', seconds: 7200 }],
        recentActivity: [{ game: 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 600 }],
        playDays: [{ date: new Date().toISOString().slice(0, 10), seconds: 3600 }],
      },
    },
    hidden_name: { ok: true, public: false },
  };
  const calls = [];
  const fetch = async (url) => {
    calls.push(String(url));
    const name = decodeURIComponent(String(url).split('name=')[1] || '');
    return { ok: true, status: 200, json: async () => payloads[name] || payloads.hidden_name };
  };
  const window = { GHProfilePopup: null };
  vm.runInNewContext(popupSource, {
    window, document, fetch, AbortController, setTimeout, clearTimeout, console, Date, Map, Intl,
  }, { filename: 'profile-popup.js' });
  assert.equal(typeof window.GHProfilePopup.open, 'function');

  await window.GHProfilePopup.open('Parth_7', trigger);
  assert.equal(els['leaderboard-profile'].hidden, false);
  assert.equal(els['leaderboard-profile-name'].textContent, 'Parth_7');
  assert.equal(els['leaderboard-profile-name'].tagName, 'P');
  const body = textOf(els['leaderboard-profile-body']);
  assert.match(body, /Total play time/);
  assert.match(body, /2h 30m 00s/);
  assert.match(body, /Sessions/);
  assert.match(body, /Top games/);
  assert.match(body, /Hades II/);
  assert.match(body, /Recent activity/);
  assert.match(body, /Play days/);
  const heatmap = walk(els['leaderboard-profile-body']).find((node) => node.className === 'leaderboard-heatmap');
  assert.ok(heatmap, 'shared popup renders the play-day heatmap');
  assert.equal(heatmap.children.length, 182);
  assert.equal(els['leaderboard-profile-close'].focused, true, 'focus moves to the close button');

  // The name inside the open popup has no click handler that could reopen it.
  els['leaderboard-profile-name'].dispatch('click');
  await settle();
  assert.deepEqual(calls, ['/api/profile?name=Parth_7'], 'clicking the popup name does not fetch or reopen');

  let prevented = false;
  els['leaderboard-profile'].dispatch('keydown', { key: 'Escape', preventDefault() { prevented = true; } });
  assert.equal(prevented, true);
  assert.equal(els['leaderboard-profile'].hidden, true);
  assert.equal(trigger.focused, true, 'focus returns to the username that opened the popup');

  await window.GHProfilePopup.open('hidden_name', trigger);
  assert.equal(textOf(els['leaderboard-profile-body']), 'This profile is private. Its stats are hidden.');
  assert.equal(els['leaderboard-profile-close'].focused, true);

  // The shared link factory builds the same real link and opens the same popup.
  const link = window.GHProfilePopup.link('Parth_7', 'friends-row__main friends-row__main--link', 'Open player profile for Parth_7');
  assert.equal(link.tagName, 'A');
  assert.equal(link.className, 'friends-row__main friends-row__main--link');
  assert.equal(link.getAttribute('href'), '/leaderboard?player=Parth_7');
  assert.equal(link.getAttribute('aria-label'), 'Open player profile for Parth_7');
  let linkPrevented = false;
  link.dispatch('click', { preventDefault() { linkPrevented = true; }, button: 0 });
  await settle();
  assert.equal(linkPrevented, true);
  assert.equal(els['leaderboard-profile'].hidden, false);
  assert.equal(els['leaderboard-profile-name'].textContent, 'Parth_7');
});

test('friends rows open the shared profile popup from friends, requests and online lists', async () => {
  const ids = [
    'friends', 'friends-private', 'friends-grid', 'friends-add-form', 'friends-username',
    'friends-add', 'friends-note', 'friends-you', 'friends-live', 'friends-live-empty',
    'friends-requests-empty', 'friends-incoming', 'friends-outgoing', 'friends-list',
    'friends-list-empty', 'friends-requests-empty', 'friends-status',
  ];
  const els = Object.fromEntries(ids.map((id) => [id, makeEl()]));
  for (const id of ids) els[id].id = id;
  const document = {
    hidden: false,
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
    createTextNode(text) { return String(text); },
    addEventListener() {},
  };
  const opened = [];
  const window = {
    GHProfilePopup: { open(name, trigger) { opened.push({ name, trigger }); } },
    localStorage: { getItem: () => 'test-key' },
    addEventListener() {},
    setInterval: () => 1,
    clearInterval() {},
    setTimeout,
    clearTimeout,
  };
  const fetch = async (url) => {
    if (String(url) === '/api/friends') {
      return {
        status: 200,
        ok: true,
        json: async () => ({
          ok: true,
          account: { public: true, username: 'Parth_7', displayName: 'Parth_7' },
          friends: [{ id: 'f1', displayName: 'sLAyer', online: true, game: 'Hades II' }],
          incoming: [{ id: 'f2', displayName: 'adeveloper79' }],
          outgoing: [{ id: 'f3', displayName: 'Sparta' }],
          you: { online: false },
        }),
      };
    }
    return { status: 200, ok: true, json: async () => ({ ok: true }) };
  };
  vm.runInNewContext(friendsSource, {
    window, document, fetch, localStorage: window.localStorage, location: { replace() {} },
    AbortController, setTimeout, clearTimeout, console, Date, Map,
  }, { filename: 'friends.js' });
  window.GHFriends.show();
  await settle();
  for (const [listId, name] of [['friends-list', 'sLAyer'], ['friends-incoming', 'adeveloper79'], ['friends-outgoing', 'Sparta']]) {
    const row = els[listId].children[0];
    const link = row.children[0];
    assert.equal(link.tagName, 'A', `${listId} username is a link`);
    assert.equal(link.className, 'friends-row__main friends-row__main--link');
    assert.equal(link.getAttribute('href'), `/leaderboard?player=${name}`);
    assert.equal(link.getAttribute('aria-label'), `Open player profile for ${name}`);
    let prevented = false;
    link.dispatch('click', { preventDefault() { prevented = true; }, button: 0 });
    assert.equal(prevented, true);
    const last = opened.at(-1);
    assert.equal(last.name, name);
    assert.equal(last.trigger, link);
  }
  // The visible name inside a friend row is text, not a second clickable control.
  const link = els['friends-list'].children[0].children[0];
  const nameSpan = walk(link).find((node) => node.className === 'friends-row__name');
  assert.equal(nameSpan.tagName, 'SPAN');
});
