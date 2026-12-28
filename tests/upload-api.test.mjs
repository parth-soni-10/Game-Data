// Tests for web/functions/api/upload.js against an in-memory PostgREST fake.
// Run with: node --test tests/upload-api.test.mjs
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import crypto from 'node:crypto';
import { onRequest, resetUploadLimits } from '../web/functions/api/upload.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;

function sha256(text) {
  return crypto.createHash('sha256').update(text, 'utf8').digest('hex');
}

// Normalise the same way as summary.js and the desktop app.
function keyHash(raw) {
  const key = raw.normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
  return sha256(key);
}

let db;
let calls;
let failTable;

function resetDb() {
  db = { profiles: [], devices: [], games: [], sessions: [], ignored_apps: [], game_details: [], downloads: [] };
  calls = [];
  failTable = null;
}

function columnFilter(params) {
  const filters = [];
  for (const [key, value] of params.entries()) {
    if (['select', 'limit', 'order', 'on_conflict', 'offset'].includes(key)) continue;
    if (value.startsWith('eq.')) {
      filters.push((row) => String(row[key] ?? '') === value.slice(3));
    } else if (value.startsWith('neq.')) {
      filters.push((row) => String(row[key] ?? '') !== value.slice(4));
    } else if (value.startsWith('in.(') && value.endsWith(')')) {
      const list = value.slice(4, -1).split(',');
      filters.push((row) => list.includes(String(row[key] ?? '')));
    } else if (value.startsWith('not.in.(') && value.endsWith(')')) {
      const list = value.slice(8, -1).split(',');
      filters.push((row) => !list.includes(String(row[key] ?? '')));
    }
  }
  return filters;
}

function project(rows, params, headers) {
  const select = params.get('select');
  let out = rows;
  if (select && select !== '*') {
    const cols = select.split(',').map((col) => col.trim());
    out = out.map((row) => {
      const picked = {};
      for (const col of cols) picked[col] = row[col] ?? null;
      return picked;
    });
  }
  const range = headers.get('range');
  if (range) {
    const [from, to] = range.split('-').map(Number);
    out = out.slice(from, to + 1);
  } else {
    const limit = Number(params.get('limit'));
    if (Number.isFinite(limit) && limit > 0) out = out.slice(0, limit);
  }
  return out;
}

function reply(status, data) {
  if (status === 204) return new Response(null, { status });
  return new Response(data === undefined ? null : JSON.stringify(data), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

const DEFAULTS = {
  profiles: () => ({ id: crypto.randomUUID(), created_at: new Date().toISOString() }),
  devices: () => ({ id: crypto.randomUUID(), created_at: new Date().toISOString() }),
  games: () => ({ id: crypto.randomUUID() }),
  sessions: () => ({ created_at: new Date().toISOString() }),
};

const UNIQUE = {
  profiles: [['key_hash']],
  devices: [['id']],
  games: [['id'], ['profile_id', 'name']],
  sessions: [['id']],
  ignored_apps: [['profile_id', 'rule_key']],
  game_details: [['profile_id', 'game_id']],
};

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const headers = new Headers(init.headers || {});
  calls.push({ method: (init.method || 'GET').toUpperCase(), path: target.pathname + target.search });
  if (headers.get('apikey') !== ENV.SUPABASE_SERVICE_KEY) return reply(401, { message: 'bad key' });
  if (headers.get('authorization') !== `Bearer ${ENV.SUPABASE_SERVICE_KEY}`) {
    return reply(401, { message: 'bad auth' });
  }
  assert.equal(headers.get('accept-profile'), 'gamehours');
  assert.equal(headers.get('content-profile'), 'gamehours');
  assert.ok(target.pathname.startsWith('/rest/v1/'));
  const table = target.pathname.slice('/rest/v1/'.length);
  assert.ok(table in db, `unexpected table ${table}`);
  if (failTable === table) return reply(500, { message: 'boom' });

  const method = (init.method || 'GET').toUpperCase();
  const params = target.searchParams;
  const filters = columnFilter(params);
  const rows = db[table];
  const matching = (row) => filters.every((check) => check(row));
  const prefer = headers.get('prefer') || '';
  const onConflict = params.get('on_conflict');
  const ignore = prefer.includes('resolution=ignore-duplicates');
  const merge = prefer.includes('resolution=merge-duplicates');
  const wantsRows = prefer.includes('return=representation');

  if (method === 'GET') {
    const list = rows.filter(matching);
    if (table === 'games' && params.get('order') === 'id.asc') {
      list.sort((a, b) => String(a.id).localeCompare(String(b.id)));
    }
    return reply(200, project(list, params, headers));
  }

  if (method === 'POST') {
    const body = init.body ? JSON.parse(init.body) : [];
    const incoming = Array.isArray(body) ? body : [body];
    const conflictCols = onConflict ? onConflict.split(',').map((col) => col.trim()) : null;
    // Real Postgres refuses a batch that touches the same row twice.
    if (merge && incoming.length > 1) {
      const ids = incoming.map((row) => row.id).filter(Boolean);
      if (new Set(ids).size !== ids.length) return reply(500, { message: 'duplicate row in batch' });
    }
    const affected = [];
    for (const raw of incoming) {
      const row = { ...raw };
      for (const [key, defaults] of Object.entries(DEFAULTS)) {
        if (key !== table) continue;
        for (const [col, value] of Object.entries(defaults())) {
          if (row[col] === undefined) row[col] = value;
        }
      }
      const sets = (conflictCols ? [conflictCols] : []).concat(UNIQUE[table] || []);
      const existing = rows.find((item) => sets.some((cols) => cols.every((col) => item[col] === row[col])));
      if (existing) {
        if (ignore) continue;
        if (merge) {
          for (const [col, value] of Object.entries(row)) {
            // A conflict target keeps the stored row id and unique values.
            if (colsMatch(conflictCols, existing, row) && col === 'id' && existing.id !== row.id) continue;
            existing[col] = value;
          }
          affected.push(existing);
          continue;
        }
        return reply(409, { code: '23505', message: `duplicate ${table}` });
      }
      rows.push(row);
      affected.push(row);
    }
    return reply(201, wantsRows ? affected : null);
  }

  if (method === 'PATCH') {
    const body = init.body ? JSON.parse(init.body) : {};
    const updated = [];
    for (const row of rows) {
      if (!matching(row)) continue;
      Object.assign(row, body);
      updated.push(row);
    }
    return reply(wantsRows ? 200 : 204, wantsRows ? updated : undefined);
  }

  if (method === 'DELETE') {
    const keep = rows.filter((row) => !matching(row));
    db[table] = keep;
    return reply(wantsRows ? 200 : 204, wantsRows ? [] : undefined);
  }

  return reply(405, { message: `method ${method}` });
}

function colsMatch(cols, existing, row) {
  return Boolean(cols && cols.every((col) => existing[col] === row[col]));
}

function upload(body) {
  return onRequest({
    request: new Request('https://gamehours.pages.dev/api/upload', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(body),
    }),
    env: ENV,
  });
}

const DEVICE_A = '11111111-1111-4111-8111-111111111111';
const DEVICE_B = '22222222-2222-4222-8222-222222222222';

// A session that belongs to another account, with its own time and game.
function otherOwnSession() {
  return {
    id: 'other-local-session',
    game: 'Celeste',
    source: 'Steam',
    startedAt: '2026-12-20T09:00:00Z',
    endedAt: '2026-12-20T10:00:00Z',
    seconds: 3600,
  };
}

function payloadFor(key, overrides = {}) {
  return {
    keyHash: keyHash(key),
    device: { id: DEVICE_A, name: 'Parth-PC' },
    games: [{ name: 'Hollow Knight', source: 'Steam' }],
    sessions: [
      {
        id: '3f0c8a5e9b2d4c7fa1e6d5c4b3a29180',
        game: 'Hollow Knight',
        source: 'Steam',
        startedAt: '2026-12-15T10:00:00Z',
        endedAt: '2026-12-15T11:00:00Z',
        seconds: 3600,
      },
    ],
    deletedSessions: [],
    ...overrides,
  };
}

beforeEach(() => {
  resetDb();
  resetUploadLimits();
  globalThis.fetch = fakeFetch;
});

afterEach(() => {
  globalThis.fetch = realFetch;
});

test('dailyGoalMinutes is saved on the profile, clamped, and kept when an older client omits it', async () => {
  const rawKey = 'goal-otter-42';
  const first = await upload(payloadFor(rawKey, { dailyGoalMinutes: 95 }));
  assert.equal(first.status, 200);
  assert.equal(db.profiles[0].daily_goal_minutes, 95);

  const acrossAppRestart = await upload(payloadFor(rawKey));
  assert.equal(acrossAppRestart.status, 200);
  assert.equal(db.profiles[0].daily_goal_minutes, 95, 'omitted key keeps the saved goal');

  const changed = await upload(payloadFor(rawKey, { dailyGoalMinutes: 30 }));
  assert.equal(changed.status, 200);
  assert.equal(db.profiles[0].daily_goal_minutes, 30);

  const clamped = await upload(payloadFor(rawKey, { dailyGoalMinutes: 4000 }));
  assert.equal(clamped.status, 200);
  assert.equal(db.profiles[0].daily_goal_minutes, 1440);

  const off = await upload(payloadFor(rawKey, { dailyGoalMinutes: 0 }));
  assert.equal(off.status, 200);
  assert.equal(db.profiles[0].daily_goal_minutes, 0);
});

test('first upload makes one profile and stores only the key hash', async () => {
  const rawKey = '  Lime   Otter-42 ';
  const res = await upload(payloadFor(rawKey));
  assert.equal(res.status, 200);
  const body = await res.json();
  assert.equal(body.ok, true);
  assert.equal(body.deviceId, DEVICE_A);
  assert.equal(body.sessions, 1);
  assert.equal(body.deleted, 0);

  assert.equal(db.profiles.length, 1);
  const profile = db.profiles[0];
  assert.equal(profile.key_hash, keyHash(rawKey));
  assert.equal(profile.key_hash.length, 64);
  assert.equal(db.profiles[0].name, 'Player');

  const dump = JSON.stringify(db);
  assert.ok(!dump.includes('lime otter-42'), 'raw key must never be stored');
  assert.ok(!dump.includes('Lime   Otter-42'), 'raw key must never be stored');

  assert.equal(db.devices.length, 1);
  assert.equal(db.devices[0].id, DEVICE_A);
  assert.equal(db.devices[0].profile_id, profile.id);
  assert.equal(db.devices[0].name, 'Parth-PC');
  assert.ok(db.devices[0].last_seen);

  assert.equal(db.games.length, 1);
  assert.equal(db.games[0].profile_id, profile.id);
  assert.equal(db.games[0].name, 'Hollow Knight');
  assert.equal(db.games[0].source, 'Steam');

  assert.equal(db.sessions.length, 1);
  const session = db.sessions[0];
  assert.equal(session.profile_id, profile.id);
  assert.equal(session.device_id, DEVICE_A);
  assert.equal(session.game_id, db.games[0].id);
  assert.equal(session.started_at, '2026-12-15T10:00:00.000Z');
  assert.equal(session.ended_at, '2026-12-15T11:00:00.000Z');
  assert.equal(session.seconds, 3600);
  // The stored id is a UUID made from the profile id and the local id.
  assert.match(session.id, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  assert.notEqual(session.id, '3f0c8a5e-9b2d-4c7f-a1e6-d5c4b3a29180');
  assert.ok(!calls.some((call) => call.path.includes('downloads')), 'downloads counter is separate');
});

test('sending the same session twice lands once and an edit updates that row', async () => {
  const key = 'lime-otter-42';
  const first = await upload(payloadFor(key));
  assert.equal(first.status, 200);
  const sessionId = db.sessions[0].id;

  const second = await upload(payloadFor(key));
  assert.equal(second.status, 200);
  assert.equal((await second.json()).deviceId, DEVICE_A);
  assert.equal(db.sessions.length, 1);
  assert.equal(db.sessions[0].id, sessionId);
  assert.equal(db.profiles.length, 1);
  assert.equal(db.devices.length, 1);
  assert.equal(db.games.length, 1);

  const edited = payloadFor(key);
  edited.sessions[0].seconds = 3700;
  edited.sessions[0].endedAt = '2026-12-15T11:01:40Z';
  const third = await upload(edited);
  assert.equal(third.status, 200);
  assert.equal(db.sessions.length, 1, 'upsert must not add a second row');
  assert.equal(db.sessions[0].seconds, 3700);
  assert.equal(db.sessions[0].ended_at, '2026-12-15T11:01:40.000Z');
});

test('the same session twice in one payload does not fail the batch', async () => {
  const key = 'lime-otter-42';
  const body = payloadFor(key);
  body.sessions.push({ ...body.sessions[0], seconds: 1800 });
  const res = await upload(body);
  assert.equal(res.status, 200);
  assert.equal((await res.json()).sessions, 1);
  assert.equal(db.sessions.length, 1);
  assert.equal(db.sessions[0].seconds, 1800);
});

test('a local id maps to the same UUID on every send', async () => {
  const key = 'lime-otter-42';
  const body = payloadFor(key);
  assert.equal((await upload(body)).status, 200);
  const firstId = db.sessions[0].id;
  assert.equal((await upload(body)).status, 200);
  assert.equal(db.sessions.length, 1);
  assert.equal(db.sessions[0].id, firstId);
});

test('a local id that is not a UUID still maps to a stable UUID', async () => {
  const key = 'lime-otter-42';
  const body = payloadFor(key, {
    sessions: [
      {
        id: 'legacy-session-7',
        game: 'Hollow Knight',
        source: 'Steam',
        startedAt: '2026-12-15T10:00:00Z',
        endedAt: '2026-12-15T11:00:00Z',
        seconds: 3600,
      },
    ],
  });
  assert.equal((await upload(body)).status, 200);
  const firstId = db.sessions[0].id;
  assert.match(firstId, /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/);
  assert.notEqual(firstId, 'legacy-session-7');
  assert.equal((await upload(body)).status, 200);
  assert.equal(db.sessions.length, 1);
  assert.equal(db.sessions[0].id, firstId);
});

test('another key gets its own profile and every row carries that profile id', async () => {
  await upload(payloadFor('lime-otter-42'));
  const other = payloadFor('other-key-9', {
    device: { id: DEVICE_B, name: 'Laptop Two' },
    games: [{ name: 'Celeste', source: 'Steam' }],
    sessions: [otherOwnSession()],
  });
  const res = await upload(other);
  assert.equal(res.status, 200);
  assert.equal((await res.json()).deviceId, DEVICE_B);

  assert.equal(db.profiles.length, 2);
  const first = db.profiles.find((p) => p.key_hash === keyHash('lime-otter-42'));
  const second = db.profiles.find((p) => p.key_hash === keyHash('other-key-9'));
  assert.ok(first.id !== second.id);

  for (const table of ['devices', 'games', 'sessions']) {
    for (const row of db[table]) {
      if (table === 'devices' && row.id === DEVICE_B) assert.equal(row.profile_id, second.id);
      if (table === 'sessions' && row.device_id === DEVICE_B) assert.equal(row.profile_id, second.id);
    }
  }
  assert.equal(db.games.length, 2, 'each profile has its own game row');
  assert.equal(db.sessions.length, 2);
  assert.ok(db.sessions.some((row) => row.profile_id === first.id));
  assert.ok(db.sessions.some((row) => row.profile_id === second.id));
});

test('a device id owned by another profile is not taken over', async () => {
  await upload(payloadFor('lime-otter-42'));
  const owner = db.devices[0].profile_id;
  const other = payloadFor('other-key-9', {
    device: { id: DEVICE_A, name: 'Laptop Two' },
    sessions: [otherOwnSession()],
  });
  const res = await upload(other);
  assert.equal(res.status, 200);
  const body = await res.json();
  assert.notEqual(body.deviceId, DEVICE_A, 'a fresh device id is made instead');
  assert.equal(db.devices.length, 2);
  const original = db.devices.find((row) => row.id === DEVICE_A);
  assert.equal(original.profile_id, owner);
  assert.equal(original.name, 'Parth-PC');
  const otherProfile = db.profiles.find((p) => p.key_hash === keyHash('other-key-9'));
  const second = db.devices.find((row) => row.id === body.deviceId);
  assert.equal(second.profile_id, otherProfile.id);
  const session = db.sessions.find((row) => row.profile_id === otherProfile.id);
  assert.equal(session.device_id, body.deviceId);
});

test('deleted sessions are removed only from their own profile', async () => {
  const mine = payloadFor('lime-otter-42');
  await upload(mine);
  const theirs = payloadFor('other-key-9', {
    device: { id: DEVICE_B, name: 'Laptop Two' },
    sessions: [otherOwnSession()],
  });
  await upload(theirs);
  assert.equal(db.sessions.length, 2);

  const remove = { ...payloadFor('lime-otter-42'), sessions: [], games: [], deletedSessions: [mine.sessions[0].id] };
  const res = await upload(remove);
  assert.equal(res.status, 200);
  assert.equal((await res.json()).deleted, 1);
  assert.equal(db.sessions.length, 1);
  assert.equal(db.sessions[0].device_id, DEVICE_B);
});

test('full sync removes stale rows for this device only and leaves partial uploads alone', async () => {
  const key = 'lime-otter-42';
  const base = payloadFor(key).sessions[0];
  const second = { ...base, id: 'second-local-session', game: 'Celeste', startedAt: '2026-12-16T10:00:00Z', endedAt: '2026-12-16T11:00:00Z', seconds: 3600 };
  const otherDevice = { ...base, id: 'other-device-session', game: 'Hades II', startedAt: '2026-12-17T10:00:00Z', endedAt: '2026-12-17T11:00:00Z', seconds: 3600 };
  await upload(payloadFor(key, { sessions: [base, second] }));
  await upload(payloadFor(key, {
    device: { id: DEVICE_B, name: 'Laptop Two' },
    sessions: [otherDevice],
  }));
  assert.equal(db.sessions.length, 3);

  // A partial upload that omits a local session keeps the server row.
  await upload(payloadFor(key, { sessions: [base] }));
  assert.equal(db.sessions.length, 3);

  const full = await upload(payloadFor(key, {
    sessions: [base],
    fullSync: true,
    keepSessionIds: [base.id],
  }));
  const body = await full.json();
  assert.equal(full.status, 200);
  assert.equal(body.pruned, 1);
  assert.equal(db.sessions.length, 2);
  const remaining = db.sessions.map((row) => row.game_id);
  assert.ok(remaining.includes(db.games.find((game) => game.name === 'Hollow Knight').id));
  assert.ok(remaining.includes(db.games.find((game) => game.name === 'Hades II').id));
  assert.equal(db.games.some((game) => game.name === 'Celeste'), true, 'game row stays for other history');
});

test('games named only by a session are still added', async () => {
  const body = payloadFor('lime-otter-42', { games: [] });
  const res = await upload(body);
  assert.equal(res.status, 200);
  assert.equal(db.games.length, 1);
  assert.equal(db.games[0].name, 'Hollow Knight');
  assert.equal(db.sessions[0].game_id, db.games[0].id);
});

test('session entries and game posters are stored, retired extra fields are ignored and an older payload keeps them', async () => {
  const key = 'lime-otter-42';
  const retiredKey = ['mo', 'ods'].join('');
  const rich = payloadFor(key, {
    games: [
      {
        name: 'Hollow Knight',
        source: 'Steam',
        posterUrl: 'https://images.igdb.com/igdb/image/upload/t_cover_big_2x/a.jpg',
        artworkUrl: 'https://images.igdb.com/igdb/image/upload/t_1080p/b.jpg',
        igdbId: 1029,
      },
    ],
    sessions: [
      {
        ...payloadFor(key).sessions[0],
        rating: 5,
        [retiredKey]: ['cozy', 'funny'],
        finished: true,
      },
    ],
  });
  assert.equal((await upload(rich)).status, 200);
  assert.equal(db.games[0].poster_url, rich.games[0].posterUrl);
  assert.equal(db.games[0].artwork_url, rich.games[0].artworkUrl);
  assert.equal(db.games[0].igdb_id, 1029);
  assert.equal(db.sessions[0].rating, 5);
  assert.equal(Object.hasOwn(db.sessions[0], retiredKey), false);
  assert.equal(db.sessions[0].finished, true);

  // An older app sends neither poster keys nor entry keys: both stay saved.
  assert.equal((await upload(payloadFor(key))).status, 200);
  assert.equal(db.games[0].poster_url, rich.games[0].posterUrl);
  assert.equal(db.games[0].igdb_id, 1029);
  assert.equal(db.sessions[0].rating, 5);
  assert.equal(Object.hasOwn(db.sessions[0], retiredKey), false);
  assert.equal(db.sessions[0].finished, true);

  // A newer app sends explicit empty values to clear an entry.
  const cleared = payloadFor(key);
  cleared.sessions[0].rating = null;
  cleared.sessions[0].finished = false;
  assert.equal((await upload(cleared)).status, 200);
  assert.equal(db.sessions[0].rating, null);
  assert.equal(db.sessions[0].finished, false);
  assert.equal(db.games[0].igdb_id, 1029, 'omitted poster keys keep the stored poster');
});

test('the cover app id and poster URL the app resolved are stored per game', async () => {
  const key = 'lime-otter-42';
  const etsPoster = 'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_600x900.jpg';
  const payload = payloadFor(key, {
    sessions: [],
    games: [
      { name: 'Euro Truck Simulator 2 Latest', source: 'Steam', posterUrl: etsPoster, steamAppId: 227300 },
      { name: 'Hades II', source: 'Steam', steamAppId: '1145350' },
      { name: 'GameHours 2.7.0 Test', source: 'Other' },
    ],
  });
  assert.equal((await upload(payload)).status, 200);
  const row = (name) => db.games.find((game) => game.name === name);
  assert.equal(row('Euro Truck Simulator 2 Latest').poster_url, etsPoster);
  assert.equal(row('Euro Truck Simulator 2 Latest').igdb_id, 227300);
  assert.equal(row('Hades II').igdb_id, 1145350);
  assert.equal(row('Hades II').poster_url ?? null, null);
  assert.equal(row('GameHours 2.7.0 Test').igdb_id ?? null, null);
  assert.equal(row('GameHours 2.7.0 Test').poster_url ?? null, null);

  // An older app sends no cover keys: the stored cover and app id stay.
  assert.equal((await upload(payloadFor(key, { sessions: [] }))).status, 200);
  assert.equal(row('Euro Truck Simulator 2 Latest').poster_url, etsPoster);
  assert.equal(row('Euro Truck Simulator 2 Latest').igdb_id, 227300);

  // A manual IGDB choice keeps its id even when a Steam id also arrives.
  const manual = payloadFor(key, {
    sessions: [],
    games: [{
      name: 'Hollow Knight',
      source: 'Steam',
      posterUrl: 'https://images.igdb.com/a.jpg',
      igdbId: 1029,
      steamAppId: 367520,
    }],
  });
  assert.equal((await upload(manual)).status, 200);
  assert.equal(row('Hollow Knight').igdb_id, 1029);

  // An invalid Steam id is ignored instead of being stored as a cover id.
  const bad = payloadFor(key, {
    sessions: [],
    games: [{ name: 'Bad App Id', source: 'Steam', steamAppId: 'epic:123' }],
  });
  assert.equal((await upload(bad)).status, 200);
  assert.equal(row('Bad App Id').igdb_id ?? null, null);
});

test('one game icon is stored per game, invalid icons are refused and an old database still updates other fields', async () => {
  const key = 'lime-otter-42';
  const icon = 'data:image/png;base64,iVBORw0KGgo=';
  const poster = 'https://cdn.cloudflare.steamstatic.com/steam/apps/730/library_600x900.jpg';
  const first = payloadFor(key, {
    sessions: [],
    games: [{ name: 'Counter-Strike 2', source: 'Steam', posterUrl: poster, iconUrl: icon }],
  });
  assert.equal((await upload(first)).status, 200);
  let row = db.games.find((game) => game.name === 'Counter-Strike 2');
  assert.equal(row.icon_url, icon);
  assert.equal(row.poster_url, poster);
  const sessionRows = db.sessions.length;

  // An older app sends no icon key: the stored icon stays.
  assert.equal((await upload(payloadFor(key, { sessions: [] }))).status, 200);
  assert.equal(row.icon_url, icon);
  assert.equal(db.sessions.length, sessionRows);

  const bad = payloadFor(key, {
    sessions: [],
    games: [{ name: 'Bad Icon', source: 'Other', iconUrl: 'javascript:alert(1)' }],
  });
  assert.equal((await upload(bad)).status, 200);
  row = db.games.find((game) => game.name === 'Bad Icon');
  assert.equal(row.icon_url ?? null, null);

  // Simulate an older database that lacks icon_url. Uploads must still save
  // the other fields and must not fail on the PATCH retry.
  const baseFetch = globalThis.fetch;
  globalThis.fetch = async (url, init = {}) => {
    const method = (init.method || 'GET').toUpperCase();
    const body = typeof init.body === 'string' ? init.body : '';
    const target = new URL(url);
    if ((method === 'POST' || method === 'PATCH') && body.includes('icon_url')) {
      calls.push({ method, path: target.pathname + target.search });
      return reply(400, { code: '42703', message: 'column icon_url does not exist' });
    }
    return baseFetch(url, init);
  };
  const legacy = payloadFor('legacy-key-7', {
    sessions: [],
    games: [{ name: 'Legacy Game', source: 'Steam', posterUrl: poster, iconUrl: icon }],
  });
  try {
    const res = await upload(legacy);
    assert.equal(res.status, 200);
    const legacyRow = db.games.find((game) => game.name === 'Legacy Game');
    assert.equal(legacyRow.poster_url, poster, 'poster is saved without icon_url');
    assert.equal(legacyRow.icon_url ?? null, null);
  } finally {
    globalThis.fetch = baseFetch;
  }
});

test('an uploaded poster data URL is stored but a script URL is refused', async () => {
  const key = 'lime-otter-42';
  const dataUrl = 'data:image/jpeg;base64,/9j/4AAQSkZJRgABAQAAAQABAAD/2wBDAP//////////////////////////////////////////////////////////////////////////////////////2wBDAf//////////////////////////////////////////////////////////////////////////////////////wAARCAABAAEDASIAAhEBAxEB/8QAFQABAQAAAAAAAAAAAAAAAAAAAAX/xAAUEAEAAAAAAAAAAAAAAAAAAAAA/9oADAMBAAIQAxAAAAF//8QAFBABAAAAAAAAAAAAAAAAAAAAAP/aAAgBAQABBQJ//8QAFBEBAAAAAAAAAAAAAAAAAAAAAP/aAAgBAwEBPwF//8QAFBEBAAAAAAAAAAAAAAAAAAAAAP/aAAgBAgEBPwF//8QAFBABAAAAAAAAAAAAAAAAAAAAAP/aAAgBAQAGPwJ//8QAFBABAAAAAAAAAAAAAAAAAAAAAP/aAAgBAQABPyF//9oADAMBAAIAAwAAABD/xAAUEQEAAAAAAAAAAAAAAAAAAAAA/9oACAEDAQE/EH//xAAUEQEAAAAAAAAAAAAAAAAAAAAA/9oACAECAQE/EH//xAAUEAEAAAAAAAAAAAAAAAAAAAAA/9oACAEBAAE/EH//2Q==';  
  const good = payloadFor(key, { games: [{ name: 'Hollow Knight', source: 'Other', posterUrl: dataUrl }] });
  assert.equal((await upload(good)).status, 200);
  assert.equal(db.games[0].poster_url, dataUrl);
  assert.equal(db.games[0].artwork_url ?? null, null);
  assert.equal(db.games[0].igdb_id ?? null, null);

  const bad = payloadFor(key, { games: [{ name: 'Bad Art', source: 'Other', posterUrl: 'javascript:alert(1)', artworkUrl: 'http://insecure.example/x.jpg', igdbId: 'nope' }] });
  assert.equal((await upload(bad)).status, 200);
  const row = db.games.find((game) => game.name === 'Bad Art');
  assert.equal(row.poster_url ?? null, null);
  assert.equal(row.artwork_url ?? null, null);
  assert.equal(row.igdb_id ?? null, null);
});

test('game statuses, dates and reviews upload, clean, clear and stay optional', async () => {
  const key = 'detail-otter-42';
  const make = (gameDetails) => ({
    keyHash: keyHash(key),
    device: { id: DEVICE_A, name: 'Parth-PC' },
    games: [{ name: 'Hades II', source: 'Steam' }, { name: 'Backlog Only', source: '' }],
    sessions: [],
    gameDetails,
  });
  const first = await upload(make([
    {
      name: 'Hades II',
      status: 'completed',
      startedOn: '2026-12-01',
      finishedOn: '2026-12-20',
      halfStars: 9,
      verdict: '  Great bosses  ',
      notes: '  Finish the epilogue  ',
    },
    { name: 'Backlog Only', status: 'backlog' },
    { name: 'Bad Date', status: 'playing', startedOn: '2026-02-30', halfStars: 99, verdict: 'x'.repeat(200) },
    { name: 'Junk Only', status: 'not-a-status', startedOn: 'nope', halfStars: 0, verdict: '  ', notes: '' },
  ]));
  assert.equal(first.status, 200);
  assert.equal(db.games.some((game) => game.name === 'Backlog Only'), true, 'a backlog-only game gets a real game row');
  const hades = db.games.find((game) => game.name === 'Hades II');
  const backlog = db.games.find((game) => game.name === 'Backlog Only');
  const detail = db.game_details.find((row) => row.game_id === hades.id);
  assert.equal(detail.status, 'completed');
  assert.equal(detail.started_on, '2026-12-01');
  assert.equal(detail.finished_on, '2026-12-20');
  assert.equal(detail.half_stars, 9);
  assert.equal(detail.verdict, 'Great bosses');
  assert.equal(detail.notes, 'Finish the epilogue');
  const backlogDetail = db.game_details.find((row) => row.game_id === backlog.id);
  assert.equal(backlogDetail.status, 'backlog');
  assert.equal(db.game_details.some((row) => row.game_id === db.games.find((g) => g.name === 'Bad Date').id), true);
  assert.equal(db.game_details.find((row) => row.game_id === db.games.find((g) => g.name === 'Bad Date').id).finished_on, null);
  assert.equal(db.game_details.find((row) => row.game_id === db.games.find((g) => g.name === 'Bad Date').id).half_stars, 0);
  assert.equal(db.game_details.find((row) => row.game_id === db.games.find((g) => g.name === 'Bad Date').id).verdict.length, 120);
  assert.equal(db.game_details.some((row) => row.game_id === db.games.find((g) => g.name === 'Junk Only').id), false);

  // An older app that omits gameDetails keeps the rows already stored.
  const omitted = make(undefined);
  delete omitted.gameDetails;
  assert.equal((await upload(omitted)).status, 200);
  assert.equal(db.game_details.length, 3, 'omitted key keeps saved details');

  // A newer upload replaces the profile snapshot and clears removed fields.
  assert.equal((await upload(make([{ name: 'Hades II', status: 'playing' }]))).status, 200);
  assert.equal(db.game_details.length, 1);
  const only = db.game_details[0];
  assert.equal(only.status, 'playing');
  assert.equal(only.started_on, null);
  assert.equal(only.finished_on, null);
  assert.equal(only.half_stars, 0);
  assert.equal(only.verdict, '');

  // An empty list clears every detail row.
  assert.equal((await upload(make([]))).status, 200);
  assert.equal(db.game_details.length, 0);

  // Before game-details.sql runs the optional table returns 500 and uploads still work.
  failTable = 'game_details';
  const noTable = await upload(make([{ name: 'Hades II', status: 'completed', halfStars: 8 }]));
  assert.equal(noTable.status, 200);
  assert.equal(db.sessions.length, 0);
});

test('bad requests are refused', async () => {
  const get = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/upload', { method: 'GET' }),
    env: ENV,
  });
  assert.equal(get.status, 405);
  assert.equal(get.headers.get('allow'), 'POST');

  const noEnv = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/upload', { method: 'POST', body: '{}' }),
    env: {},
  });
  assert.equal(noEnv.status, 503);

  const badJson = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/upload', { method: 'POST', body: 'nope' }),
    env: ENV,
  });
  assert.equal(badJson.status, 400);

  const noHash = await upload({ ...payloadFor('lime-otter-42'), keyHash: 'abc' });
  assert.equal(noHash.status, 401);
  const upper = await upload({ ...payloadFor('lime-otter-42'), keyHash: 'ABCD' });
  assert.equal(upper.status, 401);
  assert.equal(db.profiles.length, 0);
});

test('oversized upload bodies are refused before parsing or database work', async () => {
  const huge = JSON.stringify({
    keyHash: keyHash('lime-otter-42'),
    padding: 'x'.repeat(16 * 1024 * 1024 + 10),
  });
  const res = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/upload', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: huge,
    }),
    env: ENV,
  });
  assert.equal(res.status, 413);
  assert.deepEqual(await res.json(), { error: 'payload_too_large' });
  assert.equal(calls.length, 0);
});

test('ignored app rules sync both ways and keep the newer change', async () => {
  const key = 'lime-otter-42';
  const rule = {
    exe: 'vlc.exe',
    pathPattern: '*\\program files\\videolan\\vlc\\vlc.exe',
    name: 'VLC media player',
    deleted: false,
    updated: 100,
  };
  const body = payloadFor(key, {
    games: [
      {
        name: 'VLC media player',
        source: 'Other',
        exe: 'vlc.exe',
        pathPattern: '*\\program files\\videolan\\vlc\\vlc.exe',
      },
    ],
    sessions: [],
    ignoredApps: [rule],
  });
  const first = await upload(body);
  assert.equal(first.status, 200);
  const reply = await first.json();
  assert.equal(reply.ignoredApps.length, 1);
  assert.equal(reply.ignoredApps[0].exe, 'vlc.exe');
  assert.equal(reply.ignoredApps[0].pathPattern, rule.pathPattern);
  assert.equal(reply.ignoredApps[0].deleted, false);
  assert.equal(db.games[0].exe, 'vlc.exe');
  assert.equal(db.games[0].path_pattern, rule.pathPattern);

  const undo = { ...rule, deleted: true, updated: 200 };
  const second = await upload({ ...body, ignoredApps: [undo] });
  assert.equal(second.status, 200);
  assert.equal((await second.json()).ignoredApps[0].deleted, true);
  assert.equal(db.ignored_apps.length, 1);
  assert.equal(db.ignored_apps[0].deleted, true);

  // An older active copy from another device never undoes the undo.
  const third = await upload({ ...body, ignoredApps: [rule] });
  assert.equal(third.status, 200);
  assert.equal((await third.json()).ignoredApps[0].deleted, true);
  assert.equal(db.ignored_apps[0].deleted, true);
});

test('name-only rules for different apps are kept side by side', async () => {
  const key = 'lime-otter-42';
  const body = payloadFor(key, {
    ignoredApps: [
      { name: 'App Alpha', deleted: false, updated: 100 },
      { name: 'App Beta', deleted: false, updated: 100 },
    ],
  });
  const res = await upload(body);
  assert.equal(res.status, 200);
  const reply = await res.json();
  assert.equal(reply.ignoredApps.length, 2);
  assert.deepEqual(
    reply.ignoredApps.map((rule) => rule.name).sort(),
    ['App Alpha', 'App Beta'],
  );
  assert.equal(db.ignored_apps.length, 2);
  assert.deepEqual(
    db.ignored_apps.map((rule) => rule.rule_key).sort(),
    ['name:app alpha', 'name:app beta'],
  );
});

test('deleted games remove their game row, sessions and rules', async () => {
  const key = 'lime-otter-42';
  const body = payloadFor(key, {
    ignoredApps: [
      {
        exe: 'hollowknight.exe',
        pathPattern: '*\\steamapps\\common\\hollow knight\\hollowknight.exe',
        name: 'Hollow Knight',
        deleted: false,
        updated: 100,
      },
    ],
  });
  assert.equal((await upload(body)).status, 200);
  assert.equal(db.games.length, 1);
  assert.equal(db.sessions.length, 1);
  assert.equal(db.ignored_apps.length, 1);

  const remove = { ...payloadFor(key), games: [], sessions: [], deletedGames: ['Hollow Knight'] };
  const res = await upload(remove);
  assert.equal(res.status, 200);
  const reply = await res.json();
  assert.equal(reply.deletedGames, 1);
  assert.equal(db.games.length, 0);
  assert.equal(db.sessions.length, 0);
  assert.equal(db.ignored_apps.length, 0);
});

test('a real first empty upload creates the profile so the key can sign in before any session', async () => {
  const key = 'fresh-key-4x4';
  const empty = payloadFor(key, { games: [], sessions: [], deletedSessions: [] });
  const created = await upload(empty);
  assert.equal(created.status, 200);
  const reply = await created.json();
  assert.equal(reply.ok, true);
  assert.equal(reply.deviceId, DEVICE_A);
  assert.equal(reply.sessions, 0);
  assert.equal(db.profiles.length, 1);
  assert.equal(db.profiles[0].key_hash, keyHash(key));
  assert.equal(db.devices.length, 1);
  assert.equal(db.devices[0].profile_id, db.profiles[0].id);

  // An existing profile can still upload an empty queue.
  const existing = await upload(empty);
  assert.equal(existing.status, 200);
  assert.equal(db.profiles.length, 1);
});

test('an upload without a device id or with only junk still does not create a profile', async () => {
  const key = 'empty-key';
  const noDevice = payloadFor(key, { device: {} });
  const refusedDevice = await upload(noDevice);
  assert.equal(refusedDevice.status, 400);
  assert.equal((await refusedDevice.json()).error, 'profile_creation_refused');
  assert.equal(db.profiles.length, 0);

  const accepted = await upload(payloadFor(key));
  assert.equal(accepted.status, 200);
  assert.equal(db.profiles.length, 1);
});

test('junk-only payloads do not create a profile', async () => {
  const junk = payloadFor('junk-key', {
    games: [{ name: '\u0000', source: '\u0000' }],
    sessions: [{ id: '\u0000', game: '\u0000', startedAt: 'bad', seconds: 0 }],
    deletedSessions: ['\u0000'],
    ignoredApps: [{ exe: '\u0000', pathPattern: '\u0000', name: '\u0000' }],
    deletedGames: ['\u0000'],
  });
  const res = await upload(junk);
  assert.equal(res.status, 400);
  assert.equal((await res.json()).error, 'profile_creation_refused');
  assert.equal(db.profiles.length, 0);
});

test('new profile creation is limited per client', async () => {
  const send = (index) =>
    onRequest({
      request: new Request('https://gamehours.pages.dev/api/upload', {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          'cf-connecting-ip': '203.0.113.30',
        },
        body: JSON.stringify(payloadFor(`new-profile-${index}`)),
      }),
      env: ENV,
    });
  for (let i = 0; i < 5; i += 1) {
    const res = await send(i);
    assert.equal(res.status, 200, `profile ${i + 1}`);
  }
  assert.equal(db.profiles.length, 5);
  const blocked = await send(5);
  assert.equal(blocked.status, 429);
  assert.equal((await blocked.json()).error, 'rate_limited');
  assert.equal(db.profiles.length, 5);
});

test('upload requests are rate limited per client', async () => {
  const body = payloadFor('lime-otter-42');
  const send = (address) =>
    onRequest({
      request: new Request('https://gamehours.pages.dev/api/upload', {
        method: 'POST',
        headers: { 'content-type': 'application/json', 'cf-connecting-ip': address },
        body: JSON.stringify(body),
      }),
      env: ENV,
    });
  for (let i = 0; i < 60; i += 1) {
    const res = await send('203.0.113.40');
    assert.equal(res.status, 200, `request ${i + 1}`);
  }
  const blocked = await send('203.0.113.40');
  assert.equal(blocked.status, 429);
  assert.equal((await blocked.json()).error, 'rate_limited');
  assert.ok(Number(blocked.headers.get('retry-after')) >= 1);
  const other = await send('203.0.113.41');
  assert.equal(other.status, 200, 'another client is not blocked');
});

test('a database error answers 502 and a later send can finish the job', async () => {
  failTable = 'sessions';
  const first = await upload(payloadFor('lime-otter-42'));
  assert.equal(first.status, 502);
  failTable = null;
  const second = await upload(payloadFor('lime-otter-42'));
  assert.equal(second.status, 200);
  assert.equal(db.profiles.length, 1);
  assert.equal(db.sessions.length, 1);
});

test('upload replies carry the account username and leaderboard flag so the desktop cache follows the account', async () => {
  const id = '44254e58-5389-47f9-aed6-76e565df6821';
  db.profiles.push({
    id,
    name: 'Player',
    key_hash: keyHash('lime-otter-42'),
    username: 'Parth_7',
    leaderboard_opt_in: true,
  });
  const res = await upload(payloadFor('lime-otter-42'));
  assert.equal(res.status, 200);
  const text = await res.text();
  assert.doesNotMatch(text, /lime-otter-42/i, 'the raw key is never echoed');
  const data = JSON.parse(text);
  assert.deepEqual(data.account, {
    username: 'Parth_7',
    displayName: 'Parth_7',
    leaderboardOptIn: true,
  });
});

test('upload replies give the neutral fallback name and off-by-default flag when no username is set', async () => {
  const res = await upload(payloadFor('fresh-key-99'));
  assert.equal(res.status, 200);
  const data = await res.json();
  assert.equal(data.account.username, '');
  assert.match(data.account.displayName, /^Player-[0-9a-f]{6}$/);
  assert.equal(data.account.leaderboardOptIn, false);
});

test('a reinstall with a new key does not copy old local sessions into the new profile', async () => {
  const oldKey = 'lime-otter-42';
  const newKey = 'fresh-reinstall-7';
  const oldSessions = [
    {
      id: '3f0c8a5e9b2d4c7fa1e6d5c4b3a29180',
      game: 'Hollow Knight',
      source: 'Steam',
      startedAt: '2026-11-05T21:44:00Z',
      endedAt: '2026-11-05T22:38:00Z',
      seconds: 3240,
      rating: 4,
      finished: true,
    },
    {
      id: '9c1d2e3f4a5b6c7d8e9f0a1b2c3d4e5f',
      game: 'Elden Ring',
      source: 'Steam',
      startedAt: '2026-11-07T17:28:00Z',
      endedAt: '2026-11-07T18:40:00Z',
      seconds: 4320,
    },
  ];
  const first = await upload(payloadFor(oldKey, { sessions: oldSessions }));
  assert.equal(first.status, 200);
  const original = db.profiles.find((p) => p.key_hash === keyHash(oldKey));
  assert.equal(db.sessions.length, 2);

  // The same laptop after a reinstall: same local ids and history, new key
  // and device. The new profile is made so the key can sign in, but the old
  // history stays with the original profile only.
  const reinstall = payloadFor(newKey, {
    device: { id: DEVICE_B, name: 'Laptop Two' },
    sessions: oldSessions,
  });
  const second = await upload(reinstall);
  assert.equal(second.status, 200);
  const reply = await second.json();
  assert.equal(reply.ok, true);
  assert.equal(reply.sessions, 0);
  assert.equal(reply.duplicateSessionsSkipped, 2);
  assert.equal(db.profiles.length, 2);
  const freshProfile = db.profiles.find((p) => p.key_hash === keyHash(newKey));
  assert.ok(freshProfile.id !== original.id);
  assert.equal(db.sessions.filter((row) => row.profile_id === original.id).length, 2);
  assert.equal(db.sessions.filter((row) => row.profile_id === freshProfile.id).length, 0);

  // Retrying the same upload after a lost reply still succeeds and adds no copy.
  const retry = await upload(reinstall);
  assert.equal(retry.status, 200);
  const retryReply = await retry.json();
  assert.equal(retryReply.duplicateSessionsSkipped, 2);
  assert.equal(db.sessions.length, 2);

  // New play after the reinstall saves under the new profile normally.
  const withNew = payloadFor(newKey, {
    device: { id: DEVICE_B, name: 'Laptop Two' },
    sessions: [
      ...oldSessions,
      {
        id: 'aa11bb22cc33dd44ee55ff6677889900',
        game: 'Hades II',
        source: 'Steam',
        startedAt: '2026-12-26T10:00:00Z',
        endedAt: '2026-12-26T11:00:00Z',
        seconds: 3600,
        rating: 5,
      },
    ],
  });
  const third = await upload(withNew);
  assert.equal(third.status, 200);
  const thirdReply = await third.json();
  assert.equal(thirdReply.sessions, 1);
  assert.equal(thirdReply.duplicateSessionsSkipped, 2);
  const own = db.sessions.filter((row) => row.profile_id === freshProfile.id);
  assert.equal(own.length, 1);
  assert.equal(own[0].seconds, 3600);
  assert.equal(own[0].rating, 5);
  assert.equal(db.sessions.length, 3);

  // Edits and deletes under the original profile still work on its own row.
  const edit = payloadFor(oldKey, {
    sessions: [{ ...oldSessions[0], seconds: 3700, rating: 2 }],
  });
  const edited = await upload(edit);
  assert.equal(edited.status, 200);
  const editedReply = await edited.json();
  assert.equal(editedReply.sessions, 1);
  assert.equal(editedReply.duplicateSessionsSkipped, 0);
  const originalOwn = db.sessions.filter((row) => row.profile_id === original.id);
  assert.equal(originalOwn.length, 2);
  assert.equal(originalOwn.find((row) => row.seconds === 3700).rating, 2);

  const remove = payloadFor(newKey, {
    device: { id: DEVICE_B, name: 'Laptop Two' },
    sessions: [],
    deletedSessions: [withNew.sessions[2].id],
  });
  const removed = await upload(remove);
  assert.equal(removed.status, 200);
  assert.equal((await removed.json()).deleted, 1);
  assert.equal(db.sessions.filter((row) => row.profile_id === freshProfile.id).length, 0);
  assert.equal(db.sessions.filter((row) => row.profile_id === original.id).length, 2);
});

test('a same-account new key keeps the profile and updates its history', async () => {
  const oldKey = 'lime-otter-42';
  const newKey = 'rotated-key-88';
  assert.equal((await upload(payloadFor(oldKey))).status, 200);
  const profile = db.profiles[0];
  const sessionId = db.sessions[0].id;

  // What /api/account rotate does: the same profile row gets the new key hash.
  profile.key_hash = keyHash(newKey);
  const edited = payloadFor(newKey);
  edited.sessions[0].seconds = 3700;
  edited.sessions[0].rating = 4;
  const res = await upload(edited);
  assert.equal(res.status, 200);
  const reply = await res.json();
  assert.equal(reply.sessions, 1);
  assert.equal(reply.duplicateSessionsSkipped, 0);
  assert.equal(db.profiles.length, 1);
  assert.equal(db.sessions.length, 1);
  assert.equal(db.sessions[0].id, sessionId);
  assert.equal(db.sessions[0].seconds, 3700);
  assert.equal(db.sessions[0].rating, 4);
});

test('sessions that only look alike but differ in time, length or game still save', async () => {
  const base = payloadFor('lime-otter-42');
  assert.equal((await upload(base)).status, 200);
  const other = payloadFor('other-key-9', {
    device: { id: DEVICE_B, name: 'Laptop Two' },
    sessions: [
      { ...base.sessions[0], seconds: 3601 },
      { ...base.sessions[0], id: 'other-local-2', startedAt: '2026-12-15T10:00:01Z', endedAt: '2026-12-15T11:00:01Z' },
      { ...base.sessions[0], id: 'other-local-3', game: 'Celeste' },
    ],
  });
  const res = await upload(other);
  assert.equal(res.status, 200);
  const reply = await res.json();
  assert.equal(reply.sessions, 3);
  assert.equal(reply.duplicateSessionsSkipped, 0);
  assert.equal(db.sessions.length, 4);
  const otherProfile = db.profiles.find((p) => p.key_hash === keyHash('other-key-9'));
  assert.equal(db.sessions.filter((row) => row.profile_id === otherProfile.id).length, 3);
});
