// Tests for exporting and deleting account data: API calls and dashboard wiring.
// Run with: node --test tests/account-data.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { readFileSync } from 'node:fs';
import { onRequest, resetAccountLimits } from '../web/functions/api/account.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;
const ID = '44254e58-5389-47f9-aed6-76e565df6821';
const KEY = 'my-key';
const hash = crypto.createHash('sha256').update(KEY, 'utf8').digest('hex');

let calls;
let db;

function reply(data, status = 200) {
  return new Response(JSON.stringify(data), { status, headers: { 'content-type': 'application/json' } });
}

function resetDb() {
  db = {
    profiles: [{ id: ID, name: 'Parth', key_hash: hash, username: 'Parth_7', leaderboard_opt_in: true, username_locked_until: '2027-01-01T00:00:00Z' }],
    games: [{ id: 'g1', profile_id: ID, name: 'Hades II', key_hash: 'leak' }, { id: 'g2', profile_id: 'other', name: 'Other' }],
    sessions: [{ id: 's1', profile_id: ID, game_id: 'g1', seconds: 1200 }, { id: 's2', profile_id: 'other', game_id: 'g2', seconds: 60 }],
    devices: [{ id: 'd1', profile_id: ID }],
    ignored_apps: [{ rule_key: 'r1', profile_id: ID }],
  };
  calls = [];
}

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const method = (init.method || 'GET').toUpperCase();
  const body = init.body ? JSON.parse(init.body) : null;
  calls.push({ method, table: target.pathname.replace('/rest/v1/', ''), query: target.search, body });
  assert.equal(target.pathname.startsWith('/rest/v1/'), true);
  const table = target.pathname.replace('/rest/v1/', '');
  const params = target.searchParams;
  const rows = db[table];
  if (!rows) return reply({ message: 'missing table' }, 404);
  const match = rows.filter((row) => {
    if (params.has('key_hash') && row.key_hash !== params.get('key_hash').slice(3)) return false;
    if (params.has('profile_id') && row.profile_id !== params.get('profile_id').slice(3)) return false;
    if (params.has('id') && row.id !== params.get('id').slice(3)) return false;
    return true;
  });
  if (method === 'GET') return reply(match);
  if (method === 'DELETE') {
    db[table] = rows.filter((row) => !match.includes(row));
    return reply(match);
  }
  if (method === 'PATCH') {
    for (const row of match) Object.assign(row, body);
    return reply(match);
  }
  return reply({}, 405);
}

function post(payload) {
  return onRequest({
    request: new Request('https://gamehours.pages.dev/api/account', {
      method: 'POST', headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ key: KEY, ...payload }),
    }),
    env: ENV,
  });
}

beforeEach(() => { resetAccountLimits(); resetDb(); globalThis.fetch = fakeFetch; });
afterEach(() => { globalThis.fetch = realFetch; });

test('export returns the account own profile, games and sessions with no key hash', async () => {
  const res = await post({ action: 'export' });
  assert.equal(res.status, 200);
  const text = await res.text();
  assert.doesNotMatch(text, /key_hash|leak/i);
  const data = JSON.parse(text);
  assert.equal(data.ok, true);
  assert.equal(data.export.account.displayName, 'Parth_7');
  assert.equal(data.export.account.leaderboardOptIn, true);
  assert.deepEqual(data.export.games.map((g) => g.name), ['Hades II']);
  assert.deepEqual(data.export.sessions.map((s) => s.id), ['s1']);
  assert.ok(Number.isFinite(Date.parse(data.export.exportedAt)));
  assert.equal(calls.some((c) => c.method === 'DELETE'), false);
});

test('delete removes only this account play data and turns the public profile off', async () => {
  const res = await post({ action: 'delete' });
  assert.equal(res.status, 200);
  const data = await res.json();
  assert.equal(data.ok, true);
  assert.deepEqual(data.deleted, { sessions: 1, games: 1, devices: 1, ignoredApps: 1 });
  assert.equal(data.account.username, '');
  assert.equal(data.account.leaderboardOptIn, false);
  assert.equal(data.account.usernameLocked, false);
  assert.deepEqual(db.sessions.map((s) => s.id), ['s2'], 'other players keep their sessions');
  assert.deepEqual(db.games.map((g) => g.id), ['g2'], 'other players keep their games');
  assert.equal(db.profiles.length, 1, 'the profile row and access key stay');
  assert.equal(db.profiles[0].key_hash, hash);
  assert.equal(db.profiles[0].leaderboard_opt_in, false);
  assert.equal(db.profiles[0].username, null);
  assert.equal(db.devices.length, 0);
  assert.equal(db.ignored_apps.length, 0);
});

test('the dashboard has export and two-step delete controls wired to real actions', () => {
  const html = readFileSync(new URL('../web/dashboard.html', import.meta.url), 'utf8');
  const js = readFileSync(new URL('../web/js/dashboard.js', import.meta.url), 'utf8');
  assert.match(html, /id="export-account">Export my data</);
  assert.match(html, /id="delete-account"[^>]*>Delete account data</);
  assert.match(html, /id="cancel-delete-account"/);
  assert.match(html, /Delete removes sessions, games, ignored-app rules and devices/);
  assert.match(js, /accountPost\(\{ action: 'export' \}\)/);
  assert.match(js, /link\.download = 'gamehours-account\.json'/);
  assert.match(js, /accountPost\(\{ action: 'delete' \}\)/);
  assert.match(js, /Yes, delete account data/);
  assert.match(js, /armDeleteAccount\(false\)/);
});
