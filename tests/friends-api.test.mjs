// Friends, requests and live presence API tests.
// Run with: node --test tests/friends-api.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { onRequest, resetFriendsLimits } from '../web/functions/api/friends.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;
const ID_A = '11111111-1111-4111-8111-111111111111';
const ID_B = '22222222-2222-4222-8222-222222222222';
const ID_C = '33333333-3333-4333-8333-333333333333';
const KEY_A = 'key-a';
const KEY_B = 'key-b';
const KEY_C = 'key-c';
const hash = (key) => crypto.createHash('sha256').update(key, 'utf8').digest('hex');

let calls;
let db;

function reply(data, status = 200) {
  return new Response(JSON.stringify(data), { status, headers: { 'content-type': 'application/json' } });
}

function resetDb() {
  db = {
    profiles: [
      { id: ID_A, name: 'A', key_hash: hash(KEY_A), username: 'Alice_1', username_key: 'alice_1', leaderboard_opt_in: true },
      { id: ID_B, name: 'B', key_hash: hash(KEY_B), username: 'Bob_2', username_key: 'bob_2', leaderboard_opt_in: true },
      { id: ID_C, name: 'C', key_hash: hash(KEY_C), username: 'Cara_3', username_key: 'cara_3', leaderboard_opt_in: false },
    ],
    friendships: [],
    presence: [],
  };
  calls = [];
}

function eq(value, raw) {
  return String(value) === decodeURIComponent(String(raw || ''));
}

function pairIds(filter) {
  const pairs = [...String(filter).matchAll(/requester_id\.eq\.([^,)]+),addressee_id\.eq\.([^,)]+)/g)];
  return pairs.map((m) => [decodeURIComponent(m[1]), decodeURIComponent(m[2])]);
}

function matchesFriendship(row, params) {
  if (params.has('requester_id') && !eq(row.requester_id, params.get('requester_id').slice(3))) return false;
  if (params.has('addressee_id') && !eq(row.addressee_id, params.get('addressee_id').slice(3))) return false;
  if (params.has('status') && !eq(row.status, params.get('status').slice(3))) return false;
  if (params.has('or')) {
    const filter = params.get('or');
    if (filter.startsWith('(and(')) {
      const pairs = pairIds(filter);
      return pairs.some(([a, b]) => eq(row.requester_id, a) && eq(row.addressee_id, b));
    }
    const parts = [...filter.matchAll(/(requester_id|addressee_id)\.eq\.([^,)]+)/g)];
    if (parts.length > 0) {
      return parts.some((m) => eq(row[m[1]], decodeURIComponent(m[2])));
    }
  }
  return true;
}

function matchesPresence(row, params) {
  if (params.has('profile_id')) {
    const raw = params.get('profile_id');
    if (raw.startsWith('in.(')) {
      const ids = raw.slice(4, -1).split(',').map((id) => decodeURIComponent(id));
      return ids.includes(String(row.profile_id));
    }
    return eq(row.profile_id, raw.slice(3));
  }
  return true;
}

function matchesProfile(row, params) {
  if (params.has('key_hash') && row.key_hash !== params.get('key_hash').slice(3)) return false;
  if (params.has('id')) {
    const raw = params.get('id');
    if (raw.startsWith('in.(')) {
      const ids = raw.slice(4, -1).split(',').map((id) => decodeURIComponent(id));
      if (!ids.includes(String(row.id))) return false;
    } else if (!eq(row.id, raw.slice(3))) {
      return false;
    }
  }
  if (params.has('username_key') && row.username_key !== params.get('username_key').slice(3)) return false;
  if (params.has('leaderboard_opt_in') && row.leaderboard_opt_in !== (params.get('leaderboard_opt_in').slice(3) === 'true')) return false;
  return true;
}

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const method = (init.method || 'GET').toUpperCase();
  const body = init.body ? JSON.parse(init.body) : null;
  if (target.pathname === '/realtime/v1/api/broadcast') {
    calls.push({ method, table: 'broadcast', body });
    return new Response(null, { status: 202 });
  }
  assert.equal(target.pathname.startsWith('/rest/v1/'), true, target.pathname);
  const table = target.pathname.replace('/rest/v1/', '');
  const params = target.searchParams;
  calls.push({ method, table, query: target.search, body });
  const rows = db[table];
  if (!rows) return reply({ message: 'missing table' }, 404);

  if (table === 'profiles') {
    const match = rows.filter((row) => matchesProfile(row, params));
    if (method === 'GET') return reply(match.slice(0, Number(params.get('limit') || 1000)));
    return reply({}, 405);
  }
  if (table === 'friendships') {
    if (method === 'GET') {
      const match = rows.filter((row) => matchesFriendship(row, params));
      return reply(match.slice(0, Number(params.get('limit') || 1000)));
    }
    if (method === 'POST') {
      const duplicate = rows.some((row) => (
        (eq(row.requester_id, body.requester_id) && eq(row.addressee_id, body.addressee_id))
        || (eq(row.requester_id, body.addressee_id) && eq(row.addressee_id, body.requester_id))
      ));
      if (duplicate) return reply({ message: 'duplicate' }, 409);
      const row = { id: crypto.randomUUID(), inserted: true, responded_at: null, created_at: new Date().toISOString(), ...body };
      rows.push(row);
      return reply([row]);
    }
    const match = rows.filter((row) => matchesFriendship(row, params));
    if (method === 'PATCH') {
      for (const row of match) Object.assign(row, body);
      return reply(match);
    }
    if (method === 'DELETE') {
      db[table] = rows.filter((row) => !match.includes(row));
      return reply(match);
    }
  }
  if (table === 'presence') {
    if (method === 'GET') {
      const match = rows.filter((row) => matchesPresence(row, params));
      return reply(match);
    }
    if (method === 'POST') {
      const index = rows.findIndex((row) => row.profile_id === body.profile_id);
      if (index >= 0) rows[index] = { ...rows[index], ...body };
      else rows.push({ ...body });
      return new Response(null, { status: 201 });
    }
    if (method === 'DELETE') {
      const match = rows.filter((row) => matchesPresence(row, params));
      db[table] = rows.filter((row) => !match.includes(row));
      return reply(match);
    }
  }
  return reply({}, 405);
}

function post(payload) {
  return onRequest({
    request: new Request('https://gamehours.pages.dev/api/friends', {
      method: 'POST', headers: { 'content-type': 'application/json' },
      body: JSON.stringify(payload),
    }),
    env: ENV,
  });
}

const list = (key = KEY_A) => post({ key, action: 'list' });

beforeEach(() => { resetFriendsLimits(); resetDb(); globalThis.fetch = fakeFetch; });
afterEach(() => { globalThis.fetch = realFetch; });

test('a private account gets an empty friends list and no presence is stored', async () => {
  db.presence.push({ profile_id: ID_C, game: 'Hades II', started_at: new Date().toISOString(), updated_at: new Date().toISOString() });
  const res = await list(KEY_C);
  assert.equal(res.status, 200);
  const data = await res.json();
  assert.equal(data.account.public, false);
  assert.deepEqual(data.friends, []);
  assert.deepEqual(data.incoming, []);
  assert.deepEqual(data.outgoing, []);
  assert.equal(data.you.online, false);

  const presence = await post({ key: KEY_C, action: 'presence', game: 'Hades II' });
  assert.equal(presence.status, 200);
  assert.equal((await presence.json()).hidden, true);
  assert.equal(db.presence.length, 1, 'private presence is not written');

  const add = await post({ key: KEY_A, action: 'add', username: 'Cara_3' });
  assert.equal(add.status, 404);
  assert.equal((await add.json()).error, 'player_not_found', 'private users cannot be found by username');
});

test('add by username creates a request, accept turns it into a friendship, remove clears it', async () => {
  const add = await post({ key: KEY_A, action: 'add', username: 'bob_2' });
  assert.equal(add.status, 200);
  const added = await add.json();
  assert.equal(added.status, 'pending');
  assert.equal(db.friendships.length, 1);
  assert.equal(db.friendships[0].status, 'pending');
  assert.equal(db.friendships[0].requester_id, ID_A);
  assert.equal(db.friendships[0].addressee_id, ID_B);
  assert.equal(calls.some((c) => c.table === 'broadcast'), true, 'a request broadcasts a data-free change');

  const reverse = await post({ key: KEY_B, action: 'add', username: 'Alice_1' });
  assert.equal(reverse.status, 409);
  assert.equal((await reverse.json()).error, 'incoming_request');

  const duplicate = await post({ key: KEY_A, action: 'add', username: 'Bob_2' });
  assert.equal(duplicate.status, 409);
  assert.equal((await duplicate.json()).error, 'request_pending');

  const wrongAccept = await post({ key: KEY_A, action: 'accept', id: ID_B });
  assert.equal(wrongAccept.status, 404, 'only the addressee can accept');

  const bobBefore = await (await list(KEY_B)).json();
  assert.deepEqual(bobBefore.incoming.map((p) => p.displayName), ['Alice_1']);
  assert.deepEqual(bobBefore.friends, []);

  const accept = await post({ key: KEY_B, action: 'accept', id: ID_A });
  assert.equal(accept.status, 200);
  assert.equal((await accept.json()).friend.displayName, 'Alice_1');
  assert.equal(db.friendships[0].status, 'accepted');

  const alice = await (await list(KEY_A)).json();
  assert.equal(alice.friends.length, 1);
  assert.equal(alice.friends[0].displayName, 'Bob_2');
  assert.equal(alice.friends[0].online, false);
  assert.equal(alice.incoming.length, 0);
  assert.equal(alice.outgoing.length, 0);

  const remove = await post({ key: KEY_A, action: 'remove', id: ID_B });
  assert.equal(remove.status, 200);
  assert.equal(db.friendships.length, 0);
  const after = await (await list(KEY_B)).json();
  assert.equal(after.friends.length, 0);
});

test('presence shows the current game only to accepted friends and expires when stale', async () => {
  db.friendships.push({ id: crypto.randomUUID(), requester_id: ID_A, addressee_id: ID_B, status: 'accepted', created_at: new Date().toISOString() });

  const hidden = await post({ key: KEY_B, action: 'presence', game: 'Hades II' });
  assert.equal(hidden.status, 200);
  const first = db.presence.find((row) => row.profile_id === ID_B);
  assert.equal(first.game, 'Hades II');
  const started = first.started_at;
  assert.ok(Date.parse(first.updated_at) > 0);

  const alice = await (await list(KEY_A)).json();
  assert.equal(alice.friends.length, 1);
  assert.equal(alice.friends[0].online, true);
  assert.equal(alice.friends[0].game, 'Hades II');
  assert.equal(alice.friends[0].id, ID_B);

  const bob = await (await list(KEY_B)).json();
  assert.equal(bob.you.online, true);
  assert.equal(bob.you.game, 'Hades II');

  // A second heartbeat for the same game keeps the original start time.
  await new Promise((resolve) => setTimeout(resolve, 5));
  await post({ keyHash: hash(KEY_B), action: 'presence', game: 'Hades II' });
  assert.equal(db.presence.find((row) => row.profile_id === ID_B).started_at, started);

  // A game change starts a new presence interval.
  await post({ keyHash: hash(KEY_B), action: 'presence', game: 'Elden Ring' });
  assert.notEqual(db.presence.find((row) => row.profile_id === ID_B).started_at, started);

  // Stale presence is offline even before the row is deleted.
  db.presence.find((row) => row.profile_id === ID_B).updated_at = new Date(Date.now() - 60000).toISOString();
  const stale = await (await list(KEY_A)).json();
  assert.equal(stale.friends[0].online, false);
  assert.equal(stale.friends[0].game, '');

  // A null game removes the row and broadcasts the change.
  await post({ keyHash: hash(KEY_B), action: 'presence', game: null });
  assert.equal(db.presence.length, 0);

  // A friend who turns private disappears from the list.
  db.profiles.find((row) => row.id === ID_B).leaderboard_opt_in = false;
  const hiddenAgain = await (await list(KEY_A)).json();
  assert.equal(hiddenAgain.friends.length, 0);
});

test('presence is not sent by local-only clients and bad requests are rejected', async () => {
  const wrongMethod = await onRequest({ request: new Request('https://gamehours.pages.dev/api/friends'), env: ENV });
  assert.equal(wrongMethod.status, 405);
  const noEnv = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/friends', {
      method: 'POST', body: '{}',
    }),
    env: {},
  });
  assert.equal(noEnv.status, 503);
  const noKey = await post({ action: 'list' });
  assert.equal(noKey.status, 401);
  const badAction = await post({ key: KEY_A, action: 'delete-all' });
  assert.equal(badAction.status, 400);
  const badBody = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/friends', {
      method: 'POST', headers: { 'content-type': 'application/json' }, body: 'not json',
    }),
    env: ENV,
  });
  assert.equal(badBody.status, 400);

  const addSelf = await post({ key: KEY_A, action: 'add', username: 'Alice_1' });
  assert.equal(addSelf.status, 400);
  assert.equal((await addSelf.json()).error, 'cannot_add_self');
  const badName = await post({ key: KEY_A, action: 'add', username: 'x' });
  assert.equal(badName.status, 400);

  const res = await list();
  const text = await res.text();
  assert.doesNotMatch(text, /key_hash|key-a/i, 'the reply never carries the key or its hash');
  assert.doesNotMatch(JSON.stringify(calls.filter((c) => c.table !== 'broadcast')), /key-a/, 'no request carries the raw key');
});
