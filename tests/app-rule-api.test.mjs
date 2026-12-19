// Tests for web/functions/api/app-rule.js against an in-memory PostgREST fake.
// Run with: node --test tests/app-rule-api.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { readFileSync } from 'node:fs';
import { onRequest, resetAppRuleLimits } from '../web/functions/api/app-rule.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;
const KEY = 'Lime Otter-42';

function sha256(text) {
  return crypto.createHash('sha256').update(text, 'utf8').digest('hex');
}

function keyHash(raw) {
  const key = raw.normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
  return sha256(key);
}

function reply(status, data) {
  if (status === 204) return new Response(null, { status });
  return new Response(data === undefined ? null : JSON.stringify(data), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

let db;
let profileId;

function resetDb() {
  profileId = crypto.randomUUID();
  db = {
    profiles: [{ id: profileId, name: 'Player', key_hash: keyHash(KEY) }],
    games: [
      {
        id: '11111111-1111-4111-8111-111111111111',
        profile_id: profileId,
        name: 'VLC media player',
        source: 'Other',
        exe: 'vlc.exe',
        path_pattern: '*\\program files\\videolan\\vlc\\vlc.exe',
      },
      {
        id: '22222222-2222-4222-8222-222222222222',
        profile_id: profileId,
        name: 'Hollow Knight',
        source: 'Steam',
        exe: 'hollow_knight.exe',
        path_pattern: '*\\steamapps\\common\\hollow knight\\hollow_knight.exe',
      },
    ],
    sessions: [
      { id: 's1', profile_id: profileId, game_id: '11111111-1111-4111-8111-111111111111', seconds: 600 },
      { id: 's2', profile_id: profileId, game_id: '22222222-2222-4222-8222-222222222222', seconds: 1200 },
    ],
    ignored_apps: [],
  };
}

function columnFilter(params) {
  const filters = [];
  for (const [key, value] of params.entries()) {
    if (['select', 'limit', 'order', 'on_conflict', 'offset'].includes(key)) continue;
    if (value.startsWith('eq.')) filters.push((row) => String(row[key] ?? '') === value.slice(3));
    else if (value.startsWith('in.(') && value.endsWith(')')) {
      const list = value.slice(4, -1).split(',');
      filters.push((row) => list.includes(String(row[key] ?? '')));
    }
  }
  return filters;
}

function project(rows, params) {
  const select = params.get('select');
  if (!select || select === '*') return rows;
  const cols = select.split(',').map((col) => col.trim());
  return rows.map((row) => Object.fromEntries(cols.map((col) => [col, row[col] ?? null])));
}

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const table = target.pathname.replace('/rest/v1/', '');
  assert.ok(table in db, `unexpected table ${table}`);
  const params = target.searchParams;
  const filters = columnFilter(params);
  const matching = (row) => filters.every((check) => check(row));
  const method = (init.method || 'GET').toUpperCase();
  const prefer = new Headers(init.headers || {}).get('prefer') || '';

  if (method === 'GET') {
    let rows = db[table].filter(matching);
    const range = new Headers(init.headers || {}).get('range');
    if (range) {
      const [from, to] = range.split('-').map(Number);
      rows = rows.slice(from, to + 1);
    }
    return reply(200, project(rows, params));
  }
  if (method === 'POST') {
    const body = init.body ? JSON.parse(init.body) : [];
    const incoming = Array.isArray(body) ? body : [body];
    const conflict = params.get('on_conflict');
    const cols = conflict ? conflict.split(',') : [];
    for (const raw of incoming) {
      const row = { ...raw };
      const existing = cols.length
        ? db[table].find((item) => cols.every((col) => item[col] === row[col]))
        : null;
      if (existing) {
        if (prefer.includes('resolution=merge-duplicates')) Object.assign(existing, row);
        continue;
      }
      db[table].push(row);
    }
    return reply(201, null);
  }
  if (method === 'DELETE') {
    db[table] = db[table].filter((row) => !matching(row));
    return reply(204);
  }
  return reply(405, { message: 'method' });
}

function post(body) {
  return onRequest({
    request: new Request('https://gamehours.pages.dev/api/app-rule', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body),
    }),
    env: ENV,
  });
}

beforeEach(() => {
  resetDb();
  resetAppRuleLimits();
  globalThis.fetch = fakeFetch;
});

afterEach(() => {
  globalThis.fetch = realFetch;
});

test('app rule requests are rate limited per client', async () => {
  const send = () => onRequest({
    request: new Request('https://gamehours.pages.dev/api/app-rule', {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'cf-connecting-ip': '203.0.113.82' },
      body: JSON.stringify({ key: '', action: 'ignore', name: 'App' }),
    }),
    env: ENV,
  });
  for (let i = 0; i < 120; i += 1) assert.equal((await send()).status, 401, `request ${i + 1}`);
  const blocked = await send();
  assert.equal(blocked.status, 429);
  assert.equal((await blocked.json()).error, 'rate_limited');
  assert.ok(Number(blocked.headers.get('retry-after')) >= 1);
});

test('ignore saves a rule keyed by exe and path from the game row', async () => {
  const res = await post({ key: KEY, action: 'ignore', name: 'VLC media player' });
  assert.equal(res.status, 200);
  const body = await res.json();
  assert.equal(body.ok, true);
  assert.equal(body.rule.exe, 'vlc.exe');
  assert.equal(body.rule.pathPattern, '*\\program files\\videolan\\vlc\\vlc.exe');
  assert.equal(body.rule.deleted, false);
  assert.ok(body.rule.updated > 0);
  assert.equal(db.ignored_apps.length, 1);
  assert.equal(db.ignored_apps[0].profile_id, profileId);
  assert.equal(body.ignoredApps.length, 1);
});

test('undo writes a newer tombstone and ignore can turn the rule back on', async () => {
  const first = await (await post({ key: KEY, action: 'ignore', name: 'VLC media player' })).json();
  const activeTime = first.rule.updated;

  const undoRes = await post({ key: KEY, action: 'undo', name: 'VLC media player' });
  assert.equal(undoRes.status, 200);
  const undo = await undoRes.json();
  assert.equal(db.ignored_apps.length, 1);
  assert.equal(db.ignored_apps[0].deleted, true);
  assert.ok(db.ignored_apps[0].updated > activeTime);

  const again = await (
    await post({ key: KEY, action: 'ignore', name: 'VLC media player' })
  ).json();
  assert.equal(again.rule.deleted, false);
  assert.ok(again.rule.updated > db.ignored_apps[0].updated || again.rule.updated > activeTime);
  assert.equal(db.ignored_apps[0].deleted, false);
});

test('delete removes the game row, its sessions and its rules', async () => {
  await post({ key: KEY, action: 'ignore', name: 'VLC media player' });
  assert.equal(db.sessions.length, 2);

  const res = await post({ key: KEY, action: 'delete', name: 'VLC media player' });
  assert.equal(res.status, 200);
  const body = await res.json();
  assert.equal(body.deleted, 1);
  assert.equal(db.games.some((row) => row.name === 'VLC media player'), false);
  assert.equal(db.games.some((row) => row.name === 'Hollow Knight'), true);
  assert.equal(db.sessions.some((row) => row.id === 's1'), false);
  assert.equal(db.sessions.some((row) => row.id === 's2'), true);
  assert.equal(db.ignored_apps.length, 0);
});

test('a nameless delete matches the app by exe and pathPattern', async () => {
  const res = await post({
    key: KEY,
    action: 'delete',
    exe: 'vlc.exe',
    pathPattern: '*\\program files\\videolan\\vlc\\vlc.exe',
  });
  assert.equal(res.status, 200);
  const body = await res.json();
  assert.equal(body.deleted, 1);
  assert.equal(db.games.some((row) => row.name === 'VLC media player'), false);
  assert.equal(db.games.some((row) => row.name === 'Hollow Knight'), true);
  assert.equal(db.sessions.some((row) => row.id === 's1'), false);
  assert.equal(db.sessions.some((row) => row.id === 's2'), true);
});

test('two name-only rules for different apps do not overwrite each other', async () => {
  const first = await post({ key: KEY, action: 'ignore', name: 'App Alpha' });
  assert.equal(first.status, 200);
  const second = await post({ key: KEY, action: 'ignore', name: 'App Beta' });
  assert.equal(second.status, 200);
  assert.equal(db.ignored_apps.length, 2);
  const keys = db.ignored_apps.map((rule) => rule.rule_key).sort();
  assert.deepEqual(keys, ['name:app alpha', 'name:app beta']);

  const again = await post({ key: KEY, action: 'ignore', name: 'App Alpha' });
  assert.equal(again.status, 200);
  assert.equal(db.ignored_apps.length, 2, 'the same name updates its own rule');
});

test('bad requests and an unknown key are refused', async () => {
  const get = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/app-rule', { method: 'GET' }),
    env: ENV,
  });
  assert.equal(get.status, 405);
  assert.equal(get.headers.get('allow'), 'POST');
  assert.equal((await post({ key: KEY, action: 'other', name: 'X' })).status, 400);
  assert.equal((await post({ key: 'no such key', action: 'ignore', name: 'X' })).status, 401);
  assert.equal((await post({ key: KEY, action: 'ignore', name: '' })).status, 400);
});

test('games beyond the first 1000 rows are read for rules', async () => {
  const many = Array.from({ length: 1001 }, (_, i) => ({
    id: crypto.randomUUID(),
    profile_id: profileId,
    name: `Game ${i}`,
    source: 'Steam',
    exe: `game${i}.exe`,
    path_pattern: `*\\game${i}.exe`,
  }));
  many[1000] = {
    ...many[1000],
    name: 'Late Game',
    exe: 'late.exe',
    path_pattern: '*\\late.exe',
  };
  db.games = many;
  const res = await post({ key: KEY, action: 'ignore', name: 'Late Game' });
  assert.equal(res.status, 200);
  const body = await res.json();
  assert.equal(body.rule.exe, 'late.exe');
  assert.equal(body.rule.pathPattern, '*\\late.exe');
});

test('the dashboard shows both buttons on every game row', () => {
  const js = readFileSync(new URL('../web/js/dashboard.js', import.meta.url), 'utf8');
  assert.match(js, /This is not a game/);
  assert.match(js, /Delete from library/);
  assert.match(js, /\/api\/app-rule/);
  const html = readFileSync(new URL('../web/dashboard.html', import.meta.url), 'utf8');
  assert.match(html, /id="action-note"/);
});
