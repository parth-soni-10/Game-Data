// Tests for the dashboard summary builder in web/functions/api/summary.js.
// Run with: node --test tests/summary-api.test.mjs
import test, { beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { buildSummary, fetchAll, onRequest, resetSummaryLimits } from '../web/functions/api/summary.js';

beforeEach(() => resetSummaryLimits());

const GAME = { id: 'g1', name: 'Test Game', source: 'steam' };
const NOW = Date.parse('2026-12-16T12:00:00Z'); // Wednesday, UTC

test('a session across local midnight counts on both days and clips at the week start', () => {
  const summary = buildSummary(
    { name: 'Parth' },
    [GAME],
    [
      {
        game_id: 'g1',
        started_at: '2026-12-13T23:00:00Z', // Sunday in UTC
        ended_at: '2026-12-14T01:00:00Z',
        seconds: 7200,
      },
    ],
    0,
    NOW,
  );
  assert.equal(summary.totalSeconds, 7200);
  assert.equal(summary.weekSeconds, 3600); // only the Monday half is in the week
  const byDate = Object.fromEntries(summary.days.map((day) => [day.date, day.seconds]));
  assert.equal(byDate['2026-12-13'], 3600);
  assert.equal(byDate['2026-12-14'], 3600);
  assert.equal(summary.games[0].seconds, 7200);
  assert.equal(summary.games[0].days.reduce((sum, value) => sum + value, 0), 7200);
});

test('a DST change uses the offset of each local day for days, week and export', () => {
  // America/New_York changes from EST (UTC-5) to EDT (UTC-4) on 8 March 2026.
  // Sunday 8 March 2026, 08:00 local; the week starts Monday 2 March.
  const nowDst = Date.parse('2026-03-08T12:00:00Z');
  const summary = buildSummary(
    { name: 'Parth' },
    [GAME],
    [
      {
        // 23:30 Sunday 1 March EST to 00:30 Monday 2 March EST.
        game_id: 'g1',
        started_at: '2026-03-02T04:30:00Z',
        ended_at: '2026-03-02T05:30:00Z',
        seconds: 3600,
      },
    ],
    240, // current offset on 8 March is EDT
    nowDst,
    [],
    'America/New_York',
  );
  assert.equal(summary.totalSeconds, 3600);
  assert.equal(summary.weekSeconds, 1800);
  assert.equal(summary.weekStart, '2026-03-02');
  const byDate = Object.fromEntries(summary.days.map((day) => [day.date, day.seconds]));
  assert.equal(byDate['2026-03-02'], 1800);
  assert.equal(summary.games[0].seconds, 3600);
  assert.equal(summary.weekSessions.length, 1);
  assert.equal(summary.weekSessions[0].startedAt, '2026-03-02T05:00:00.000Z');
  assert.equal(summary.weekSessions[0].endedAt, '2026-03-02T05:30:00.000Z');
  assert.equal(summary.weekSessions[0].seconds, 1800);
  assert.equal(summary.recap.week.totalSeconds, 1800, 'recap week matches the DST-aware week total');
  const monday = summary.recap.week.buckets.find((bucket) => bucket.date === '2026-03-02');
  assert.equal(monday.seconds, 1800, 'recap puts only the Monday half on Monday');
});

test('the split uses the visitor timezone, not UTC', () => {
  const summary = buildSummary(
    { name: 'Parth' },
    [GAME],
    [
      {
        game_id: 'g1',
        started_at: '2026-12-13T21:30:00Z', // 23:30 on 13 Dec at UTC+2
        seconds: 3600,
      },
    ],
    -120,
    NOW,
  );
  assert.equal(summary.totalSeconds, 3600);
  const byDate = Object.fromEntries(summary.days.map((day) => [day.date, day.seconds]));
  assert.equal(byDate['2026-12-13'], 1800);
  assert.equal(byDate['2026-12-14'], 1800);
  assert.equal(summary.weekSessions.length, 1);
  assert.equal(summary.weekSessions[0].startedAt, '2026-12-13T22:00:00.000Z');
  assert.equal(summary.weekSessions[0].endedAt, '2026-12-13T22:30:00.000Z');
  assert.equal(summary.weekSessions[0].seconds, 1800);
});

test('old sessions count toward totals but not the 7-day list', () => {
  const summary = buildSummary(
    { name: 'Parth' },
    [GAME],
    [
      {
        game_id: 'g1',
        started_at: '2026-11-01T10:00:00Z',
        ended_at: '2026-11-01T10:10:00Z',
        seconds: null,
      },
    ],
    0,
    NOW,
  );
  assert.equal(summary.totalSeconds, 600);
  assert.equal(summary.weekSeconds, 0);
  assert.deepEqual(summary.days.map((day) => day.seconds), [0, 0, 0, 0, 0, 0, 0]);
  assert.equal(summary.games[0].seconds, 600);
});

test('a session with a missing game row still counts in the totals', () => {
  const summary = buildSummary(
    { name: 'Parth' },
    [],
    [
      {
        game_id: null,
        started_at: '2026-12-16T09:00:00Z',
        seconds: 900,
      },
    ],
    0,
    NOW,
  );
  assert.equal(summary.totalSeconds, 900);
  assert.equal(summary.games[0].name, 'Removed game');
  assert.equal(summary.games[0].seconds, 900);
  assert.equal(summary.weekSessions.length, 1);
  assert.equal(summary.weekSessions[0].game, 'Removed game');
  assert.equal(summary.weekSessions[0].seconds, 900);
});

test('the weekly export has this week only, clipped at Monday and sorted', () => {
  const summary = buildSummary(
    { name: 'Parth' },
    [GAME],
    [
      {
        game_id: 'g1',
        started_at: '2026-12-13T23:00:00Z',
        ended_at: '2026-12-14T01:00:00Z',
        seconds: 7200,
      },
      {
        game_id: 'g1',
        started_at: '2026-12-16T09:00:00Z',
        ended_at: '2026-12-16T09:30:00Z',
        seconds: 1800,
      },
      {
        game_id: 'g1',
        started_at: '2026-12-01T09:00:00Z',
        ended_at: '2026-12-01T10:00:00Z',
        seconds: 3600,
      },
    ],
    0,
    NOW,
  );
  assert.equal(summary.totalSeconds, 12600);
  assert.equal(summary.weekSeconds, 5400);
  assert.equal(summary.weekSessions.length, 2);
  assert.deepEqual(summary.weekSessions[0], {
    game: 'Test Game',
    source: 'steam',
    startedAt: '2026-12-14T00:00:00.000Z',
    endedAt: '2026-12-14T01:00:00.000Z',
    seconds: 3600,
  });
  assert.equal(summary.weekSessions[1].startedAt, '2026-12-16T09:00:00.000Z');
  assert.equal(summary.weekSessions[1].seconds, 1800);
  const exported = summary.weekSessions.reduce((sum, item) => sum + item.seconds, 0);
  assert.equal(exported, summary.weekSeconds);
});

test('an ignored app rule hides the game and its sessions from every total', () => {
  const games = [
    { id: 'g1', name: 'VLC media player', source: 'Other', exe: 'vlc.exe', path_pattern: '*\\program files\\videolan\\vlc\\vlc.exe' },
    { ...GAME, id: 'g2' },
  ];
  // BuildSummary uses the game row id; keep the two games distinct.
  const sessions = [
    { game_id: 'g1', started_at: '2026-12-16T09:00:00Z', ended_at: '2026-12-16T10:00:00Z', seconds: 3600 },
    { game_id: 'g2', started_at: '2026-12-16T10:00:00Z', ended_at: '2026-12-16T10:30:00Z', seconds: 1800 },
  ];
  const rules = [
    {
      exe: 'vlc.exe',
      pathPattern: '*\\program files\\videolan\\vlc\\vlc.exe',
      name: 'VLC media player',
      deleted: false,
      updated: 100,
    },
  ];
  const summary = buildSummary({ name: 'Parth' }, games, sessions, 0, NOW, rules);
  assert.equal(summary.totalSeconds, 1800);
  assert.equal(summary.weekSeconds, 1800);
  assert.equal(summary.games.length, 1);
  assert.equal(summary.games[0].name, 'Test Game');
  assert.equal(summary.weekSessions.length, 1);
  assert.equal(summary.weekSessions[0].game, 'Test Game');
});

test('fetchAll returns a truncated flag when there are more than 40,000 rows', async () => {
  const originalFetch = globalThis.fetch;
  try {
    let calls = 0;
    globalThis.fetch = async (_url, init = {}) => {
      calls += 1;
      const range = String((init.headers && init.headers.range) || '0-999');
      const start = Number(range.split('-')[0]);
      const rows = start >= 40000
        ? [{ id: 'extra' }]
        : Array.from({ length: 1000 }, (_, i) => ({ id: start + i }));
      return new Response(JSON.stringify(rows), { status: 200 });
    };
    const env = { SUPABASE_URL: 'https://example.test', SUPABASE_SERVICE_KEY: 'key' };
    const cut = await fetchAll(env, 'sessions?x=1');
    assert.equal(cut.rows.length, 40000);
    assert.equal(cut.truncated, true);
    assert.equal(calls, 41);

    globalThis.fetch = async (_url, init = {}) => {
      const range = String((init.headers && init.headers.range) || '0-999');
      const start = Number(range.split('-')[0]);
      const rows = start >= 40000
        ? []
        : Array.from({ length: 1000 }, (_, i) => ({ id: start + i }));
      return new Response(JSON.stringify(rows), { status: 200 });
    };
    const exact = await fetchAll(env, 'sessions?x=1');
    assert.equal(exact.rows.length, 40000);
    assert.equal(exact.truncated, false);
  } finally {
    globalThis.fetch = originalFetch;
  }
});

test('a cut session list sets the truncated flag in the summary response', async () => {
  const originalFetch = globalThis.fetch;
  try {
    globalThis.fetch = async (url, init = {}) => {
      const target = String(url);
      const reply = (rows) => new Response(JSON.stringify(rows), { status: 200 });
      if (target.includes('/profiles?')) return reply([{ id: 'p1', name: 'Parth' }]);
      if (target.includes('/games?')) return reply([{ id: 'g1', name: 'Test Game', source: 'Other' }]);
      if (target.includes('/ignored_apps?')) return reply([]);
      if (target.includes('/sessions?')) {
        const range = String((init.headers && init.headers.range) || '0-999');
        const start = Number(range.split('-')[0]);
        const rows = start >= 40000
          ? [{ game_id: 'g1', started_at: '2026-12-16T09:00:00Z', seconds: 60 }]
          : Array.from({ length: 1000 }, () => ({
              game_id: 'g1',
              started_at: '2026-12-16T09:00:00Z',
              seconds: 1,
            }));
        return reply(rows);
      }
      return reply([]);
    };
    const request = new Request('https://example.test/api/summary', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      body: JSON.stringify({ key: 'test key', tzOffset: 0, timeZone: 'UTC' }),
    });
    const response = await onRequest({
      request,
      env: { SUPABASE_URL: 'https://example.test', SUPABASE_SERVICE_KEY: 'key' },
    });
    assert.equal(response.status, 200);
    const body = await response.json();
    assert.equal(body.truncated, true);
  } finally {
    globalThis.fetch = originalFetch;
  }
});

test('summary requests are rate limited per client', async () => {
  const env = { SUPABASE_URL: 'https://example.test', SUPABASE_SERVICE_KEY: 'key' };
  const send = () => onRequest({
    request: new Request('https://example.test/api/summary', {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'cf-connecting-ip': '203.0.113.80' },
      body: JSON.stringify({ key: '' }),
    }),
    env,
  });
  for (let i = 0; i < 120; i += 1) assert.equal((await send()).status, 401, `request ${i + 1}`);
  const blocked = await send();
  assert.equal(blocked.status, 429);
  assert.equal((await blocked.json()).error, 'rate_limited');
  assert.ok(Number(blocked.headers.get('retry-after')) >= 1);
});

test('the daily goal is returned from the profile and clamps to a valid range', () => {
  const withGoal = buildSummary({ name: 'Parth', daily_goal_minutes: 95 }, [GAME], [], 0, NOW);
  assert.equal(withGoal.dailyGoalMinutes, 95);
  assert.equal(withGoal.profile.dailyGoalMinutes, 95);
  const off = buildSummary({ name: 'Parth' }, [GAME], [], 0, NOW);
  assert.equal(off.dailyGoalMinutes, 0);
  assert.equal(off.profile.dailyGoalMinutes, 0);
  const high = buildSummary({ name: 'Parth', daily_goal_minutes: 9000 }, [GAME], [], 0, NOW);
  assert.equal(high.dailyGoalMinutes, 1440);
});

test('a rule matches by exe and path pattern, and an undo tombstone brings the app back', () => {
  const games = [
    { id: 'g1', name: 'Some App', source: 'Other', exe: 'someapp.exe', path_pattern: '*\\users\\*\\appdata\\local\\someapp\\app-*\\someapp.exe' },
    { id: 'g2', name: 'Other App', source: 'Other', exe: 'other.exe', path_pattern: '*\\program files\\other\\other.exe' },
  ];
  const sessions = [
    { game_id: 'g1', started_at: '2026-12-16T09:00:00Z', seconds: 600 },
    { game_id: 'g2', started_at: '2026-12-16T09:10:00Z', seconds: 300 },
  ];
  const rule = {
    exe: 'someapp.exe',
    pathPattern: '*\\users\\*\\appdata\\local\\someapp\\app-*\\someapp.exe',
    name: 'Renamed App',
    deleted: false,
    updated: 100,
  };
  const hidden = buildSummary({ name: 'Parth' }, games, sessions, 0, NOW, [rule]);
  assert.equal(hidden.totalSeconds, 300);
  assert.deepEqual(hidden.games.map((game) => game.name), ['Other App']);

  const undone = buildSummary({ name: 'Parth' }, games, sessions, 0, NOW, [
    { ...rule, deleted: true, updated: 200 },
  ]);
  assert.equal(undone.totalSeconds, 900);
  assert.equal(undone.games.length, 2);
});

test('the summary exposes the latest device upload time and ignores bad values', () => {
  const fresh = buildSummary({ name: 'Parth' }, [GAME], [], 0, NOW, [], '', undefined, '2026-12-16T11:30:00Z');
  assert.equal(fresh.lastUpdated, '2026-12-16T11:30:00.000Z');
  assert.equal(buildSummary({ name: 'Parth' }, [GAME], [], 0, NOW).lastUpdated, null);
  assert.equal(
    buildSummary({ name: 'Parth' }, [GAME], [], 0, NOW, [], '', undefined, 'not-a-date').lastUpdated,
    null,
  );
});

test('the summary response reads devices.last_seen and still loads when devices fail', async () => {
  const originalFetch = globalThis.fetch;
  const request = () => new Request('https://example.test/api/summary', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ key: 'test key', tzOffset: 0, timeZone: 'UTC' }),
  });
  const env = { SUPABASE_URL: 'https://example.test', SUPABASE_SERVICE_KEY: 'key' };
  try {
    let deviceCalls = 0;
    globalThis.fetch = async (url) => {
      const target = String(url);
      const reply = (rows, status = 200) => new Response(JSON.stringify(rows), { status });
      if (target.includes('/profiles?')) return reply([{ id: 'p1', name: 'Parth' }]);
      if (target.includes('/devices?')) {
        deviceCalls += 1;
        return reply([{ last_seen: '2026-12-16T10:15:00.123456+00:00' }]);
      }
      return reply([]);
    };
    const first = await onRequest({ request: request(), env });
    assert.equal(first.status, 200);
    assert.equal((await first.json()).lastUpdated, '2026-12-16T10:15:00.123Z');
    assert.ok(deviceCalls >= 1);

    globalThis.fetch = async (url) => {
      const target = String(url);
      if (target.includes('/profiles?')) return new Response(JSON.stringify([{ id: 'p1', name: 'Parth' }]), { status: 200 });
      if (target.includes('/devices?')) return new Response('{}', { status: 500 });
      return new Response('[]', { status: 200 });
    };
    const second = await onRequest({ request: request(), env });
    assert.equal(second.status, 200);
    assert.equal((await second.json()).lastUpdated, null);
  } finally {
    globalThis.fetch = originalFetch;
  }
});
