// Tests for POST /api/review: shared notes and reviews with spoiler flags.
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import {
  onRequest,
  resetReviewLimits,
  validateReviewInput,
  cleanReviewRow,
  normalizeGameKey,
} from '../web/functions/api/review.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;
const PID = 'aaaaaaaa-0000-0000-0000-000000000001';
let db;
let calls;
let missingTable;

function jsonResponse(data, status = 200) {
  return new Response(JSON.stringify(data), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

function filterRows(table, params) {
  let rows = [...(db[table] || [])];
  for (const [key, value] of params.entries()) {
    if (['select', 'order', 'limit', 'offset', 'on_conflict'].includes(key)) continue;
    if (value.startsWith('eq.')) {
      const target = decodeURIComponent(value.slice(3));
      rows = rows.filter((row) => String(row[key]) === target);
    }
  }
  const order = params.get('order');
  if (order === 'updated_at.desc') rows.sort((a, b) => String(b.updated_at).localeCompare(String(a.updated_at)));
  if (order === 'updated_at.asc') rows.sort((a, b) => String(a.updated_at).localeCompare(String(b.updated_at)));
  return rows;
}

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const method = (init.method || 'GET').toUpperCase();
  calls.push({ method, path: target.pathname, query: target.search });
  if (target.pathname === '/rest/v1/profiles') {
    return jsonResponse(filterRows('profiles', target.searchParams));
  }
  if (target.pathname === '/rest/v1/shared_reviews') {
    if (missingTable) return jsonResponse({ message: 'relation gamehours.shared_reviews does not exist' }, 404);
    if (method === 'GET') {
      const rows = filterRows('shared_reviews', target.searchParams);
      const limit = Number(target.searchParams.get('limit'));
      return jsonResponse(Number.isFinite(limit) && limit > 0 ? rows.slice(0, limit) : rows);
    }
    if (method === 'POST') {
      const body = JSON.parse(init.body || '{}');
      const existing = db.shared_reviews.findIndex((row) => row.profile_id === body.profile_id && row.game_key === body.game_key);
      const row = existing >= 0 ? { ...db.shared_reviews[existing], ...body } : { ...body };
      if (existing >= 0) db.shared_reviews[existing] = row;
      else db.shared_reviews.push(row);
      const prefer = String((init.headers || {}).prefer || '');
      return jsonResponse(prefer.includes('return=representation') ? [row] : null, 201);
    }
    if (method === 'DELETE') {
      const matched = filterRows('shared_reviews', target.searchParams);
      const keys = new Set(matched.map((row) => row.profile_id + '|' + row.game_key));
      db.shared_reviews = db.shared_reviews.filter((row) => !keys.has(row.profile_id + '|' + row.game_key));
      return jsonResponse(matched);
    }
  }
  return jsonResponse({ message: 'bad path' }, 404);
}

function resetDb() {
  db = {
    profiles: [
      { id: PID, key_hash: createHash('sha256').update('secret').digest('hex') },
    ],
    shared_reviews: [],
  };
}

function post(payload) {
  return onRequest({
    request: new Request('https://gamehours.pages.dev/api/review', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify(payload),
    }),
    env: ENV,
  });
}

function cardProfileGet(query) {
  return fetch('https://gamehours.pages.dev/api/profile' + query);
}

beforeEach(() => {
  resetDb();
  calls = [];
  missingTable = false;
  resetReviewLimits();
  globalThis.fetch = fakeFetch;
});
afterEach(() => { globalThis.fetch = realFetch; });

test('review input is trimmed, bounded and a spoiler flag must be a boolean', () => {
  assert.equal(normalizeGameKey('  Hades   II  '), 'hades ii');
  assert.deepEqual(validateReviewInput({
    game: '  Hades   II ', halfStars: 9, verdict: '  Great   bosses ', notes: ' Line 1\r\nLine 2 ', spoiler: true,
  }), {
    game: 'Hades II',
    gameKey: 'hades ii',
    halfStars: 9,
    verdict: 'Great bosses',
    notes: 'Line 1\nLine 2',
    spoiler: true,
  });
  assert.equal(validateReviewInput({ game: 'Hades II', halfStars: 9, verdict: '', notes: '', spoiler: false }).spoiler, false);
  assert.equal(validateReviewInput({ game: '', halfStars: 9 }), null);
  assert.equal(validateReviewInput({ game: 'Hades II', halfStars: 0, verdict: ' ', notes: '' }), null);
  assert.equal(validateReviewInput({ game: 'Hades II', halfStars: 11 }), null);
  assert.equal(validateReviewInput({ game: 'Hades II', halfStars: -1 }), null);
  assert.equal(validateReviewInput({ game: 'Hades II', halfStars: 5, spoiler: 'yes' }), null);
  assert.equal(validateReviewInput(null), null);
  assert.equal(validateReviewInput([]), null);
  const long = validateReviewInput({ game: 'x'.repeat(300), verdict: 'v'.repeat(200), notes: 'n'.repeat(3000), spoiler: false });
  assert.equal(long.game.length, 200);
  assert.equal(long.verdict.length, 120);
  assert.equal(long.notes.length, 2000);
  assert.equal(cleanReviewRow({ game_name: '', half_stars: 5 }), null);
  assert.equal(cleanReviewRow(null), null);
  const cleaned = cleanReviewRow({ game_name: 'Celeste', half_stars: 99, verdict: ' Fine ', notes: '', spoiler: true, updated_at: '2026-12-28T10:00:00Z' });
  assert.equal(cleaned.halfStars, 10);
  assert.equal(cleaned.verdict, 'Fine');
  assert.equal(cleaned.spoiler, true);
  assert.equal(cleaned.updatedAt, '2026-12-28T10:00:00.000Z');
});

test('reviews require a valid key and action and reject writes and bad bodies', async () => {
  const bad = await post({ action: 'list' });
  assert.equal(bad.status, 401);
  const unknownKey = await post({ key: 'wrong', action: 'list' });
  assert.equal(unknownKey.status, 401);
  const badAction = await post({ key: 'secret', action: 'dance' });
  assert.equal(badAction.status, 400);
  const get = await onRequest({ request: new Request('https://gamehours.pages.dev/api/review'), env: ENV });
  assert.equal(get.status, 405);
  const noEnv = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/review', { method: 'POST', body: JSON.stringify({ key: 'secret', action: 'list' }) }),
    env: {},
  });
  assert.equal(noEnv.status, 503);
  const raw = await onRequest({
    request: new Request('https://gamehours.pages.dev/api/review', { method: 'POST', body: 'not json' }),
    env: ENV,
  });
  assert.equal(raw.status, 400);
  assert.equal((await post({ key: 'secret', action: 'save', review: { game: '', halfStars: 5 } })).status, 400);
  assert.equal((await post({ key: 'secret', action: 'delete', game: '' })).status, 400);
});

test('a signed-in player can save, list, update and delete a shared review with its spoiler flag', async () => {
  const saved = await post({
    key: 'secret',
    action: 'save',
    review: { game: '  Hades   II ', halfStars: 9, verdict: ' Great bosses ', notes: ' Hidden twist ', spoiler: true },
  });
  assert.equal(saved.status, 200);
  const savedBody = await saved.json();
  assert.equal(savedBody.ok, true);
  assert.equal(savedBody.review.game, 'Hades II');
  assert.equal(savedBody.review.gameKey, 'hades ii');
  assert.equal(savedBody.review.halfStars, 9);
  assert.equal(savedBody.review.spoiler, true);
  assert.equal(db.shared_reviews.length, 1);
  assert.equal(db.shared_reviews[0].profile_id, PID);
  assert.equal(db.shared_reviews[0].notes, 'Hidden twist');

  const listed = await post({ key: 'secret', action: 'list' });
  const listBody = await listed.json();
  assert.equal(listBody.ok, true);
  assert.equal(listBody.available, true);
  assert.equal(listBody.reviews.length, 1);
  assert.equal(listBody.reviews[0].spoiler, true);

  // Saving the same game with different casing/spaces updates that review.
  const updated = await post({
    key: 'secret',
    action: 'save',
    review: { game: 'hades ii', halfStars: 10, verdict: 'Perfect', notes: 'No more spoilers', spoiler: false },
  });
  assert.equal((await updated.json()).review.gameKey, 'hades ii');
  assert.equal(db.shared_reviews.length, 1);
  assert.equal(db.shared_reviews[0].spoiler, false);
  assert.equal(db.shared_reviews[0].half_stars, 10);

  const second = await post({
    key: 'secret',
    action: 'save',
    review: { game: 'Celeste', halfStars: 0, verdict: '', notes: 'A real note', spoiler: true },
  });
  assert.equal((await second.json()).ok, true);
  assert.equal(db.shared_reviews.length, 2);
  const after = await (await post({ key: 'secret', action: 'list' })).json();
  assert.equal(after.reviews.length, 2);

  const deleted = await post({ key: 'secret', action: 'delete', game: 'HADES II' });
  const delBody = await deleted.json();
  assert.equal(delBody.ok, true);
  assert.equal(delBody.deleted, 1);
  assert.equal(db.shared_reviews.length, 1);
  assert.equal(db.shared_reviews[0].game_name, 'Celeste');
  const missingDelete = await (await post({ key: 'secret', action: 'delete', game: 'Not There' })).json();
  assert.equal(missingDelete.deleted, 0);
  assert.doesNotMatch(JSON.stringify(after), /key_hash|profile_id/);
});

test('reviews keep an honest unavailable answer when reviews.sql is missing or the database fails', async () => {
  missingTable = true;
  const list = await post({ key: 'secret', action: 'list' });
  assert.equal(list.status, 200);
  const listBody = await list.json();
  assert.equal(listBody.ok, true);
  assert.equal(listBody.available, false);
  assert.deepEqual(listBody.reviews, []);
  assert.match(listBody.note, /reviews\.sql/);
  const save = await post({ key: 'secret', action: 'save', review: { game: 'Hades II', halfStars: 9 } });
  assert.equal(save.status, 502);
  assert.match((await save.json()).note, /reviews\.sql/);
  const del = await post({ key: 'secret', action: 'delete', game: 'Hades II' });
  assert.equal(del.status, 502);

  missingTable = false;
  globalThis.fetch = async () => new Response('{}', { status: 500 });
  const failed = await post({ key: 'secret', action: 'list' });
  assert.equal(failed.status, 502);
});

test('the review SQL migration is create-only and service-role only', async () => {
  const { readFileSync } = await import('node:fs');
  const sql = readFileSync(new URL('../web/supabase/reviews.sql', import.meta.url), 'utf8');
  assert.match(sql, /create table if not exists gamehours\.shared_reviews/i);
  assert.doesNotMatch(sql, /alter table/i);
  for (const column of ['profile_id uuid', 'game_key text', 'half_stars smallint', 'verdict text', 'notes text', 'spoiler boolean', 'updated_at timestamptz']) {
    assert.ok(sql.includes(column), 'missing column ' + column);
  }
  assert.match(sql, /primary key \(profile_id, game_key\)/i);
  assert.match(sql, /grant select, insert, update, delete on gamehours\.shared_reviews to service_role/i);
  assert.match(sql, /revoke all on gamehours\.shared_reviews from anon, authenticated/i);
});
