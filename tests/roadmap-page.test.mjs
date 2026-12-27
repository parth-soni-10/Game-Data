// Tests for the public roadmap page, its API and anonymous voting rules.
// Run with: node --test tests/roadmap-page.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import { onRequest, resetRoadmapLimits } from '../web/functions/api/roadmap.js';

const html = readFileSync(new URL('../web/roadmap.html', import.meta.url), 'utf8');
const js = readFileSync(new URL('../web/js/roadmap.js', import.meta.url), 'utf8');
const data = JSON.parse(readFileSync(new URL('../web/data/roadmap.json', import.meta.url), 'utf8'));
const sql = readFileSync(new URL('../web/supabase/roadmap.sql', import.meta.url), 'utf8');
const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'service-key' };
const realFetch = globalThis.fetch;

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
    children: [],
    style: {},
    classList: {
      add(...names) { for (const name of names) classes.add(name); },
      remove(...names) { for (const name of names) classes.delete(name); },
      contains(name) { return classes.has(name); },
    },
    addEventListener(type, fn) {
      if (!listeners.has(type)) listeners.set(type, []);
      listeners.get(type).push(fn);
    },
    dispatch(type, event = {}) {
      for (const fn of listeners.get(type) || []) fn(event);
    },
    setAttribute(name, value) { attrs.set(name, String(value)); },
    getAttribute(name) { return attrs.has(name) ? attrs.get(name) : null; },
    appendChild(child) { this.children.push(child); return child; },
    closest() { return null; },
    querySelector() { return null; },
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
    set(value) { text = String(value); if (text === '') this.children = []; },
  });
  return el;
}

function runPage(fetchImpl, { stored = [] } = {}) {
  const buttons = data.items.map((item) => {
    const button = makeEl('button');
    button.dataset.roadmapVote = item.id;
    const card = makeEl('li');
    card.className = 'roadmap__item';
    const heading = makeEl('h2');
    heading.className = 'roadmap__title';
    heading.textContent = item.title;
    card.querySelector = (selector) => (selector === '.roadmap__title' ? heading : null);
    button.closest = (selector) => (selector === '.roadmap__item' ? card : null);
    return button;
  });
  const counts = Object.fromEntries(data.items.map((item) => [item.id, makeEl('span')]));
  const status = makeEl('p');
  status.id = 'roadmap-status';
  const storage = new Map();
  if (stored.length > 0) storage.set('gamehours.roadmap.votes', JSON.stringify(stored));
  const document = {
    getElementById(id) { return id === 'roadmap-status' ? status : null; },
    querySelectorAll(selector) {
      if (selector === '[data-roadmap-vote]') return buttons;
      return [];
    },
    querySelector(selector) {
      const match = /^\[data-roadmap-count="([^"]+)"\]$/.exec(selector);
      return match ? counts[match[1]] || null : null;
    },
  };
  const localStorage = {
    getItem(name) { return storage.has(name) ? storage.get(name) : null; },
    setItem(name, value) { storage.set(name, String(value)); },
  };
  const window = {};
  vm.runInNewContext(js, {
    window,
    document,
    localStorage,
    fetch: fetchImpl,
    setTimeout,
    clearTimeout,
    console,
  }, { filename: 'roadmap.js' });
  const settle = async () => {
    for (let i = 0; i < 8; i += 1) await new Promise((resolve) => setTimeout(resolve, 0));
  };
  return { buttons, counts, status, storage, window, settle };
}

function get(body) {
  return onRequest({ request: new Request('https://gamehours.pages.dev/api/roadmap', { method: 'GET' }), env: ENV, body });
}

beforeEach(() => resetRoadmapLimits());
afterEach(() => { globalThis.fetch = realFetch; });

test('the roadmap page lists every real roadmap item from the repo JSON with a vote control', () => {
  assert.equal(data.items.length >= 8, true);
  assert.equal(new Set(data.items.map((item) => item.id)).size, data.items.length, 'roadmap ids are unique');
  assert.match(html, /<title>Game Hours roadmap: vote on what comes next<\/title>/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours.pages.dev\/roadmap">/);
  assert.match(html, /<h1>Roadmap<\/h1>/);
  assert.match(html, /Votes are anonymous integer totals only: no account, email, or stored IP address\./);
  assert.match(html, /id="roadmap-status" role="status" aria-live="polite"/);
  for (const item of data.items) {
    assert.ok(html.includes('data-roadmap-vote="' + item.id + '"'), item.id + ' vote button');
    assert.ok(html.includes('data-roadmap-count="' + item.id + '"'), item.id + ' count');
    assert.ok(html.includes(item.title), item.id + ' title');
    assert.ok(html.includes(item.summary), item.id + ' summary');
  }
  assert.doesNotMatch(html, /\d+ votes<\/span>/, 'no invented counts in the static page');
  assert.match(html, /<script src="\/js\/hashed\/roadmap\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.match(html, /<script src="\/js\/hashed\/suggest\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.match(html, /<script src="\/js\/hashed\/tooltip\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.match(html, /<a href="\/privacy">privacy note<\/a>/);
  assert.match(html, /Made by Parth and Aaradhya/);
  assert.match(sql, /create table if not exists gamehours\.roadmap_votes/);
  assert.match(sql, /create or replace function gamehours\.roadmap_vote/);
  assert.match(sql, /revoke all on gamehours\.roadmap_votes from public, anon, authenticated/);
  assert.match(sql, /grant execute on function gamehours\.roadmap_vote\(text\) to service_role/);
});

test('the roadmap API returns real totals and posts an atomic anonymous vote', async () => {
  const calls = [];
  globalThis.fetch = async (url, init = {}) => {
    calls.push({ url: String(url), method: init.method || 'GET', body: init.body ? JSON.parse(init.body) : null });
    if (String(url).includes('roadmap_votes')) {
      return new Response(JSON.stringify([
        { item: 'tv-mode', votes: 7 },
        { item: 'detection-demo', votes: 3 },
        { item: 'not-a-real-item', votes: 999 },
      ]), { status: 200, headers: { 'content-type': 'application/json' } });
    }
    if (String(url).includes('rpc/roadmap_vote')) {
      return new Response('4', { status: 200, headers: { 'content-type': 'application/json' } });
    }
    return new Response('[]', { status: 404 });
  };
  const listed = await get();
  assert.equal(listed.status, 200);
  const listing = await listed.json();
  assert.equal(listing.ok, true);
  assert.equal(listing.available, true);
  assert.deepEqual(listing.counts, { 'tv-mode': 7, 'detection-demo': 3 });
  assert.equal(calls[0].url, 'https://supabase.test/rest/v1/roadmap_votes?select=item,votes');

  const voted = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/roadmap', {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'cf-connecting-ip': '203.0.113.5' },
      body: JSON.stringify({ item: 'detection-demo' }),
    }),
    env: ENV,
  });
  assert.equal(voted.status, 200);
  assert.deepEqual(await voted.json(), { ok: true, item: 'detection-demo', votes: 4 });
  assert.equal(calls[1].method, 'POST');
  assert.equal(calls[1].body.p_item, 'detection-demo');
});

test('the roadmap API degrades honestly when the table is missing and rejects bad requests', async () => {
  globalThis.fetch = async () => new Response('{"message":"missing"}', { status: 404 });
  const listed = await get();
  assert.equal(listed.status, 200);
  assert.deepEqual(await listed.json(), { ok: true, available: false, counts: {} });

  const badMethod = await onRequest({ request: new Request('https://gamehours.pages.dev/api/roadmap', { method: 'DELETE' }), env: ENV });
  assert.equal(badMethod.status, 405);
  const unknown = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/roadmap', { method: 'POST', body: JSON.stringify({ item: 'free-money' }) }),
    env: ENV,
  });
  assert.equal(unknown.status, 400);
  assert.equal((await unknown.json()).error, 'unknown_item');
  const malformed = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/roadmap', { method: 'POST', body: 'not json' }),
    env: ENV,
  });
  assert.equal(malformed.status, 400);
  const noEnv = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/roadmap', { method: 'POST', body: JSON.stringify({ item: 'tv-mode' }) }),
    env: {},
  });
  assert.equal(noEnv.status, 503);
  globalThis.fetch = async () => new Response('{"message":"missing"}', { status: 404 });
  const failedVote = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/roadmap', { method: 'POST', body: JSON.stringify({ item: 'tv-mode' }) }),
    env: ENV,
  });
  assert.equal(failedVote.status, 503);
});

test('the roadmap page loads real counts, posts one vote and remembers it in this browser', async () => {
  const calls = [];
  const fetchImpl = async (url, init = {}) => {
    calls.push({ url, method: init.method || 'GET', body: init.body ? JSON.parse(init.body) : null });
    if (!init.method || init.method === 'GET') {
      return { ok: true, status: 200, json: async () => ({ ok: true, available: true, counts: { 'tv-mode': 2, 'detection-demo': 0 } }) };
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, item: 'tv-mode', votes: 3 }) };
  };
  const page = runPage(fetchImpl);
  await page.settle();
  assert.equal(page.counts['tv-mode'].textContent, '2 votes');
  assert.equal(page.counts['detection-demo'].textContent, '0 votes');
  assert.equal(page.buttons.every((button) => !button.disabled), true);
  assert.match(page.status.textContent, /roadmap items/);

  const tv = page.buttons.find((button) => button.dataset.roadmapVote === 'tv-mode');
  tv.dispatch('click');
  await page.settle();
  assert.equal(tv.disabled, true);
  assert.equal(tv.textContent, 'Voted');
  assert.equal(page.counts['tv-mode'].textContent, '3 votes');
  assert.match(page.status.textContent, /Voted for TV mode on Windows\. 3 votes so far\./);
  assert.equal(calls.length, 2);
  assert.equal(calls[1].method, 'POST');
  assert.equal(calls[1].body.item, 'tv-mode');
  assert.equal(page.storage.get('gamehours.roadmap.votes'), '["tv-mode"]');
  assert.equal(page.window.GHRoadmap.formatVotes(1), '1 vote');
});

test('a browser that already voted sees Voted, and unavailable voting shows no invented counts', async () => {
  const already = runPage(async () => ({ ok: true, status: 200, json: async () => ({ ok: true, available: true, counts: { 'tv-mode': 5 } }) }), { stored: ['tv-mode'] });
  await already.settle();
  const tv = already.buttons.find((button) => button.dataset.roadmapVote === 'tv-mode');
  assert.equal(tv.disabled, true);
  assert.equal(tv.textContent, 'Voted');
  assert.equal(already.counts['tv-mode'].textContent, '5 votes');

  const down = runPage(async () => ({ ok: true, status: 200, json: async () => ({ ok: true, available: false, counts: {} }) }));
  await down.settle();
  assert.equal(down.buttons.every((button) => button.disabled), true);
  assert.equal(down.buttons.every((button) => button.textContent === 'Unavailable'), true);
  assert.equal(down.counts['tv-mode'].textContent, 'Voting not connected');
  assert.match(down.status.textContent, /not connected yet/);
  assert.match(down.status.textContent, /no counts are shown/);
});

test('a failed vote re-enables the button and says so plainly', async () => {
  const calls = [];
  const page = runPage(async (url, init = {}) => {
    calls.push(init.method || 'GET');
    if (!init.method || init.method === 'GET') {
      return { ok: true, status: 200, json: async () => ({ ok: true, available: true, counts: {} }) };
    }
    return { ok: false, status: 429, json: async () => ({ error: 'rate_limited' }) };
  });
  await page.settle();
  const button = page.buttons[0];
  button.dispatch('click');
  await page.settle();
  assert.equal(calls.length, 2);
  assert.equal(button.disabled, false);
  assert.match(page.status.textContent, /Try again in a minute/);
});
