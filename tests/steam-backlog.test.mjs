// Tests for the free Steam backlog calculator API, parser and page logic.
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
  parseSteamGamesXml,
  resetSteamBacklogLimits,
  steamGamesUrl,
} from '../web/functions/api/steam-backlog.js';

const html = readFileSync(new URL('../web/steam-backlog-calculator.html', import.meta.url), 'utf8');
const js = readFileSync(new URL('../web/js/steam-backlog-calculator.js', import.meta.url), 'utf8');
const realFetch = globalThis.fetch;

const XML = `<?xml version="1.0" encoding="UTF-8"?>
<gamesList>
  <steamID64>76561197960287930</steamID64>
  <steamID><![CDATA[Tester]]></steamID>
  <games>
    <game><appID>620</appID><name><![CDATA[Portal 2]]></name><hoursOnRecord>12.5</hoursOnRecord></game>
    <game><appID>440</appID><name><![CDATA[Team Fortress 2]]></name><hoursOnRecord>0</hoursOnRecord></game>
    <game><appID>1145360</appID><name><![CDATA[Hades II &amp; More]]></name><hoursOnRecord>0</hoursOnRecord></game>
    <game><appID>367520</appID><name><![CDATA[Hollow Knight]]></name><hoursOnRecord>0</hoursOnRecord></game>
  </games>
</gamesList>`;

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
    addEventListener(type, fn) { if (!listeners.has(type)) listeners.set(type, []); listeners.get(type).push(fn); },
    dispatch(type, event = {}) { for (const fn of listeners.get(type) || []) fn(event); },
    setAttribute(name, value) { attrs.set(name, String(value)); },
    getAttribute(name) { return attrs.has(name) ? attrs.get(name) : null; },
    appendChild(child) { this.children.push(child); return child; },
    append(...items) { this.children.push(...items); },
  };
  Object.defineProperty(el, 'className', { get() { return [...classes].join(' '); }, set(value) { classes.clear(); for (const name of String(value).split(/\s+/).filter(Boolean)) classes.add(name); } });
  Object.defineProperty(el, 'textContent', { get() { return text; }, set(value) { text = String(value); if (text === '') this.children = []; } });
  return el;
}
function flatten(node, out = []) {
  if (!node) return out;
  if (node.textContent) out.push(node.textContent);
  for (const child of node.children || []) flatten(child, out);
  return out;
}
function runPage(fetchImpl) {
  const els = { 'backlog-form': makeEl('form'), 'backlog-profile': makeEl('input'), 'backlog-submit': makeEl('button'), 'backlog-status': makeEl('p'), 'backlog-result': makeEl('section') };
  for (const [id, el] of Object.entries(els)) el.id = id;
  els['backlog-result'].hidden = true;
  const document = {
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
    createTextNode(text) { return { nodeType: 3, textContent: String(text) }; },
  };
  const window = {};
  vm.runInNewContext(js, { window, document, fetch: fetchImpl, AbortController, setTimeout, clearTimeout, console }, { filename: 'steam-backlog-calculator.js' });
  const settle = async () => { for (let i = 0; i < 8; i += 1) await new Promise((resolve) => setTimeout(resolve, 0)); };
  return { els, window, settle };
}

beforeEach(() => resetSteamBacklogLimits());
afterEach(() => { globalThis.fetch = realFetch; });

test('the calculator page has the form, live status, privacy note and real source explanation', () => {
  assert.match(html, /<title>Steam backlog calculator: real hours left and shortest wins<\/title>/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours.pages.dev\/steam-backlog-calculator">/);
  assert.match(html, /<h1>Steam backlog calculator<\/h1>/);
  assert.match(html, /<form class="backlog__form" id="backlog-form" novalidate>/);
  assert.match(html, /<label for="backlog-profile">Public Steam profile link, name or SteamID64<\/label>/);
  assert.match(html, /id="backlog-status" role="status" aria-live="polite"/);
  assert.match(html, /id="backlog-result" aria-live="polite" hidden/);
  assert.match(html, /first 12 unplayed games/);
  assert.match(html, /Private profiles, private game details and sign-in pages show no stats\./);
  assert.match(html, /no Game Hours account is needed|No Game Hours account is needed/);
  assert.match(html, /nothing is stored/);
  assert.match(html, /<script src="\/js\/hashed\/steam-backlog-calculator\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.match(html, /Made by Parth and Aaradhya/);
});

test('profile inputs accept links, vanity names and SteamID64 and reject other hosts', () => {
  assert.deepEqual(normalizeProfileInput('https://steamcommunity.com/id/Parth_7/'), { kind: 'vanity', value: 'Parth_7' });
  assert.deepEqual(normalizeProfileInput('https://www.steamcommunity.com/profiles/76561197960287930'), { kind: 'id', value: '76561197960287930' });
  assert.deepEqual(normalizeProfileInput('Parth_7'), { kind: 'vanity', value: 'Parth_7' });
  assert.deepEqual(normalizeProfileInput('76561197960287930'), { kind: 'id', value: '76561197960287930' });
  assert.equal(normalizeProfileInput('https://example.com/id/Parth_7'), null);
  assert.equal(normalizeProfileInput('https://steamcommunity.com/groups/test'), null);
  assert.equal(normalizeProfileInput(''), null);
  assert.equal(steamGamesUrl({ kind: 'vanity', value: 'Parth_7' }), 'https://steamcommunity.com/id/Parth_7/games?tab=all&xml=1');
  assert.equal(steamGamesUrl({ kind: 'id', value: '76561197960287930' }), 'https://steamcommunity.com/profiles/76561197960287930/games?tab=all&xml=1');
});

test('the Steam XML parser reads real names, entities, CDATA and hours and rejects private pages', () => {
  const parsed = parseSteamGamesXml(XML);
  assert.equal(parsed.ok, true);
  assert.equal(parsed.games.length, 4);
  assert.deepEqual(parsed.games[0], { appid: '620', name: 'Portal 2', hours: 12.5 });
  assert.deepEqual(parsed.games[1], { appid: '440', name: 'Team Fortress 2', hours: 0 });
  assert.equal(parsed.games[2].name, 'Hades II & More');
  assert.equal(parseSteamGamesXml('<html><title>Steam Community :: Sign In</title></html>').ok, false);
  assert.equal(parseSteamGamesXml('<gamesList><error><![CDATA[The profile is private]]></error></gamesList>').ok, false);
  assert.equal(parseSteamGamesXml('not xml').ok, false);
});

test('the backlog builder counts real unplayed games, known hours and shortest wins', () => {
  const games = parseSteamGamesXml(XML).games;
  const lengths = new Map([
    ['440', { name: 'Team Fortress 2', mainSeconds: 3600 }],
    ['367520', { name: 'Hollow Knight', mainSeconds: 90000 }],
    ['1145360', { name: 'Hades II', mainSeconds: 7200 }],
  ]);
  const result = buildBacklog(games, lengths);
  assert.equal(result.totalGames, 4);
  assert.equal(result.playedGames, 1);
  assert.equal(result.unplayedGames, 3);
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
});

test('HowLongToBeat parsing picks real main-story seconds and rejects missing matches or times', () => {
  const body = JSON.stringify({ data: [
    { game_name: 'Hades II', comp_main: 85054, comp_plus: 175351, comp_100: 342921 },
    { game_name: 'Other', comp_main: 3600 },
  ] });
  assert.deepEqual(parseHltbSearch(body, 'Hades II'), { name: 'Hades II', mainSeconds: 85054, extraSeconds: 175351, completionistSeconds: 342921 });
  assert.equal(parseHltbSearch(JSON.stringify({ data: [] }), 'Hades II'), null);
  assert.equal(parseHltbSearch(JSON.stringify({ data: [{ game_name: 'Upcoming', comp_main: 0 }] }), 'Upcoming'), null);
  assert.equal(parseHltbSearch('not json', 'Hades II'), null);
});

test('the API combines the public Steam list with real HowLongToBeat lengths and handles private profiles honestly', async () => {
  const calls = [];
  globalThis.fetch = async (url, init = {}) => {
    calls.push({ url: String(url), method: init.method || 'GET', headers: init.headers || {}, body: init.body || null });
    if (String(url).startsWith('https://steamcommunity.com/')) return new Response(XML, { status: 200, headers: { 'content-type': 'text/xml' } });
    if (String(url).startsWith('https://howlongtobeat.com/api/search/site/init')) return new Response(JSON.stringify({ token: 'abc' }), { status: 200, headers: { 'content-type': 'application/json' } });
    if (String(url) === 'https://howlongtobeat.com/api/search/site') {
      const body = JSON.parse(init.body);
      const title = body.searchTerms.join(' ');
      const times = { 'Team Fortress 2': 3600, 'Hades II & More': 7200, 'Hollow Knight': 90000 };
      const main = times[title] || 0;
      return new Response(JSON.stringify({ data: main ? [{ game_name: title, comp_main: main }] : [] }), { status: 200, headers: { 'content-type': 'application/json' } });
    }
    return new Response('unexpected', { status: 404 });
  };
  const res = await onRequest({ request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=Parth_7'), env: {} });
  assert.equal(res.status, 200);
  const data = await res.json();
  assert.equal(data.ok, true);
  assert.equal(data.available, true);
  assert.equal(data.totalGames, 4);
  assert.equal(data.playedGames, 1);
  assert.equal(data.unplayedGames, 3);
  assert.equal(data.lengthsAvailable, true);
  assert.equal(data.knownLengthGames, 3);
  assert.equal(data.hoursLeft, 28);
  assert.deepEqual(data.shortest.map((game) => game.name), ['Team Fortress 2', 'Hades II & More', 'Hollow Knight']);
  assert.ok(calls[0].url.includes('/id/Parth_7/games?tab=all&xml=1'));
  assert.ok(calls.some((call) => call.url === 'https://howlongtobeat.com/api/search/site' && call.method === 'POST'));
  assert.ok(calls.every((call) => !call.url.includes('api.steampowered.com')));

  globalThis.fetch = async () => new Response('<html><title>Steam Community :: Sign In</title></html>', { status: 200 });
  const hidden = await onRequest({ request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=Private_7'), env: {} });
  assert.equal(hidden.status, 200);
  assert.deepEqual(await hidden.json(), { ok: true, available: false, reason: 'private_or_unavailable' });

  const bad = await onRequest({ request: new Request('https://gamehours.pages.dev/api/steam-backlog?profile=https://example.com/id/x'), env: {} });
  assert.equal(bad.status, 400);
  const wrongMethod = await onRequest({ request: new Request('https://gamehours.pages.dev/api/steam-backlog', { method: 'POST' }), env: {} });
  assert.equal(wrongMethod.status, 405);
});

test('the page renders real counts and shortest wins, and shows honest errors for private profiles', async () => {
  const page = runPage(async () => ({ ok: true, status: 200, json: async () => ({
    ok: true, available: true, profile: { name: 'Parth_7' }, totalGames: 100, playedGames: 40, unplayedGames: 60,
    checkedGames: 12, knownLengthGames: 10, unknownLengthGames: 2, hoursLeft: 123.5, lengthLookupLimited: true, maxLengthLookups: 12,
    lengthsAvailable: true, lengthSource: 'HowLongToBeat',
    shortest: [{ name: 'Short Game', mainHours: 1.5 }, { name: 'Hades II', mainHours: 23.6 }],
  }) }));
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
  assert.match(text, /first 12 unplayed games only/);
  assert.match(page.els['backlog-status'].textContent, /Found 60 unplayed games; 10 have real HowLongToBeat/);

  const privatePage = runPage(async () => ({ ok: true, status: 200, json: async () => ({ ok: true, available: false, reason: 'private_or_unavailable' }) }));
  privatePage.els['backlog-profile'].value = 'Private_7';
  privatePage.els['backlog-form'].dispatch('submit', { preventDefault() {} });
  await privatePage.settle();
  assert.equal(privatePage.els['backlog-result'].hidden, true);
  assert.match(privatePage.els['backlog-status'].textContent, /private, hides game details or was not found\. No stats are shown/);

  const missing = runPage(async () => ({ ok: true, status: 200, json: async () => ({
    ok: true, available: true, profile: { name: 'NoLengths' }, totalGames: 2, playedGames: 1, unplayedGames: 1, knownLengthGames: 0, unknownLengthGames: 1, hoursLeft: 0, shortest: [], lengthsAvailable: false,
  }) }));
  missing.els['backlog-profile'].value = 'NoLengths';
  missing.els['backlog-form'].dispatch('submit', { preventDefault() {} });
  await missing.settle();
  const missingText = flatten(missing.els['backlog-result']).join(' ');
  assert.match(missingText, /Known main-story hours left Not available/);
  assert.match(missingText, /HowLongToBeat could not be reached/);
  assert.equal(missing.window.GHSteamBacklog.formatHours(0), '0h');
});
