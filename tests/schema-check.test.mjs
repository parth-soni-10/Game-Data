// Tests for the live Supabase schema check run before the web deploy.
import test from 'node:test';
import assert from 'node:assert/strict';
import {
  checkSchema,
  expectedColumns,
  formatMissing,
} from '../scripts/check-supabase-schema.mjs';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'service-key' };

function fakeFetch(missing = [], calls = [], options = {}) {
  return async (url, init = {}) => {
    calls.push({ url: String(url), init });
    if (options.throwError) throw new Error('offline');
    if (options.status) {
      return new Response(JSON.stringify({ message: 'boom' }), {
        status: options.status,
        headers: { 'content-type': 'application/json' },
      });
    }
    const parsed = new URL(url);
    const table = parsed.pathname.slice('/rest/v1/'.length);
    const column = parsed.searchParams.get('select');
    if (missing.includes(`${table}.${column}`)) {
      return new Response(
        JSON.stringify({ code: '42703', message: `column ${table}.${column} does not exist` }),
        { status: 400, headers: { 'content-type': 'application/json' } },
      );
    }
    return new Response('[]', { status: 200, headers: { 'content-type': 'application/json' } });
  };
}

test('the schema check reads every migration column and its file', () => {
  const columns = expectedColumns();
  const byKey = new Map(columns.map((item) => [`${item.table}.${item.column}`, item.file]));
  for (const column of ['poster_url', 'artwork_url', 'igdb_id']) {
    assert.equal(byKey.get(`games.${column}`), 'recap.sql');
  }
  for (const column of ['rating', 'finished']) {
    assert.equal(byKey.get(`sessions.${column}`), 'recap.sql');
  }
  const retiredKey = ['mo', 'ods'].join('');
  assert.equal(byKey.has(`sessions.${retiredKey}`), false, 'retired columns are not required');
  assert.equal(byKey.get('games.exe'), 'downloads.sql');
  assert.equal(byKey.get('games.path_pattern'), 'downloads.sql');
  for (const column of ['username', 'leaderboard_opt_in', 'username_key', 'username_locked_until']) {
    assert.equal(byKey.get(`profiles.${column}`), 'leaderboard.sql');
  }
  assert.equal(byKey.get('profiles.daily_goal_minutes'), 'daily-goal.sql');
  assert.equal(byKey.get('ignored_apps.rule_key'), 'app-rule-key.sql');
});

test('the live schema check passes when every column exists', async () => {
  const calls = [];
  const missing = await checkSchema(ENV, fakeFetch([], calls));
  assert.deepEqual(missing, []);
  assert.equal(calls.length, expectedColumns().length);
  for (const call of calls) {
    assert.equal(call.url.startsWith('https://supabase.test/rest/v1/'), true);
    assert.equal(call.url.includes('limit=0'), true);
    assert.equal(call.init.headers.apikey, 'service-key');
    assert.equal(call.init.headers.authorization, 'Bearer service-key');
    assert.equal(call.init.headers['accept-profile'], 'gamehours');
  }
});

test('missing recap columns name recap.sql in the failure message', async () => {
  const missing = await checkSchema(
    ENV,
    fakeFetch(['games.poster_url', 'sessions.rating', 'sessions.finished']),
  );
  assert.deepEqual(
    missing.map((item) => `${item.table}.${item.column}`),
    ['games.poster_url', 'sessions.rating', 'sessions.finished'],
  );
  const message = formatMissing(missing);
  assert.match(message, /gamehours\.games\.poster_url: run web\/supabase\/recap\.sql/);
  assert.match(message, /gamehours\.sessions\.rating: run web\/supabase\/recap\.sql/);
  assert.match(message, /gamehours\.sessions\.finished: run web\/supabase\/recap\.sql/);
  assert.match(message, /Supabase SQL editor/);
});

test('a missing rule_key names app-rule-key.sql in the failure message', async () => {
  const missing = await checkSchema(ENV, fakeFetch(['ignored_apps.rule_key']));
  assert.deepEqual(
    missing.map((item) => `${item.table}.${item.column}`),
    ['ignored_apps.rule_key'],
  );
  assert.match(
    formatMissing(missing),
    /gamehours\.ignored_apps\.rule_key: run web\/supabase\/app-rule-key\.sql/,
  );
});

test('the schema check requires Supabase credentials and fails on request errors', async () => {
  await assert.rejects(
    () => checkSchema({}, fakeFetch()),
    /SUPABASE_URL and SUPABASE_SERVICE_KEY are required/,
  );
  await assert.rejects(
    () => checkSchema(ENV, fakeFetch([], [], { status: 401 })),
    /HTTP 401/,
  );
  await assert.rejects(
    () => checkSchema(ENV, fakeFetch([], [], { throwError: true })),
    /could not reach https:\/\/supabase\.test: offline/,
  );
});
