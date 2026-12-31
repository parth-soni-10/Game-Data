// Tests for the public per-game leaderboard API and its dialog on /leaderboard.
// Run with: node --test tests/game-leaderboard.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import { onRequest } from '../web/functions/api/game.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;

let calls;
let tables;
let failAt;

function reset() {
  calls = [];
  failAt = '';
  tables = {
    profiles: [
      { id: 'p1', username: 'Parth_7', leaderboard_opt_in: true, key_hash: 'leak-profile' },
      { id: 'p2', username: null, leaderboard_opt_in: true },
      { id: 'p3', username: 'Other_Player', leaderboard_opt_in: true },
    ],
    games: [
      { id: 'g1', profile_id: 'p1', name: 'Hades II', owner_key: 'leak-game' },
      { id: 'g2', profile_id: 'p2', name: 'hades ii ', owner_key: 'leak-game' },
      { id: 'g3', profile_id: 'p2', name: 'Celeste' },
      { id: 'g4', profile_id: 'p_private', name: 'Hades II' },
      { id: 'g5', profile_id: 'p3', name: 'Hades II' },
    ],
    sessions: [
      { id: 's1', profile_id: 'p1', game_id: 'g1', seconds: 3600, key_hash: 'leak-session' },
      { id: 's2', profile_id: 'p1', game_id: 'g1', seconds: 1800 },
      { id: 's3', profile_id: 'p2', game_id: 'g2', seconds: 4000 },
      { id: 's4', profile_id: 'p2', game_id: 'g3', seconds: 9999 },
      { id: 's5', profile_id: 'p1', game_id: 'g2', seconds: 500 },
      { id: 's6', profile_id: 'p_private', game_id: 'g4', seconds: 7000 },
      { id: 's7', profile_id: 'p3', game_id: 'g5', seconds: 0 },
      { id: 's8', profile_id: 'p3', game_id: 'g5', seconds: -5 },
      { id: 's9', profile_id: 'p3', game_id: 'g5', seconds: 900, deleted: true },
    ],
  };
}

function parseIn(url, key) {
  const raw = url.searchParams.get(key);
  const match = raw && /^in\.\((.*)\)$/.exec(raw);
  return match ? new Set(match[1].split(',').map((value) => value.trim()).filter(Boolean)) : null;
}

function paginate(rows, url) {
  const limit = Number(url.searchParams.get('limit') || 1000);
  const offset = Number(url.searchParams.get('offset') || 0);
  return rows.slice(offset, offset + limit);
}

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const headers = new Headers(init.headers || {});
  calls.push({
    method: (init.method || 'GET').toUpperCase(),
    path: target.pathname,
    search: target.search,
    headers,
    body: init.body ? JSON.parse(init.body) : null,
  });
  assert.equal(headers.get('apikey'), ENV.SUPABASE_SERVICE_KEY);
  assert.equal(headers.get('authorization'), `Bearer ${ENV.SUPABASE_SERVICE_KEY}`);
  assert.equal(headers.get('accept-profile'), 'gamehours');
  assert.equal(headers.get('content-profile'), 'gamehours');
  if (failAt && target.pathname.includes(failAt)) {
    return new Response(JSON.stringify({ message: 'boom' }), { status: 500 });
  }
  const restPath = target.pathname.replace(/^\/rest\/v1\//, '');
  if (restPath.startsWith('rpc/')) return new Response('{}', { status: 404 });
  if (restPath === 'profiles') {
    assert.match(target.search, /leaderboard_opt_in=eq\.true/);
    // Mirror the database filter even though the fake rows carry the flag.
    const rows = tables.profiles.filter((row) => row.leaderboard_opt_in === true);
    return new Response(JSON.stringify(paginate(rows, target)), { status: 200 });
  }
  if (restPath === 'games') {
    const ids = parseIn(target, 'profile_id');
    const rows = tables.games.filter((row) => !ids || ids.has(row.profile_id));
    return new Response(JSON.stringify(paginate(rows, target)), { status: 200 });
  }
  if (restPath === 'sessions') {
    const games = parseIn(target, 'game_id');
    const profiles = parseIn(target, 'profile_id');
    const rows = tables.sessions.filter((row) => {
      if (games && !games.has(row.game_id)) return false;
      if (profiles && !profiles.has(row.profile_id)) return false;
      if (!(Number(row.seconds) > 0)) return false;
      return row.deleted !== true;
    });
    return new Response(JSON.stringify(paginate(rows, target)), { status: 200 });
  }
  return new Response(JSON.stringify({ message: 'unexpected path' }), { status: 404 });
}

function api(query = '?name=Hades%20II', method = 'GET') {
  return onRequest({
    request: new Request(`https://gamehours.pages.dev/api/game${query}`, { method }),
    env: ENV,
  });
}

beforeEach(() => {
  reset();
  globalThis.fetch = fakeFetch;
});

afterEach(() => {
  globalThis.fetch = realFetch;
});

test('the game board sums only opted-in owners of the matching game and returns only public fields', async () => {
  const res = await api();
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'no-store');
  assert.equal(res.headers.get('x-content-type-options'), 'nosniff');
  const text = await res.text();
  assert.doesNotMatch(text, /key_hash|profile_id|owner_key|leak/i);
  const data = JSON.parse(text);
  assert.equal(data.ok, true);
  assert.equal(data.game, 'Hades II');
  assert.equal(data.limit, 50);
  // p1: 3600 + 1800; p2: 4000 (wrong-owner session and other game do not count).
  // p3 has only zero/negative rows; p_private is not opted in.
  assert.deepEqual(data.players, [
    { rank: 1, username: 'Parth_7', seconds: 5400 },
    { rank: 2, username: 'Player-p2', seconds: 4000 },
  ]);
  assert.ok(calls.some((call) => call.path === '/rest/v1/profiles'));
  assert.ok(calls.some((call) => call.path === '/rest/v1/games'));
  assert.ok(calls.some((call) => call.path === '/rest/v1/sessions'));
  assert.equal(calls.some((call) => call.path.includes('/rpc/')), false, 'no optional SQL function is required');
  for (const call of calls) {
    assert.equal(call.method, 'GET', 'the endpoint only reads tables');
    assert.match(call.headers.get('accept-profile'), /gamehours/);
  }
});

test('the game name match ignores case and outer spaces and still uses the stored name', async () => {
  const data = await (await api('?name=%20%20hAdEs%20iI%20%20')).json();
  assert.equal(data.ok, true);
  assert.equal(data.game, 'Hades II');
  assert.equal(data.players.length, 2);
  assert.equal(data.players[0].username, 'Parth_7');
  const gamesCall = calls.find((call) => call.path === '/rest/v1/games');
  assert.ok(gamesCall, 'reads games to match the name');
  assert.doesNotMatch(decodeURIComponent(gamesCall.search), /name=ilike/, 'wildcard filters are not trusted for the match');
});

test('the board is capped at 50 players and handles an empty game without extra reads', async () => {
  reset();
  tables.profiles = Array.from({ length: 70 }, (_, index) => ({
    id: `p${index + 1}`,
    username: `Player_${String(index + 1).padStart(2, '0')}`,
    leaderboard_opt_in: true,
  }));
  tables.games = tables.profiles.map((profile, index) => ({
    id: `g${index + 1}`,
    profile_id: profile.id,
    name: 'Hades II',
  }));
  tables.sessions = tables.games.map((game, index) => ({
    id: `s${index + 1}`,
    profile_id: game.profile_id,
    game_id: game.id,
    seconds: (70 - index) * 60,
  }));
  const data = await (await api()).json();
  assert.equal(data.players.length, 50);
  assert.equal(data.players[0].username, 'Player_01');
  assert.equal(data.players[0].seconds, 70 * 60);
  assert.equal(data.players.at(-1).rank, 50);

  reset();
  const empty = await (await api('?name=No%20Such%20Game')).json();
  assert.deepEqual(empty, { ok: true, game: 'No Such Game', limit: 50, players: [] });
  assert.equal(calls.some((call) => call.path === '/rest/v1/sessions'), false, 'no sessions read when the game has no public rows');
});

test('a database error, missing env, bad method and bad name are rejected safely', async () => {
  const post = await api('?name=Hades%20II', 'POST');
  assert.equal(post.status, 405);
  assert.equal(post.headers.get('allow'), 'GET');
  assert.equal(calls.length, 0);

  const noEnv = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/game?name=Hades%20II', { method: 'GET' }),
    env: {},
  });
  assert.equal(noEnv.status, 503);

  for (const query of ['', '?name=', '?name=%20%20', `?name=${encodeURIComponent('a'.repeat(201))}`]) {
    const bad = await api(query);
    assert.equal(bad.status, 400, query);
    assert.deepEqual(await bad.json(), { error: 'bad_request' });
  }
  assert.equal(calls.length, 0);

  failAt = '/rest/v1/profiles';
  const failed = await api();
  assert.equal(failed.status, 502);
  assert.deepEqual(await failed.json(), { error: 'unavailable' });
});

// ---------- page and dialog ----------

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
    removeAttribute(name) { attrs.delete(name); },
    appendChild(child) { this.children.push(child); return child; },
    append(...items) { this.children.push(...items); },
    focus() { this.focused = true; },
    contains(target) { return target === el || this.children.some((child) => child === target); },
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

function textOf(node) {
  return walk(node).map((child) => (typeof child === 'string' ? child : String(child.textContent || ''))).join(' ').trim();
}

function runBoard(fetchImpl) {
  const ids = [
    'leaderboard-status', 'leaderboard-content', 'leaderboard-games', 'leaderboard-users',
    'leaderboard-games-empty', 'leaderboard-users-empty', 'leaderboard-range', 'leaderboard-foot',
    'leaderboard-games-note', 'leaderboard-users-note', 'theme-toggle', 'leaderboard-search',
    'leaderboard-search-input', 'leaderboard-search-status', 'leaderboard-search-results',
    'leaderboard-profile', 'leaderboard-profile-name', 'leaderboard-profile-body',
    'leaderboard-profile-close', 'leaderboard-profile-backdrop',
    'leaderboard-game', 'leaderboard-game-name', 'leaderboard-game-body',
    'leaderboard-game-close', 'leaderboard-game-backdrop', 'leaderboard-game-note',
  ];
  const els = Object.fromEntries(ids.map((id) => [id, makeEl()]));
  for (const id of ids) els[id].id = id;
  els['leaderboard-search-results'].hidden = true;
  els['leaderboard-profile'].hidden = true;
  els['leaderboard-game'].hidden = true;
  els['leaderboard-games-empty'].hidden = true;
  els['leaderboard-users-empty'].hidden = true;
  const document = {
    documentElement: makeEl('html'),
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
    querySelectorAll() { return []; },
    querySelector() { return null; },
  };
  const window = { matchMedia: () => ({ matches: false, addEventListener() {} }), location: { search: '' } };
  vm.runInNewContext(source, {
    window,
    document,
    localStorage: { getItem: () => null, setItem() {} },
    fetch: fetchImpl,
    AbortController,
    setTimeout,
    clearTimeout,
    console,
    Date,
    Map,
  }, { filename: 'leaderboard.js' });
  const settle = async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
    await new Promise((resolve) => setTimeout(resolve, 0));
  };
  return { els, settle };
}

const boardPayload = {
  ok: true,
  range: 'all',
  rangeLabel: 'All time',
  games: [
    { rank: 1, name: 'Hades II', seconds: 7200 },
    { rank: 2, name: '<img src=x onerror=alert(1)>', seconds: 3600 },
  ],
  players: [{ rank: 1, username: 'Parth_7', seconds: 9000 }],
};

test('the page ships a hidden game board dialog with an accessible close and note', () => {
  assert.match(html, /<div class="recap-dialog leaderboard-game-dialog" id="leaderboard-game" hidden>/);
  assert.match(html, /role="dialog" aria-modal="true" aria-labelledby="leaderboard-game-title" aria-describedby="leaderboard-game-note"/);
  assert.match(html, /id="leaderboard-game-close" aria-label="Close game leaderboard"/);
  assert.match(html, /id="leaderboard-game-body"/);
  assert.match(html, /Top players by tracked play time on this game, all time\. Only players who turned it on appear here\./);
  assert.doesNotMatch(source, /innerHTML/);
  assert.match(source, /fetch\(`\/api\/game\?name=\$\{encodeURIComponent\(name\)\}`/);
});

test('clicking or pressing Enter on a top game opens its board and lists players by hours', async () => {
  const requests = [];
  const page = runBoard(async (url) => {
    requests.push(String(url));
    if (String(url).startsWith('/api/profile')) {
      return {
        ok: true,
        status: 200,
        json: async () => ({
          ok: true,
          public: true,
          profile: {
            displayName: 'Parth_7', totalSeconds: 5400, sessionCount: 3,
            topGames: [], recentActivity: [], playDays: [],
          },
        }),
      };
    }
    if (String(url).startsWith('/api/game')) {
      return {
        ok: true,
        status: 200,
        json: async () => ({
          ok: true,
          game: 'Hades II',
          limit: 50,
          players: [
            { rank: 1, username: 'Parth_7', seconds: 5400, profile_id: 'leak' },
            { rank: 2, username: '<img src=x onerror=alert(1)>', seconds: 3600 },
            { rank: 3, username: 'Zero', seconds: 0 },
          ],
        }),
      };
    }
    return { ok: true, status: 200, json: async () => boardPayload };
  });
  await page.settle();
  const firstRow = page.els['leaderboard-games'].children[0];
  assert.equal(firstRow.getAttribute('role'), null, 'the list item stays a plain list item');
  const firstGame = firstRow.children[0];
  assert.equal(firstGame.tagName, 'BUTTON');
  assert.equal(firstGame.getAttribute('type'), 'button');
  assert.equal(firstGame.getAttribute('aria-label'), null, 'the button uses its visible text as the accessible name');
  firstGame.dispatch('click');
  await page.settle();
  assert.ok(requests.includes('/api/game?name=Hades%20II'));
  assert.equal(page.els['leaderboard-game'].hidden, false);
  assert.equal(page.els['leaderboard-game-name'].textContent, 'Hades II');
  const body = page.els['leaderboard-game-body'];
  const list = body.children[0];
  assert.equal(list.children.length, 2, 'zero-hour rows are dropped');
  const playerLink = list.children[0].children[0];
  assert.equal(playerLink.tagName, 'A', 'game player rows are profile links');
  assert.equal(playerLink.className, 'leaderboard-player-row');
  assert.equal(playerLink.getAttribute('href'), '/leaderboard?player=Parth_7');
  const first = playerLink.children[0];
  assert.equal(first.children[0].textContent, '1');
  assert.equal(first.children[1].textContent, 'Parth_7');
  assert.equal(first.children[2].textContent, '1h 30m 00s');
  const text = textOf(body);
  assert.match(text, /<img src=x onerror=alert\(1\)>/);
  assert.equal(walk(body).some((node) => node.tagName === 'IMG'), false, 'names stay text, never HTML');
  assert.equal(page.els['leaderboard-game-close'].focused, true, 'focus moves to the close button');

  // A player name in the game board opens the same profile popup without closing the game board.
  let profilePrevented = false;
  playerLink.dispatch('click', { preventDefault() { profilePrevented = true; }, button: 0 });
  await page.settle();
  assert.equal(profilePrevented, true, 'plain click opens the popup instead of leaving the page');
  assert.equal(page.els['leaderboard-profile'].hidden, false);
  assert.equal(page.els['leaderboard-profile'].inert, false, 'the profile modal is interactive above the game board');
  assert.equal(page.els['leaderboard-profile-name'].textContent, 'Parth_7');
  assert.equal(page.els['leaderboard-game'].hidden, false, 'the game board stays open behind the profile');
  page.els['leaderboard-profile-close'].dispatch('click');
  assert.equal(page.els['leaderboard-profile'].hidden, true);
  assert.equal(playerLink.focused, true, 'focus returns to the game board player link');
  assert.equal(page.els['leaderboard-game'].hidden, false);

  // Escape closes and returns focus to the game row.
  let prevented = false;
  page.els['leaderboard-game'].dispatch('keydown', { key: 'Escape', preventDefault() { prevented = true; } });
  assert.equal(prevented, true);
  assert.equal(page.els['leaderboard-game'].hidden, true);
  assert.equal(page.els['leaderboard-game-body'].children.length, 0);
  assert.equal(firstGame.focused, true, 'focus returns to the trigger row');

  // Keyboard Enter opens the second game too.
  const secondGame = page.els['leaderboard-games'].children[1].children[0];
  let keyPrevented = false;
  secondGame.dispatch('keydown', { key: 'Enter', preventDefault() { keyPrevented = true; } });
  await page.settle();
  assert.equal(keyPrevented, true);
  assert.ok(requests.includes('/api/game?name=%3Cimg%20src%3Dx%20onerror%3Dalert(1)%3E'));
  assert.equal(page.els['leaderboard-game'].hidden, false);
  page.els['leaderboard-game-close'].dispatch('click');
  assert.equal(page.els['leaderboard-game'].hidden, true);
});

test('game buttons take their accessible name from the visible rank, name and duration', async () => {
  const page = runBoard(async () => ({ ok: true, status: 200, json: async () => boardPayload }));
  await page.settle();
  const firstRow = page.els['leaderboard-games'].children[0];
  const button = firstRow.children[0];
  assert.equal(button.tagName, 'BUTTON');
  assert.equal(button.getAttribute('aria-label'), null, 'no aria-label overrides the visible text');
  assert.equal(button.getAttribute('aria-labelledby'), null, 'no aria-labelledby replaces the visible text');
  const line = button.children[0];
  assert.deepEqual(line.children.map((child) => child.textContent), ['1', 'Hades II', '2h 00m 00s']);
  assert.equal(firstRow.getAttribute('data-tooltip'), '1. Hades II: 2h 00m 00s', 'the tooltip keeps the short label');
});

test('the game board shows loading, empty and error states and never fake rows', async () => {
  let resolveBoard;
  const pending = new Promise((resolve) => { resolveBoard = resolve; });
  const page = runBoard(async (url) => {
    if (String(url).startsWith('/api/game')) {
      return pending;
    }
    return { ok: true, status: 200, json: async () => boardPayload };
  });
  await page.settle();
  page.els['leaderboard-games'].children[0].children[0].dispatch('click');
  assert.equal(page.els['leaderboard-game'].hidden, false);
  assert.match(textOf(page.els['leaderboard-game-body']), /Loading the game leaderboard/);
  resolveBoard({ ok: true, status: 200, json: async () => ({ ok: true, game: 'Hades II', players: [] }) });
  await page.settle();
  assert.match(textOf(page.els['leaderboard-game-body']), /No opted-in players have tracked hours on this game yet/);
  page.els['leaderboard-game-close'].dispatch('click');

  const failed = runBoard(async (url) => {
    if (String(url).startsWith('/api/game')) return { ok: false, status: 502, json: async () => ({}) };
    return { ok: true, status: 200, json: async () => boardPayload };
  });
  await failed.settle();
  failed.els['leaderboard-games'].children[0].children[0].dispatch('click');
  await failed.settle();
  assert.match(textOf(failed.els['leaderboard-game-body']), /Could not load this game leaderboard right now/);
  assert.doesNotMatch(textOf(failed.els['leaderboard-game-body']), /Parth_7|1h|2h/);
  failed.els['leaderboard-game-backdrop'].dispatch('click');
  assert.equal(failed.els['leaderboard-game'].hidden, true);

  const badShape = runBoard(async (url) => {
    if (String(url).startsWith('/api/game')) {
      return { ok: true, status: 200, json: async () => ({ ok: false, players: [{ username: 'Fake', seconds: 1 }] }) };
    }
    return { ok: true, status: 200, json: async () => boardPayload };
  });
  await badShape.settle();
  badShape.els['leaderboard-games'].children[0].children[0].dispatch('click');
  await badShape.settle();
  assert.match(textOf(badShape.els['leaderboard-game-body']), /Could not load this game leaderboard right now/);
  assert.doesNotMatch(textOf(badShape.els['leaderboard-game-body']), /Fake/);
});
