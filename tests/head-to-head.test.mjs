// Tests for the public head-to-head compare page and its privacy rules.
// Run with: node --test tests/head-to-head.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const html = readFileSync(new URL('../web/head-to-head.html', import.meta.url), 'utf8');
const source = readFileSync(new URL('../web/js/head-to-head.js', import.meta.url), 'utf8');

function makeEl(tag = 'div') {
  let text = '';
  const classes = new Set();
  const attrs = new Map();
  const listeners = new Map();
  const el = {
    tagName: tag.toUpperCase(),
    id: '',
    dataset: {},
    hidden: false,
    value: '',
    disabled: false,
    children: [],
    style: {},
    classList: {
      add(...names) { for (const name of names) if (name) classes.add(name); },
      remove(...names) { for (const name of names) classes.delete(name); },
      contains(name) { return classes.has(name); },
    },
    addEventListener(type, fn) {
      if (!listeners.has(type)) listeners.set(type, []);
      listeners.get(type).push(fn);
    },
    dispatch(type, event = {}) {
      if (type === 'submit' && typeof event.preventDefault !== 'function') event.preventDefault = () => {};
      for (const fn of listeners.get(type) || []) fn(event);
    },
    setAttribute(name, value) { attrs.set(name, String(value)); },
    getAttribute(name) { return attrs.has(name) ? attrs.get(name) : null; },
    appendChild(child) { this.children.push(child); return child; },
    append(...items) { this.children.push(...items); },
    select() {},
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
  if (typeof node === 'string') {
    out.push(node);
    return out;
  }
  if (node.textContent) out.push(node.textContent);
  for (const child of node.children || []) flatten(child, out);
  return out;
}

function runPage(fetchImpl, { search = '' } = {}) {
  const ids = ['h2h-form', 'h2h-you', 'h2h-them', 'h2h-status', 'h2h-share', 'h2h-link', 'h2h-result', 'h2h-submit', 'h2h-copy'];
  const els = Object.fromEntries(ids.map((id) => [id, makeEl()]));
  for (const id of ids) els[id].id = id;
  els['h2h-share'].hidden = true;
  els['h2h-result'].hidden = true;
  const replaced = [];
  const document = {
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
    createTextNode(text) { return { nodeType: 3, textContent: String(text) }; },
    execCommand() { return false; },
  };
  const window = {
    location: {
      origin: 'https://gamehours.pages.dev',
      pathname: '/head-to-head',
      search,
    },
    history: {
      replaceState(_state, _title, url) { replaced.push(url); },
    },
  };
  const navigator = { clipboard: { writeText: async () => {} } };
  vm.runInNewContext(source, {
    window,
    document,
    navigator,
    fetch: fetchImpl,
    URLSearchParams,
    encodeURIComponent,
    AbortController,
    setTimeout,
    clearTimeout,
    console,
  }, { filename: 'head-to-head.js' });
  const settle = async () => {
    for (let i = 0; i < 8; i += 1) await new Promise((resolve) => setTimeout(resolve, 0));
  };
  return { els, window, replaced, settle };
}

function publicProfile(name, totalSeconds, sessionCount, games) {
  return {
    ok: true,
    public: true,
    profile: {
      displayName: name,
      totalSeconds,
      sessionCount,
      topGames: games.map(([game, seconds]) => ({ name: game, seconds })),
      recentActivity: [{ game: games[0]?.[0] || 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 600, leak: 'secret' }],
      playDays: [
        { date: '2026-12-20', seconds: 600 },
        { date: '2026-12-21', seconds: 300 },
        { date: 'bad-date', seconds: 9999 },
      ],
      key_hash: 'secret',
    },
  };
}

test('the head-to-head page has a real form, share box, live status and public-only privacy copy', () => {
  assert.match(html, /<title>Game Hours head-to-head: compare two public players<\/title>/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours\.pages\.dev\/head-to-head">/);
  assert.match(html, /<form class="h2h__form" id="h2h-form" novalidate>/);
  assert.match(html, /<label for="h2h-you">Your public username<\/label>/);
  assert.match(html, /<label for="h2h-them">Their public username<\/label>/);
  assert.match(html, /id="h2h-status" role="status" aria-live="polite"/);
  assert.match(html, /id="h2h-share" hidden/);
  assert.match(html, /<label for="h2h-link">Shareable link<\/label>/);
  assert.match(html, /id="h2h-result" aria-live="polite" hidden/);
  assert.match(html, /Only players who turned on their public profile are shown; private, unknown or opted-out names reveal no stats\./);
  assert.match(html, /<nav class="crumbs" aria-label="Breadcrumb">/);
  assert.match(html, /<nav aria-label="Footer">[\s\S]*href="\/head-to-head"/);
  assert.match(html, /Made by Parth and Aaradhya/);
  assert.match(html, /<script src="\/js\/hashed\/suggest\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.match(html, /<script src="\/js\/hashed\/tooltip\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.match(html, /<script src="\/js\/hashed\/head-to-head\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.doesNotMatch(source, /SUPABASE_SERVICE|service_role|key_hash/);
});

test('public profile helpers compare real totals and keep shared top games case-insensitive', () => {
  const { window, els } = runPage(async () => ({ ok: true, json: async () => ({}) }));
  const h2h = window.GHHeadToHead;
  assert.ok(h2h);
  const you = h2h.cleanProfile({
    displayName: ' Parth_7 ',
    totalSeconds: 9000,
    sessionCount: 4,
    topGames: [
      { name: 'Hades II', seconds: 3600 },
      { name: 'Secret', seconds: 0 },
    ],
    playDays: [{ date: '2026-12-20', seconds: 600 }, { date: 'nope', seconds: 999 }],
    key_hash: 'leak',
  });
  const them = h2h.cleanProfile({
    displayName: 'Sam_2',
    totalSeconds: 7200,
    sessionCount: 2,
    topGames: [{ name: 'hades ii', seconds: 1800 }],
  });
  assert.equal(you.displayName, 'Parth_7');
  assert.equal(you.averageSession, 2250);
  assert.equal(you.playedDays, 1);
  const rows = h2h.compareRows(you, them);
  assert.equal(rows[0].yourLead, true);
  assert.equal(rows[0].theirLead, false);
  const shared = h2h.sharedTopGames(you, them);
  assert.equal(shared.length, 1);
  assert.equal(shared[0].name, 'Hades II');
  assert.equal(shared[0].theirSeconds, 1800);
  assert.equal(h2h.formatDuration(0), '0m');
  assert.equal(h2h.formatDuration(45), '<1m');
  assert.equal(h2h.formatDuration(9000), '2h 30m');
  assert.equal(h2h.shareUrl({ origin: 'https://gamehours.pages.dev', pathname: '/head-to-head' }, 'Parth_7', 'Sam 2'),
    'https://gamehours.pages.dev/head-to-head?you=Parth_7&them=Sam%202');
  const parsed = h2h.queryNames('?you=Parth_7&them=Sam_2');
  assert.equal(parsed.you, 'Parth_7');
  assert.equal(parsed.them, 'Sam_2');
  assert.equal(els['h2h-form'].children.length >= 0, true);
});

test('comparing two public profiles builds the table and shareable link from real API data', async () => {
  const calls = [];
  const fetchImpl = async (url) => {
    calls.push(url);
    if (url.includes('Parth_7')) return { ok: true, json: async () => publicProfile('Parth_7', 9000, 4, [['Hades II', 3600], ['Celeste', 1800]]) };
    return { ok: true, json: async () => publicProfile('Sam_2', 7200, 2, [['hades ii', 1800], ['Portal 2', 900]]) };
  };
  const page = runPage(fetchImpl, { search: '?you=Parth_7&them=Sam_2' });
  await page.settle();
  assert.equal(calls.length, 2);
  assert.ok(calls.every((url) => url.startsWith('/api/profile?name=')));
  assert.equal(page.els['h2h-result'].hidden, false);
  const text = flatten(page.els['h2h-result']).join(' ');
  assert.match(text, /Parth_7 vs Sam_2/);
  assert.match(text, /2h 30m/);
  assert.match(text, /2h\b/);
  assert.match(text, /Hades II/);
  assert.match(text, /Shared in your top five/);
  assert.doesNotMatch(text, /secret|key_hash|leak/i);
  assert.equal(page.els['h2h-share'].hidden, false);
  assert.match(page.els['h2h-link'].value, /\/head-to-head\?you=Parth_7&them=Sam_2$/);
  assert.match(page.els['h2h-status'].textContent, /Compared Parth_7 and Sam_2/);
  assert.ok(page.replaced.some((url) => url.includes('you=Parth_7') && url.includes('them=Sam_2')));
});

test('a private or unknown profile shows no stats and never compares from other data', async () => {
  const calls = [];
  const fetchImpl = async (url) => {
    calls.push(url);
    if (url.includes('Parth_7')) return { ok: true, json: async () => publicProfile('Parth_7', 9000, 4, [['Hades II', 3600]]) };
    return { ok: true, json: async () => ({ ok: true, public: false }) };
  };
  const page = runPage(fetchImpl, { search: '?you=Parth_7&them=Private_2' });
  await page.settle();
  assert.equal(calls.length, 2);
  assert.equal(page.els['h2h-result'].hidden, true);
  assert.equal(flatten(page.els['h2h-result']).join(' '), '');
  assert.match(page.els['h2h-status'].textContent, /private, opted out or unknown/);
  assert.doesNotMatch(page.els['h2h-status'].textContent, /2h 30m/);
});

test('the same username is rejected before any request is made', async () => {
  let called = false;
  const page = runPage(async () => {
    called = true;
    return { ok: true, json: async () => ({ ok: true, public: false }) };
  });
  page.els['h2h-you'].value = 'Parth_7';
  page.els['h2h-them'].value = 'parth_7';
  page.els['h2h-form'].dispatch('submit');
  await page.settle();
  assert.equal(called, false);
  assert.equal(page.els['h2h-result'].hidden, true);
  assert.match(page.els['h2h-status'].textContent, /two different public usernames/);
});

test('missing profile names ask for two names without fetching or showing a share link', async () => {
  let called = false;
  const page = runPage(async () => {
    called = true;
    return { ok: true, json: async () => ({}) };
  });
  page.els['h2h-you'].value = 'Parth_7';
  page.els['h2h-them'].value = '';
  page.els['h2h-form'].dispatch('submit');
  await page.settle();
  assert.equal(called, false);
  assert.equal(page.els['h2h-share'].hidden, true);
  assert.match(page.els['h2h-status'].textContent, /Type two public usernames/);
});
