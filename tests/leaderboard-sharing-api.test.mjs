// Server tests for leaderboard sharing on/off and public visibility.
// Run with: node --test tests/leaderboard-sharing-api.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { onRequest as accountRequest, resetAccountLimits } from '../web/functions/api/account.js';
import { onRequest as leaderboardRequest } from '../web/functions/api/leaderboard.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;
const OWNER_KEY = 'owner-secret-key';
const OTHER_KEY = 'other-secret-key';
const PRIVATE_KEY = 'private-secret-key';

function normalizeKey(value) {
  return value.normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
}

function keyHash(raw) {
  return crypto.createHash('sha256').update(normalizeKey(raw), 'utf8').digest('hex');
}

let db;
let calls;

function resetDb() {
  db = {
    profiles: [
      { id: 'profile-owner', username: 'Owner_1', key_hash: keyHash(OWNER_KEY), leaderboard_opt_in: false, username_locked_until: null },
      { id: 'profile-other', username: 'Other_2', key_hash: keyHash(OTHER_KEY), leaderboard_opt_in: true, username_locked_until: null },
      { id: 'profile-private', username: 'Private_3', key_hash: keyHash(PRIVATE_KEY), leaderboard_opt_in: false, username_locked_until: null },
    ],
  };
  calls = [];
}

function reply(status, data) {
  if (status === 204) return new Response(null, { status });
  return new Response(JSON.stringify(data), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

function project(row, select) {
  if (!select || select === '*') return { ...row };
  const out = {};
  for (const col of select.split(',').map((part) => part.trim())) out[col] = row[col] ?? null;
  return out;
}

function owner() {
  return db.profiles.find((row) => row.id === 'profile-owner');
}

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const method = (init.method || 'GET').toUpperCase();
  const body = init.body ? JSON.parse(init.body) : null;
  const headers = new Headers(init.headers || {});
  calls.push({ path: target.pathname + target.search, method, body });
  assert.equal(headers.get('apikey'), ENV.SUPABASE_SERVICE_KEY);
  assert.equal(headers.get('authorization'), `Bearer ${ENV.SUPABASE_SERVICE_KEY}`);

  if (target.pathname === '/rest/v1/presence') return reply(204);
  if (target.pathname === '/rest/v1/rpc/public_leaderboard_games') {
    return reply(200, [{ rank_no: 1, name: 'Hades II', seconds: 7200, key_hash: 'leak', profile_id: 'profile-owner' }]);
  }
  if (target.pathname === '/rest/v1/rpc/public_leaderboard_players') {
    // Mirrors the SQL rule: only profiles with leaderboard_opt_in = true.
    const rows = db.profiles
      .filter((row) => row.leaderboard_opt_in === true && row.username)
      .map((row, index) => ({
        rank_no: index + 1,
        username: row.username,
        seconds: 3600 - index * 60,
        key_hash: row.key_hash,
        id: row.id,
        profile_id: row.id,
      }));
    return reply(200, rows);
  }
  if (target.pathname !== '/rest/v1/profiles') return reply(404, { message: 'unexpected path' });

  const params = target.searchParams;
  const select = params.get('select');
  const rows = db.profiles.filter((row) => {
    if (params.has('key_hash') && String(row.key_hash) !== params.get('key_hash').slice(3)) return false;
    if (params.has('id')) {
      const value = params.get('id');
      if (value.startsWith('eq.') && row.id !== value.slice(3)) return false;
      if (value.startsWith('neq.') && row.id === value.slice(4)) return false;
    }
    return true;
  });
  if (method === 'GET') {
    const limit = Number(params.get('limit'));
    const out = Number.isFinite(limit) && limit > 0 ? rows.slice(0, limit) : rows;
    return reply(200, out.map((row) => project(row, select)));
  }
  if (method === 'PATCH') {
    if (rows.length !== 1) return reply(401, { message: 'no matching profile' });
    const row = rows[0];
    Object.assign(row, body || {});
    return reply(200, [project(row, select)]);
  }
  return reply(405, { message: 'method not supported' });
}

function postAccount(body) {
  return accountRequest({
    request: new Request('https://gamehours.pages.dev/api/account', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body),
    }),
    env: ENV,
  });
}

function getBoard() {
  return leaderboardRequest({
    request: new Request('https://gamehours.pages.dev/api/leaderboard', { method: 'GET' }),
    env: ENV,
  });
}

beforeEach(() => {
  resetDb();
  resetAccountLimits();
  globalThis.fetch = fakeFetch;
});

afterEach(() => {
  globalThis.fetch = realFetch;
});

test('only the signed-in owner can turn sharing on or off, and the public leaderboard follows the flag', async () => {
  let res = await getBoard();
  let text = await res.text();
  let data = JSON.parse(text);
  assert.equal(res.status, 200);
  assert.deepEqual(data.players.map((row) => row.username), ['Other_2']);
  assert.doesNotMatch(text, /key_hash|profile-owner|profile-other|profile-private|Private_3|leak/i);

  const noKey = await postAccount({ action: 'leaderboard', leaderboardOptIn: true });
  assert.equal(noKey.status, 401);
  const wrongKey = await postAccount({ key: 'not-the-owner', action: 'leaderboard', leaderboardOptIn: true });
  assert.equal(wrongKey.status, 401);
  assert.equal(owner().leaderboard_opt_in, false, 'failed sign-in changes nothing');

  // Another signed-in player can change only their own flag, never the owner's.
  const otherOff = await postAccount({ key: OTHER_KEY, action: 'leaderboard', leaderboardOptIn: false });
  assert.equal(otherOff.status, 200);
  assert.equal((await otherOff.json()).account.leaderboardOptIn, false);
  assert.equal(owner().leaderboard_opt_in, false);
  await postAccount({ key: OTHER_KEY, action: 'leaderboard', leaderboardOptIn: true });

  const got = await postAccount({ key: OWNER_KEY, action: 'get' });
  assert.equal(got.status, 200);
  assert.equal((await got.json()).account.leaderboardOptIn, false);

  const on = await postAccount({ key: OWNER_KEY, action: 'leaderboard', leaderboardOptIn: true });
  assert.equal(on.status, 200);
  assert.equal((await on.json()).account.leaderboardOptIn, true);
  assert.equal(owner().leaderboard_opt_in, true);
  const patchOn = calls.filter((call) => call.method === 'PATCH').at(-1);
  assert.deepEqual(patchOn.body, { leaderboard_opt_in: true });
  assert.match(patchOn.path, /id=eq\.profile-owner/);
  assert.match(patchOn.path, new RegExp(`key_hash=eq\\.${keyHash(OWNER_KEY)}`));

  res = await getBoard();
  text = await res.text();
  data = JSON.parse(text);
  assert.equal(res.status, 200);
  assert.deepEqual(data.players.map((row) => row.username).sort(), ['Other_2', 'Owner_1']);
  assert.doesNotMatch(text, /key_hash|profile-owner|profile-other|profile-private|Private_3|leak|secret-key/i);

  const off = await postAccount({ key: OWNER_KEY, action: 'leaderboard', leaderboardOptIn: false });
  assert.equal(off.status, 200);
  assert.equal((await off.json()).account.leaderboardOptIn, false);
  assert.equal(owner().leaderboard_opt_in, false);
  const patchOff = calls.filter((call) => call.method === 'PATCH').at(-1);
  assert.deepEqual(patchOff.body, { leaderboard_opt_in: false });

  res = await getBoard();
  data = await res.json();
  assert.equal(res.status, 200);
  assert.deepEqual(data.players.map((row) => row.username), ['Other_2']);

  const bad = await postAccount({ key: OWNER_KEY, action: 'leaderboard', leaderboardOptIn: 'yes' });
  assert.equal(bad.status, 400);
  assert.equal(owner().leaderboard_opt_in, false);
  for (const call of calls) {
    const recorded = `${call.path} ${JSON.stringify(call.body)}`.toLowerCase();
    assert.equal(recorded.includes('owner-secret-key'), false, 'raw key never reaches Supabase');
  }
});
