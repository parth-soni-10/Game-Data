// Tests for the free Steam backlog calculator API, parsers and page logic.
// Run with: node --test tests/steam-backlog.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import {
  buildBacklog,
  normalizeProfileInput,
  onRequest,
  parseHltbSearch,
  parseOwnedGames,
  parsePlayerSummary,
  parseResolveVanityResponse,
  resetSteamBacklogLimits,
  steamOwnedGamesUrl,
  steamPlayerSummaryUrl,
  steamResolveVanityUrl,
} from '../web/functions/api/steam-backlog.js';

const html = readFileSync(new URL('../web/steam-backlog-calculator.html', import.meta.url), 'utf8');
const js = readFileSync(new URL('../web/js/steam-backlog-calculator.js', import.meta.url), 'utf8');
const realFetch = globalThis.fetch;
const STEAM_ID = '76561197960287930';
const ENV = { STEAM_API_KEY: 'test-key' };

function makeEl(tag = 'div') {
  let text = '';
  const listeners = new Map();
  const classes = new Set();
  const attrs = new Map();
  const el = {
    tagName: tag.toUpperCase(),
    id: '',
    value: '',
    disabled: false,
    children: [],
    dataset: {},
    classList: {
      add(...names) { for (const name of names) classes.add(name); },
      remove(...names) { for (const name of names) classes.delete(name); },
      contains(name) { return classes.has(name); },
    },
    addEventListener(type, fn) {
      if (!listeners.has(type)) listeners.set(type, []);
      listeners.get(type).push(fn);
    },
    dispatch(type, event = {}) { for (const fn of listeners.get(type) || []) fn(event); },
    setAttribute(name, value) { attrs.set(name, String(value)); },
    getAttribute(name) { return attrs.has(name) ? attrs.get(name) : null; },
    appendChild(child) { this.children.push(child); return child; },
    append(...items) { this.children.push(...items); },
  };
  Object.defineProperty(el, 'className', {
    get() { return [...classes].join(' '); },
    set(value) {
      classes.clear();
      for (const name of String(value).split(/\s+/).filter(Boolean)) classes.add(name);
    },
  });
  Object.defineProperty(el, 'textContent', {
    get() { return text; },
    set(value) {
      text = String(value);
      if (text === '') this.children = [];
    },
  });
  return el;
}

function flatten(node, out = []) {
  if (!node) return out;
  if (node.textContent) out.push(node.textContent);
  for (const child of node.children || []) flatten(child, out);
  return out;
}

function runPage(fetchImpl) {
  const els = {
    'backlog-form': makeEl('form'),
    'backlog-profile': makeEl('input'),
    'backlog-submit': makeEl('button'),
    'backlog-status': makeEl('p'),
    'backlog-result': makeEl('section'),
  };
  for (const [id, el] of Object.entries(els)) el.id = id;
  els['backlog-result'].hidden = true;
  const document = {
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
    createTextNode(text) { return { nodeType: 3, textContent: String(text) }; },
  };
  const window = {};
  vm.runInNewContext(
    js,
    { window, document, fetch: fetchImpl, AbortController, setTimeout, clearTimeout, console },
    { filename: 'steam-backlog-calculator.js' },
  );
  const settle = async () => {
    for (let i = 0; i < 8; i += 1) await new Promise((resolve) => setTimeout(resolve, 0));
  };
  return { els, window, settle };
}

function steamJson(payload) {
  return new Response(JSON.stringify(payload), {
    status: 200,
    headers: { 'content-type': 'application/json' },
  });
}

function mockSteamAndHltb(calls, { visibility = 3, games = defaultGames(), hltbWorks = true } = {}) {
  return async (url, init = {}) => {
    const target = String(url);
    calls.push({ url: target, method: init.method || 'GET', body: init.body || null });
    if (target.startsWith('https://api.steampowered.com/ISteamUser/ResolveVanityURL/')) {
      return steamJson({ response: { success: 1, steamid: STEAM_ID } });
    }
    if (target.startsWith('https://api.steampowered.com/ISteamUser/GetPlayerSummaries/')) {
      return steamJson({ response: { players: [{ personaname: 'Parth_7', communityvisibilitystate: visibility }] } });
    }
    if (target.startsWith('https://api.steampowered.com/IPlayerService/GetOwnedGames/')) {
      return steamJson({ response: { game_count: games.length, games } });
    }
    if (target.startsWith('https://howlongtobeat.com/api/search/site/init')) {
      if (!hltbWorks) return new Response('<html>challenge</html>', { status: 200, headers: { 'content-type': 'text/html' } });
      return steamJson({ token: 'abc' });
    }
    if (target === 'https://howlongtobeat.com/api/search/site') {
      const body = JSON.parse(init.body);
      const title = body.searchTerms.join(' ');
      const times = {
        'Team Fortress 2': 3600,
        'Hades II & More': 7200,
        'Hollow Knight': 90000,
      };
      const main = times[title] || 0;
      return steamJson({ data: main ? [{ game_name: title, comp_main: main }] : [] });
    }
    return new Response('unexpected', { status: 404 });
  };
}

function defaultGames() {
  return [
    { appid: 620, name: 'Portal 2', playtime_forever: 750 },
    { appid: 440, name: 'Team Fortress 2', playtime_forever: 0 },
    { appid: 1145360, name: 'Hades II & More', playtime_forever: 0 },
    { appid: 367520, name: 'Hollow Knight', playtime_forever: 0 },
  ];
}

beforeEach(() => resetSteamBacklogLimits());
afterEach(() => { globalThis.fetch = realFetch; });

test('the calculator page has the form, live status, privacy note and real source explanation', () => {
  assert.match(html, /<title>Steam backlog calculator: real hours left and shortest wins<\/title>/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours\.pages\.dev\/steam-backlog-calculator">/);
  assert.match(html, /<h1>Steam backlog calculator<\/h1>/);
  assert.match(html, /<form class="backlog__form" id="backlog-form" novalidate>/);
  assert.match(html, /<label for="backlog-profile">Public Steam profile link, name or SteamID64<\/label>/);
  assert.match(html, /id="backlog-status" role="status" aria-live="polite"/);
  assert.match(html, /id="backlog-result" aria-live="polite" hidden/);
  assert.match(html, /up to 12 unplayed games/);
  assert.match(html, /Private profiles, hidden game details and sign-in pages show no stats\./);
  assert.match(html, /No Game Hours account is needed/);
  assert.match(html, /nothing is stored/);
  assert.match(html, /Steam's official Web API/);
  assert.match(html, /<script src="\/js\/hashed\/steam-backlog-calculator\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.match(html, /Made by Parth and Aaradhya/);
  assert.doesNotMatch(html, /style="/);
});

test('profile inputs accept links, vanity names and SteamID64 and reject other hosts', () => {
  assert.deepEqual(normalizeProfileInput('https://steamcommunity.com/id/Parth_7/'), { kind: 'vanity', value: 'Parth_7' });
  assert.deepEqual(normalizeProfileInput('https://www.steamcommunity.com/profiles/76561197960287930'), { kind: 'id', value: '76561197960287930' });
  assert.deepEqual(normalizeProfileInput('Parth_7'), { kind: 'vanity', value: 'Parth_7' });
  assert.deepEqual(normalizeProfileInput('76561197960287930'), { kind: 'id', value: '76561197960287930' });
  assert.equal(normalizeProfileInput('https://example.com/id/Parth_7'), null);
  assert.equal(normalizeProfileInput('https://steamcommunity.com/groups/test'), null);
  assert.equal(normalizeProfileInput('https://steamcommunity.com/profiles/notanid'), null);
  assert.equal(normalizeProfileInput(''), null);
  assert.equal(steamResolveVanityUrl('key', 'Parth_7').includes('/ISteamUser/ResolveVanityURL/v1/?'), true);
  assert.equal(steamPlayerSummaryUrl('key', STEAM_ID).includes('/ISteamUser/GetPlayerSummaries/v2/?'), true);
  assert.equal(steamOwnedGamesUrl('key', STEAM_ID).includes('/IPlayerService/GetOwnedGames/v1/?'), true);
});

test('Steam Web API parsers read real owned games, visibility and hidden details honestly', () => {
  assert.deepEqual(parseResolveVanityResponse({ response: { success: 1, steamid: STEAM_ID } }), {
    ok: true,
    notFound: false,
    steamId: STEAM_ID,
  });
  assert.deepEqual(parseResolveVanityResponse({ response: { success: 42, message: 'No match' } }), {
    ok: false,
    notFound: true,
  });
  assert.deepEqual(parseResolveVanityResponse('not json'), { ok: false, notFound: false });
  assert.deepEqual(parsePlayerSummary({ response: { players: [{ personaname: ' Parth_7 ', communityvisibilitystate: 3 }] } }), {
    name: 'Parth_7',
    visibility: 3,
  });
  assert.equal(parsePlayerSummary({ response: { players: [] } }), null);
  const owned = parseOwnedGames({ response: { game_count: 2, games: [{ appid: 620, name: ' Portal 2 ', playtime_forever: 750 }, { appid: 440, name: 'TF2', playtime_forever: 0 }] } });
  assert.deepEqual(owned, {
    ok: true,
    games: [
      { appid: '620', name: 'Portal 2', hours: 12.5 },
      { appid: '440', name: 'TF2', hours: 0 },
    ],
  });
  assert.deepEqual(parseOwnedGames({ response: {} }), { ok: false, hidden: true });
  assert.deepEqual(parseOwnedGames({ response: { game_count: 0 } }), { ok: true, games: [] });
  assert.equal(parseOwnedGames('not json'), null);
  assert.equal(parseOwnedGames({ response: { games: 'bad' } }), null);
});

test('the backlog builder counts real unplayed games, known hours and shortest wins', () => {
  const games = parseOwnedGames({ response: { games: defaultGames() } }).games;
  const lengths = new Map([
    ['440', { name: 'Team Fortress 2', mainSeconds: 3600 }],
    ['367520', { name: 'Hollow Knight', mainSeconds: 90000 }],
    ['1145360', { name: 'Hades II', mainSeconds: 7200 }],
  ]);
  const result = buildBacklog(games, lengths);
  assert.equal(result.totalGames, 4);
  assert.equal(result.playedGames, 1);
  assert.equal(result.unplayedGames, 3);
  assert.equal(result.checkedGames, 3);
  assert.equal(result.knownLengthGames, 3);
  assert.equal(result.unknownLengthGames, 0);
  assert.equal(result.hoursLeft, 28);
  assert.deepEqual(result.shortest.map((game) => game.name), ['Team Fortress 2', 'Hades II & More', 'Hollow Knight']);
  assert.equal(result.shortest[0].mainHours, 1);
  const noLengths = buildBacklog(games, new Map());
  assert.equal(noLengths.knownLengthGames, 0);
  assert.equal(noLengths.unknownLengthGames, 3);
  assert.equal(noLengths.hoursLeft, 0);
  assert.equal(noLengths.shortest.length, 0);

  const many = Array.from({ length: 15 }, (_, index) => ({ appid: String(index + 1), name: 'Game ' + String(index + 1).padStart(2, '0'), hours: 0 }));
  const limited = buildBacklog(many, new Map());
  assert.equal(limited.checkedGames, 12);
  assert.equal(limited.unplayedGames, 15);
  assert.equal(limited.unknownLengthGames, 12);
  assert.equal(limited.lengthLookupLimited, true);
});

test('HowLongToBeat parsing picks real main-story seconds and rejects missing matches or times', () => {
  const body = JSON.stringify({
    data: [
      { game_name: 'Hades II', comp_main: 85054, comp_plus: 175351, comp_100: 342921 },
      { game_name: 'Other', comp_main: 3600 },
    ],
  });
  assert.deepEqual(parseHltbSearch(body, 'Hades II'), {
    name: 'Hades II',
    mainSeconds: 85054,
    extraSeconds: 175351,
    completionistSeconds: 342921,
  });
  assert.equal(parseHltbSearch(JSON.stringify({ data: [] }), 'Hades II'), null);
  assert.equal(parseHltbSearch(JSON.stringify({ data: [{ game_name: 'Upcoming', comp_main: 0 }] }), 'Upcoming'), null);
  assert.equal(parseHltbSearch('not json', 'Hades II'), null);
});

test('the API combines the public Steam Web API with real HowLongToBeat lengths and never leaks the key', async () => {
  const calls = [];
  globalThis.fetch = mockSteamAndHltb(calls);
  const res = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=Parth_7'),
    env: ENV,
  });
  assert.equal(res.status, 200);
  const text = await res.text();
  assert.doesNotMatch(text, /test-key/);
  const data = JSON.parse(text);
  assert.equal(data.ok, true);
  assert.equal(data.available, true);
  assert.equal(data.profile.name, 'Parth_7');
  assert.equal(data.profile.steamId, STEAM_ID);
  assert.equal(data.librarySource, 'Steam Web API');
  assert.equal(data.totalGames, 4);
  assert.equal(data.playedGames, 1);
  assert.equal(data.unplayedGames, 3);
  assert.equal(data.lengthsAvailable, true);
  assert.equal(data.knownLengthGames, 3);
  assert.equal(data.hoursLeft, 28);
  assert.deepEqual(data.shortest.map((game) => game.name), ['Team Fortress 2', 'Hades II & More', 'Hollow Knight']);
  assert.ok(calls[0].url.startsWith('https://api.steampowered.com/ISteamUser/ResolveVanityURL/v1/?'));
  assert.ok(calls.some((call) => call.url.includes('/IPlayerService/GetOwnedGames/v1/?') && call.url.includes('include_appinfo=1')));
  assert.ok(calls.some((call) => call.url.includes('/ISteamUser/GetPlayerSummaries/v2/?')));
  assert.ok(calls.some((call) => call.url === 'https://howlongtobeat.com/api/search/site' && call.method === 'POST'));

  const head = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=' + STEAM_ID, { method: 'HEAD' }),
    env: ENV,
  });
  assert.equal(head.status, 200);
  assert.equal(await head.text(), '');
});

test('the API handles private profiles, hidden game details, unknown profiles and missing configuration clearly', async () => {
  const calls = [];
  globalThis.fetch = mockSteamAndHltb(calls, { visibility: 1 });
  const priv = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=Parth_7'),
    env: ENV,
  });
  assert.equal(priv.status, 200);
  assert.deepEqual(await priv.json(), { ok: true, available: false, reason: 'private_profile' });

  globalThis.fetch = async (url, init = {}) => {
    calls.push({ url: String(url), method: init.method || 'GET' });
    if (String(url).includes('ResolveVanityURL')) return steamJson({ response: { success: 42 } });
    return new Response('{}', { status: 404 });
  };
  const missing = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=NoSuchPlayer'),
    env: ENV,
  });
  assert.deepEqual(await missing.json(), { ok: true, available: false, reason: 'not_found' });

  globalThis.fetch = async (url) => {
    if (String(url).includes('GetPlayerSummaries')) return steamJson({ response: { players: [{ personaname: 'Hidden', communityvisibilitystate: 3 }] } });
    if (String(url).includes('GetOwnedGames')) return steamJson({ response: {} });
    return new Response('unexpected', { status: 404 });
  };
  const hidden = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=' + STEAM_ID),
    env: ENV,
  });
  assert.deepEqual(await hidden.json(), { ok: true, available: false, reason: 'game_details_private' });

  let fetched = false;
  globalThis.fetch = async () => { fetched = true; return new Response('{}', { status: 500 }); };
  const noKey = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=' + STEAM_ID),
    env: {},
  });
  assert.equal(noKey.status, 200);
  assert.deepEqual(await noKey.json(), { ok: true, available: false, reason: 'steam_api_key_missing' });
  assert.equal(fetched, false, 'missing key returns a clear configuration notice without calling Steam');

  globalThis.fetch = mockSteamAndHltb(calls, { hltbWorks: false });
  const noHltb = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=Parth_7'),
    env: ENV,
  });
  const noHltbData = await noHltb.json();
  assert.equal(noHltbData.available, true);
  assert.equal(noHltbData.lengthsAvailable, false);
  assert.equal(noHltbData.totalGames, 4);
  assert.equal(noHltbData.hoursLeft, 0);
  assert.deepEqual(noHltbData.shortest, []);
});

test('the API refuses bad inputs, writes, upstream failures and rate-limited clients', async () => {
  const bad = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=https://example.com/id/x'),
    env: ENV,
  });
  assert.equal(bad.status, 400);
  const empty = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile='),
    env: ENV,
  });
  assert.equal(empty.status, 400);
  const wrongMethod = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=Parth_7', { method: 'POST' }),
    env: ENV,
  });
  assert.equal(wrongMethod.status, 405);
  assert.equal(wrongMethod.headers.get('allow'), 'GET, HEAD');

  globalThis.fetch = async () => { throw new Error('offline'); };
  const offline = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=Parth_7'),
    env: ENV,
  });
  assert.equal(offline.status, 502);
  assert.deepEqual(await offline.json(), { error: 'steam_unavailable' });

  resetSteamBacklogLimits();
  for (let i = 0; i < 20; i += 1) {
    const ok = await onRequest({
      request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=' + STEAM_ID),
      env: {},
    });
    assert.equal(ok.status, 200, 'request ' + (i + 1));
  }
  const blocked = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=' + STEAM_ID),
    env: {},
  });
  assert.equal(blocked.status, 429);
  assert.ok(Number(blocked.headers.get('retry-after')) >= 1);
});

test('the page renders real counts and shortest wins, and shows honest notices for every unavailable case', async () => {
  const page = runPage(async () => ({
    ok: true,
    status: 200,
    json: async () => ({
      ok: true,
      available: true,
      profile: { name: 'Parth_7' },
      totalGames: 100,
      playedGames: 40,
      unplayedGames: 60,
      checkedGames: 12,
      knownLengthGames: 10,
      unknownLengthGames: 2,
      hoursLeft: 123.5,
      lengthLookupLimited: true,
      maxLengthLookups: 12,
      lengthsAvailable: true,
      lengthSource: 'HowLongToBeat',
      shortest: [{ name: 'Short Game', mainHours: 1.5 }, { name: 'Hades II', mainHours: 23.6 }],
    }),
  }));
  page.els['backlog-profile'].value = 'Parth_7';
  page.els['backlog-form'].dispatch('submit', { preventDefault() {} });
  await page.settle();
  assert.equal(page.els['backlog-result'].hidden, false);
  const text = flatten(page.els['backlog-result']).join(' ');
  assert.match(text, /Backlog for Parth_7/);
  assert.match(text, /Owned games 100/);
  assert.match(text, /Unplayed games 60/);
  assert.match(text, /Known main-story hours left 123h 30m/);
  assert.match(text, /Short Game 1h 30m main story/);
  assert.match(text, /Lengths were looked up for 12 of 60 unplayed games/);
  assert.match(page.els['backlog-status'].textContent, /Found 60 unplayed games; 10 have real HowLongToBeat/);

  const reasons = [
    ['private_profile', /private\. Only a public profile can be checked/],
    ['game_details_private', /does not show its game details publicly/],
    ['steam_api_key_missing', /not configured with a free Steam Web API key/],
    ['not_found', /was not found/],
    ['steam_unavailable', /could not be reached/],
  ];
  for (const [reason, pattern] of reasons) {
    const unavailable = runPage(async () => ({ ok: true, status: 200, json: async () => ({ ok: true, available: false, reason }) }));
    unavailable.els['backlog-profile'].value = 'Tester';
    unavailable.els['backlog-form'].dispatch('submit', { preventDefault() {} });
    await unavailable.settle();
    assert.equal(unavailable.els['backlog-result'].hidden, true, reason);
    assert.match(unavailable.els['backlog-status'].textContent, pattern, reason);
  }

  const missing = runPage(async () => ({
    ok: true,
    status: 200,
    json: async () => ({
      ok: true,
      available: true,
      profile: { name: 'NoLengths' },
      totalGames: 2,
      playedGames: 1,
      unplayedGames: 1,
      checkedGames: 1,
      knownLengthGames: 0,
      unknownLengthGames: 1,
      hoursLeft: 0,
      shortest: [],
      lengthsAvailable: false,
    }),
  }));
  missing.els['backlog-profile'].value = 'NoLengths';
  missing.els['backlog-form'].dispatch('submit', { preventDefault() {} });
  await missing.settle();
  const missingText = flatten(missing.els['backlog-result']).join(' ');
  assert.match(missingText, /Known main-story hours left Not available/);
  assert.match(missingText, /HowLongToBeat could not be reached/);
  assert.equal(missing.window.GHSteamBacklog.formatHours(0), '0h');
  assert.equal(missing.window.GHSteamBacklog.formatHours(1.5), '1h 30m');

  const error = runPage(async () => ({ ok: false, status: 502, json: async () => ({ error: 'steam_unavailable' }) }));
  error.els['backlog-profile'].value = 'Tester';
  error.els['backlog-form'].dispatch('submit', { preventDefault() {} });
  await error.settle();
  assert.match(error.els['backlog-status'].textContent, /not available right now\. No numbers are shown/);

  const empty = runPage(async () => ({ ok: true, status: 200, json: async () => ({}) }));
  empty.els['backlog-profile'].value = '';
  empty.els['backlog-form'].dispatch('submit', { preventDefault() {} });
  assert.match(empty.els['backlog-status'].textContent, /Type a public Steam profile link/);
});
