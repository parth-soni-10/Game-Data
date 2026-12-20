// Tests for web/functions/api/account.js against an in-memory PostgREST fake.
// Run with: node --test tests/account-api.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { onRequest, validateUsername, fallbackDisplayName, resetAccountLimits } from '../web/functions/api/account.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;
const ID_A = '44254e58-5389-47f9-aed6-76e565df6821';
const ID_B = '4ee7eeaf-bc04-4670-bc41-22a9cd2716e6';
const ID_C = '6d3e6f1e-187d-4d00-85f1-410868cae631';

function normalizeKey(value) {
  return value.normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
}

function keyHash(raw) {
  return crypto.createHash('sha256').update(normalizeKey(raw), 'utf8').digest('hex');
}

const KEY_A = '  Key-One \t';
const KEY_B = 'key-two';
const KEY_C = 'key-three';
const LOCK_MS = 15 * 24 * 60 * 60 * 1000;

let db;
let calls;
let patchRace;

function resetDb() {
  db = {
    profiles: [
      { id: ID_A, name: 'Player', key_hash: keyHash(KEY_A), username: 'Parth_7', username_key: 'parth_7', leaderboard_opt_in: false, username_locked_until: null },
      { id: ID_B, name: 'Player', key_hash: keyHash(KEY_B), username: 'Other_Name', username_key: 'other_name', leaderboard_opt_in: true, username_locked_until: null },
      { id: ID_C, name: 'Player', key_hash: keyHash(KEY_C), username: null, username_key: null, leaderboard_opt_in: false, username_locked_until: null },
    ],
  };
  calls = [];
  patchRace = false;
}

function reply(status, data) {
  if (status === 204) return new Response(null, { status });
  return new Response(data === undefined ? null : JSON.stringify(data), {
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

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const method = (init.method || 'GET').toUpperCase();
  const headers = new Headers(init.headers || {});
  const body = init.body ? JSON.parse(init.body) : null;
  calls.push({ method, path: target.pathname + target.search, body, headers });
  if (headers.get('apikey') !== ENV.SUPABASE_SERVICE_KEY) return reply(401, { message: 'bad key' });
  if (headers.get('authorization') !== `Bearer ${ENV.SUPABASE_SERVICE_KEY}`) {
    return reply(401, { message: 'bad auth' });
  }
  assert.equal(headers.get('accept-profile'), 'gamehours');
  assert.equal(headers.get('content-profile'), 'gamehours');
  assert.equal(target.pathname, '/rest/v1/profiles');
  const params = target.searchParams;
  const select = params.get('select');
  const rows = db.profiles.filter((row) => {
    if (params.has('key_hash') && String(row.key_hash) !== params.get('key_hash').slice(3)) return false;
    if (params.has('username_key') && String(row.username_key) !== params.get('username_key').slice(3)) return false;
    if (params.has('id')) {
      const value = params.get('id');
      if (value.startsWith('neq.') && row.id === value.slice(4)) return false;
      if (value.startsWith('eq.') && row.id !== value.slice(3)) return false;
    }
    return true;
  });
  if (method === 'GET') {
    const limit = Number(params.get('limit'));
    const out = Number.isFinite(limit) && limit > 0 ? rows.slice(0, limit) : rows;
    return reply(200, out.map((row) => project(row, select)));
  }
  if (method === 'PATCH') {
    if (patchRace) {
      patchRace = false;
      return reply(409, { code: '23505', message: 'duplicate key value violates unique constraint' });
    }
    if (body && body.username !== undefined && body.username !== null) {
      const key = String(body.username).trim().toLowerCase();
      if (db.profiles.some((row) => row.id !== rows[0]?.id && row.username_key === key)) {
        return reply(409, { code: '23505', message: 'duplicate key value violates unique constraint' });
      }
    }
    if (body && body.key_hash !== undefined) {
      if (db.profiles.some((row) => row.id !== rows[0]?.id && row.key_hash === body.key_hash)) {
        return reply(409, { code: '23505', message: 'duplicate key value violates unique constraint' });
      }
    }
    const updated = [];
    for (const row of rows) {
      if (body && body.username !== undefined) {
        row.username = body.username;
        row.username_key = body.username === null ? null : String(body.username).trim().toLowerCase();
      }
      if (body && body.leaderboard_opt_in !== undefined) row.leaderboard_opt_in = body.leaderboard_opt_in;
      if (body && body.username_locked_until !== undefined) row.username_locked_until = body.username_locked_until;
      if (body && body.key_hash !== undefined) row.key_hash = body.key_hash;
      updated.push(project(row, select));
    }
    if (headers.get('prefer')?.includes('return=representation')) return reply(200, updated);
    return reply(204, undefined);
  }
  return reply(405, { message: method });
}

function account(body) {
  return onRequest({
    request: new Request('https://gamehours.pages.dev/api/account', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: typeof body === 'string' ? body : JSON.stringify(body),
    }),
    env: ENV,
  });
}

async function bodyOf(res) {
  return res.json();
}

beforeEach(() => {
  resetDb();
  resetAccountLimits();
  globalThis.fetch = fakeFetch;
});

afterEach(() => {
  globalThis.fetch = realFetch;
});

test('account requests are rate limited per client', async () => {
  const send = () => onRequest({
    request: new Request('https://gamehours.pages.dev/api/account', {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'cf-connecting-ip': '203.0.113.81' },
      body: JSON.stringify({ key: '' }),
    }),
    env: ENV,
  });
  for (let i = 0; i < 60; i += 1) assert.equal((await send()).status, 401, `request ${i + 1}`);
  const blocked = await send();
  assert.equal(blocked.status, 429);
  assert.equal((await blocked.json()).error, 'rate_limited');
  assert.ok(Number(blocked.headers.get('retry-after')) >= 1);
});

test('username validation trims, checks the rules and blocks reserved names', () => {
  assert.deepEqual(validateUsername('  Parth_7 '), { username: 'Parth_7' });
  assert.deepEqual(validateUsername('abc'), { username: 'abc' });
  assert.deepEqual(validateUsername('A'.repeat(20)), { username: 'A'.repeat(20) });
  for (const bad of ['ab', 'A'.repeat(21), 'bad name', 'bad-name', 'café', '', null, 42]) {
    assert.deepEqual(validateUsername(bad), { error: 'invalid_username' }, String(bad));
  }
  for (const reserved of ['admin', 'Admin', 'GAMEHOURS', 'root', 'anonymous']) {
    assert.deepEqual(validateUsername(reserved), { error: 'reserved_username' }, reserved);
  }
  assert.equal(fallbackDisplayName(ID_A), 'Player-44254e');
  assert.equal(fallbackDisplayName('ABC'), 'Player-abc');
});

test('get finds the account by the token hash, never returns the key and falls back to a neutral name', async () => {
  const res = await account({ key: KEY_A });
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'no-store');
  const text = await res.text();
  assert.doesNotMatch(text, /key-one|key_hash|Key-One/i);
  const data = JSON.parse(text);
  assert.equal(data.account.username, 'Parth_7');
  assert.equal(data.account.displayName, 'Parth_7');
  assert.equal(data.account.leaderboardOptIn, false, 'leaderboard is off by default');
  assert.equal(JSON.stringify(data).includes(keyHash(KEY_A)), false, 'hash is not returned');

  const plain = await bodyOf(await account({ key: KEY_C }));
  assert.equal(plain.account.username, '');
  assert.equal(plain.account.displayName, `Player-${ID_C.replace(/-/g, '').slice(0, 6)}`);
  assert.equal(plain.account.leaderboardOptIn, false);

  // Desktop clients send only the hash. The same account is found.
  const desktop = await bodyOf(await account({ keyHash: keyHash(KEY_B) }));
  assert.equal(desktop.account.username, 'Other_Name');
  assert.equal(desktop.account.leaderboardOptIn, true);
});

test('bad keys, methods and bodies are rejected', async () => {
  assert.equal((await account({ key: 'not-a-real-key' })).status, 401);
  assert.equal((await account({ keyHash: 'f'.repeat(64) })).status, 401);
  assert.equal((await account({ keyHash: 'not-hex' })).status, 401);
  assert.equal((await account({})).status, 401);
  assert.equal((await account('{bad json')).status, 400);
  assert.equal((await account({ key: KEY_A, action: 'delete-all' })).status, 400);
  const wrongMethod = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/account', { method: 'GET' }),
    env: ENV,
  });
  assert.equal(wrongMethod.status, 405);
  const noEnv = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/account', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ key: KEY_A }),
    }),
    env: {},
  });
  assert.equal(noEnv.status, 503);
});

test('the check lookup is read only, case-insensitive and excludes the account own name', async () => {
  const taken = await bodyOf(await account({ key: KEY_A, action: 'check', username: '  OTHER_name ' }));
  assert.deepEqual(taken, { ok: true, available: false, username: 'OTHER_name' });
  assert.equal(calls.some((call) => call.method === 'PATCH'), false, 'check must not write');
  const lookup = calls.find((call) => call.path.includes('username_key=eq.'));
  assert.ok(lookup, 'lookup queries the generated lower-case key');
  assert.ok(lookup.path.includes('username_key=eq.other_name'));
  assert.ok(lookup.path.includes(`id=neq.${ID_A}`), 'own profile is excluded');

  const own = await bodyOf(await account({ key: KEY_A, action: 'check', username: 'parth_7' }));
  assert.equal(own.available, true, 'own current name, even in another case, is available');
  assert.equal(calls.some((call) => call.method === 'PATCH'), false);

  const free = await bodyOf(await account({ key: KEY_A, action: 'check', username: 'Brand_New' }));
  assert.equal(free.available, true);

  const reserved = await account({ key: KEY_A, action: 'check', username: 'Admin' });
  assert.equal(reserved.status, 400);
  assert.equal((await reserved.json()).error, 'reserved_username');
});

test('saving a taken name returns 409 with a clear message and writes nothing', async () => {
  const res = await account({ key: KEY_A, action: 'username', username: 'other_name' });
  assert.equal(res.status, 409);
  assert.deepEqual(await res.json(), {
    error: 'username_taken',
    message: 'That username is already taken.',
  });
  assert.equal(calls.some((call) => call.method === 'PATCH'), false);
  assert.equal(db.profiles.find((row) => row.id === ID_A).username, 'Parth_7');
});

test('saving an unchanged own name is fine and a successful change frees the old name', async () => {
  const same = await account({ key: KEY_A, action: 'username', username: ' PARTH_7 ' });
  assert.equal(same.status, 200);
  assert.equal((await same.json()).account.username, 'PARTH_7');
  assert.ok(calls.some((call) => call.method === 'PATCH'));
  assert.equal(db.profiles.find((row) => row.id === ID_A).username, 'PARTH_7');

  const changed = await account({ key: KEY_A, action: 'username', username: 'Fresh_Name' });
  assert.equal(changed.status, 200);
  const body = await changed.json();
  assert.equal(body.account.username, 'Fresh_Name');
  assert.equal(body.account.displayName, 'Fresh_Name');
  assert.equal(body.account.leaderboardOptIn, false);
  assert.equal(db.profiles.find((row) => row.id === ID_A).username_key, 'fresh_name');

  // The old name is free now: another account can take it.
  const reuse = await account({ key: KEY_B, action: 'username', username: 'Parth_7' });
  assert.equal(reuse.status, 200);
  assert.equal((await reuse.json()).account.username, 'Parth_7');
  assert.equal(db.profiles.find((row) => row.id === ID_B).username, 'Parth_7');

  // A case-insensitive duplicate of the first account is still blocked.
  // Expire the first account's lock so the uniqueness check is what refuses it.
  db.profiles.find((row) => row.id === ID_A).username_locked_until = new Date(Date.now() - 1000).toISOString();
  const duplicate = await account({ key: KEY_A, action: 'username', username: 'parth_7' });
  assert.equal(duplicate.status, 409);
  assert.equal((await duplicate.json()).error, 'username_taken');
});

test('a saved username locks for 15 days, is enforced on the server and shows the real unlock date', async () => {
  const before = Date.now();
  const first = await account({ key: KEY_C, action: 'username', username: 'Locked_Name' });
  const after = Date.now();
  assert.equal(first.status, 200);
  const body = await first.json();
  assert.equal(body.account.username, 'Locked_Name');
  assert.equal(body.account.usernameLocked, true);
  const until = Date.parse(body.account.usernameLockedUntil);
  assert.ok(until >= before + LOCK_MS, 'lock is at least 15 days from the request start');
  assert.ok(until <= after + LOCK_MS, 'lock is at most 15 days from the request end');
  const row = db.profiles.find((item) => item.id === ID_C);
  assert.equal(row.username_locked_until, body.account.usernameLockedUntil);

  const got = await bodyOf(await account({ key: KEY_C }));
  assert.equal(got.account.usernameLocked, true);
  assert.equal(got.account.usernameLockedUntil, body.account.usernameLockedUntil);

  const patches = calls.filter((call) => call.method === 'PATCH').length;
  const blocked = await account({ key: KEY_C, action: 'username', username: 'New_Name' });
  assert.equal(blocked.status, 423);
  const error = await blocked.json();
  assert.equal(error.error, 'username_locked');
  assert.equal(error.unlockAt, body.account.usernameLockedUntil);
  assert.equal(error.account.usernameLocked, true);
  assert.match(error.message, /locked until/i);
  assert.equal(calls.filter((call) => call.method === 'PATCH').length, patches, 'blocked change writes nothing');
  assert.equal(row.username, 'Locked_Name');

  // Saving the same name in a different case is allowed and keeps the lock.
  const same = await account({ key: KEY_C, action: 'username', username: 'locked_name' });
  assert.equal(same.status, 200);
  const sameBody = await same.json();
  assert.equal(sameBody.account.username, 'locked_name');
  assert.equal(sameBody.account.usernameLocked, true);
  assert.equal(sameBody.account.usernameLockedUntil, body.account.usernameLockedUntil);
});

test('turning the leaderboard off still works while the username is locked', async () => {
  const saved = await bodyOf(await account({ key: KEY_C, action: 'username', username: 'Locked_Off' }));
  const until = saved.account.usernameLockedUntil;

  const on = await account({ key: KEY_C, action: 'leaderboard', leaderboardOptIn: true });
  assert.equal(on.status, 200);
  const onBody = await on.json();
  assert.equal(onBody.account.leaderboardOptIn, true);
  assert.equal(onBody.account.usernameLocked, true);
  assert.equal(onBody.account.usernameLockedUntil, until);

  const off = await account({ keyHash: keyHash(KEY_C), action: 'leaderboard', leaderboardOptIn: false });
  assert.equal(off.status, 200);
  const offBody = await off.json();
  assert.equal(offBody.account.leaderboardOptIn, false);
  assert.equal(offBody.account.usernameLocked, true);
  assert.equal(offBody.account.usernameLockedUntil, until);
  assert.equal(db.profiles.find((row) => row.id === ID_C).leaderboard_opt_in, false);
});

test('the username unlocks after 15 days and the next change starts a new lock', async () => {
  await account({ key: KEY_C, action: 'username', username: 'First_Name' });
  const row = db.profiles.find((item) => item.id === ID_C);
  row.username_locked_until = new Date(Date.now() - 1000).toISOString();

  const unlocked = await bodyOf(await account({ key: KEY_C }));
  assert.equal(unlocked.account.usernameLocked, false);
  assert.equal(unlocked.account.usernameLockedUntil, null);

  const before = Date.now();
  const changed = await account({ key: KEY_C, action: 'username', username: 'Second_Name' });
  const after = Date.now();
  assert.equal(changed.status, 200);
  const body = await changed.json();
  assert.equal(body.account.username, 'Second_Name');
  assert.equal(body.account.usernameLocked, true);
  const until = Date.parse(body.account.usernameLockedUntil);
  assert.ok(until >= before + LOCK_MS);
  assert.ok(until <= after + LOCK_MS);
  assert.equal(row.username, 'Second_Name');
});

test('the unique constraint is the final guard when two saves race', async () => {
  patchRace = true;
  const res = await account({ key: KEY_A, action: 'username', username: 'Race_Name' });
  assert.equal(res.status, 409);
  assert.equal((await res.json()).message, 'That username is already taken.');
  assert.ok(calls.some((call) => call.method === 'PATCH'));
  assert.equal(db.profiles.find((row) => row.id === ID_A).username, 'Parth_7');
});

test('invalid usernames are rejected before any write', async () => {
  for (const bad of ['ab', 'A'.repeat(21), 'bad name', 'bad-name', 'Admin', '  ', undefined]) {
    const res = await account({ key: KEY_A, action: 'username', username: bad });
    assert.equal(res.status, 400, String(bad));
    const data = await res.json();
    assert.ok(['invalid_username', 'reserved_username'].includes(data.error), String(bad));
  }
  assert.equal(calls.some((call) => call.method === 'PATCH'), false);
});

test('the opt-in toggle follows the account and turning it off saves false at once', async () => {
  const on = await account({ key: KEY_A, action: 'leaderboard', leaderboardOptIn: true });
  assert.equal(on.status, 200);
  assert.equal((await on.json()).account.leaderboardOptIn, true);
  assert.equal(db.profiles.find((row) => row.id === ID_A).leaderboard_opt_in, true);
  const patchOn = calls.filter((call) => call.method === 'PATCH').at(-1);
  assert.deepEqual(patchOn.body, { leaderboard_opt_in: true });

  // Desktop hash auth can turn it off. It is stored on the account, so every
  // device sees the same flag.
  const off = await account({ keyHash: keyHash(KEY_A), action: 'leaderboard', leaderboardOptIn: false });
  assert.equal(off.status, 200);
  assert.equal((await off.json()).account.leaderboardOptIn, false);
  assert.equal(db.profiles.find((row) => row.id === ID_A).leaderboard_opt_in, false);
  const patchOff = calls.filter((call) => call.method === 'PATCH').at(-1);
  assert.deepEqual(patchOff.body, { leaderboard_opt_in: false });
  assert.ok(patchOff.path.includes(`id=eq.${ID_A}`));
  assert.ok(patchOff.path.includes(`key_hash=eq.${keyHash(KEY_A)}`));

  const bad = await account({ key: KEY_A, action: 'leaderboard', leaderboardOptIn: 'yes' });
  assert.equal(bad.status, 400);
});

test('rotating a key keeps the profile and history, and the old key stops working', async () => {
  const nextKey = 'fresh-key-after-reset';
  const nextHash = keyHash(nextKey);
  const res = await account({ key: KEY_A, action: 'rotate', newKeyHash: nextHash });
  assert.equal(res.status, 200);
  assert.deepEqual(await res.json(), { ok: true, rotated: true });
  const patch = calls.filter((call) => call.method === 'PATCH').at(-1);
  assert.deepEqual(patch.body, { key_hash: nextHash });
  assert.ok(patch.path.includes(`id=eq.${ID_A}`));
  assert.ok(patch.path.includes(`key_hash=eq.${keyHash(KEY_A)}`));

  const profile = db.profiles.find((row) => row.id === ID_A);
  assert.equal(profile.key_hash, nextHash);
  assert.equal(profile.username, 'Parth_7');
  assert.equal(db.profiles.length, 3, 'no new profile is made');

  assert.equal((await account({ key: KEY_A })).status, 401, 'old key rejected');
  const after = await account({ key: nextKey, action: 'get' });
  assert.equal(after.status, 200);
  assert.equal((await after.json()).account.username, 'Parth_7');
});

test('desktop key rotation sends only hashes, is idempotent and rejects bad new keys', async () => {
  const nextHash = 'c'.repeat(64);
  const res = await account({ keyHash: keyHash(KEY_A), action: 'rotate', newKeyHash: nextHash });
  assert.equal(res.status, 200);
  const body = calls.find((call) => call.method === 'POST')?.body || {};
  assert.equal(JSON.stringify(calls).includes('key-one'), false, 'raw key never leaves');

  // A retry after a lost reply sees the new hash already in place.
  const before = calls.filter((call) => call.method === 'PATCH').length;
  const again = await account({ keyHash: nextHash, action: 'rotate', newKeyHash: nextHash });
  assert.equal(again.status, 400, 'same hash is refused');
  const retryOld = 'd'.repeat(64);
  const retry = await account({ keyHash: retryOld, action: 'rotate', newKeyHash: nextHash });
  assert.equal(retry.status, 200, 'old unknown plus new existing returns ok');
  assert.equal((await retry.json()).rotated, true);
  assert.equal(calls.filter((call) => call.method === 'PATCH').length, before, 'retry writes nothing');

  assert.equal((await account({ keyHash: keyHash(KEY_B), action: 'rotate', newKeyHash: 'not-hex' })).status, 400);
  const same = await account({ keyHash: keyHash(KEY_B), action: 'rotate', newKeyHash: keyHash(KEY_B) });
  assert.equal(same.status, 400);
  assert.equal((await same.json()).error, 'key_unchanged');
  const inUse = await account({ keyHash: keyHash(KEY_B), action: 'rotate', newKeyHash: keyHash(KEY_C) });
  assert.equal(inUse.status, 409);
  assert.equal((await inUse.json()).error, 'key_in_use');
  const missing = await account({ keyHash: 'e'.repeat(64), action: 'rotate', newKeyHash: 'f'.repeat(64) });
  assert.equal(missing.status, 401);
  assert.equal('c'.repeat(64), db.profiles.find((row) => row.id === ID_A).key_hash);
});

test('no Supabase request or reply carries the raw access key', async () => {
  await account({ key: KEY_A });
  await account({ key: KEY_A, action: 'check', username: 'Brand_New' });
  await account({ key: KEY_A, action: 'username', username: 'Brand_New' });
  await account({ key: KEY_A, action: 'leaderboard', leaderboardOptIn: true });
  await account({ key: KEY_A, action: 'rotate', newKeyHash: keyHash('new-key-after-test') });
  for (const call of calls) {
    const text = `${call.path} ${JSON.stringify(call.body)}`.toLowerCase();
    assert.equal(text.includes('key-one'), false, 'raw key must not reach Supabase');
  }
});
