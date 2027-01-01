// Tests for the dashboard summary builder in web/functions/api/summary.js.
// Run with: node --test tests/summary-api.test.mjs
import test, { beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import { buildSummary, cleanDeviceList, fetchAll, onRequest, resetSummaryLimits } from '../web/functions/api/summary.js';
import { resetPosterCache } from '../web/functions/api/posters.js';

beforeEach(() => {
  resetSummaryLimits();
  resetPosterCache();
});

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

test('game statuses, dates and half-star reviews reach the games and period recap cards', () => {
    const games = [
      {
        id: 'g1',
        name: 'Hades II',
        source: 'Steam',
        status: 'completed',
        started_on: '2026-12-01',
        finished_on: '2026-12-20',
        half_stars: 9,
        verdict: 'Great bosses',
        notes: 'Finish the epilogue',
      },
      { id: 'g2', name: 'Odd Game', source: 'Other', status: 'nonsense', started_on: 'bad', half_stars: 99 },
    ];
    const sessions = [
      { game_id: 'g1', started_at: '2026-12-16T09:00:00Z', ended_at: '2026-12-16T10:00:00Z', seconds: 3600 },
    ];
    const summary = buildSummary({ name: 'Parth' }, games, sessions, 0, NOW);
    const hades = summary.games.find((game) => game.id === 'g1');
    assert.equal(hades.status, 'completed');
    assert.equal(hades.startedOn, '2026-12-01');
    assert.equal(hades.finishedOn, '2026-12-20');
    assert.equal(hades.halfStars, 9);
    assert.equal(hades.verdict, 'Great bosses');
    assert.equal(hades.notes, 'Finish the epilogue');
    const odds = summary.games.find((game) => game.id === 'g2');
    assert.equal(odds.status, '', 'unknown status is discarded');
    assert.equal(odds.startedOn, '', 'bad date is discarded');
    assert.equal(odds.halfStars, 10, 'score clamps to ten half-stars');
    const card = summary.recap.month.games.find((game) => game.name === 'Hades II');
    assert.equal(card.status, 'completed');
    assert.equal(card.finishedOn, '2026-12-20');
    assert.equal(card.halfStars, 9);
    assert.equal(card.verdict, 'Great bosses');
    assert.equal(card.notes, 'Finish the epilogue');
  });

  test('the weekday by hour heatmap uses real sessions, local timezone and ignores hidden apps', () => {
    const games = [
      { id: 'g1', name: 'Shown Game', source: 'Other' },
      { id: 'g2', name: 'Hidden App', source: 'Other' },
    ];
    const sessions = [
      { game_id: 'g1', started_at: '2026-12-14T09:30:00Z', ended_at: '2026-12-14T10:30:00Z', seconds: 3600 },
      { game_id: 'g1', started_at: '2026-12-15T23:00:00Z', ended_at: '2026-12-16T01:00:00Z', seconds: 7200 },
      { game_id: 'g2', started_at: '2026-12-14T12:00:00Z', ended_at: '2026-12-14T13:00:00Z', seconds: 3600 },
    ];
    const rule = { name: 'Hidden App', deleted: false, updated: 1 };
    const summary = buildSummary({ name: 'Parth' }, games, sessions, 0, NOW, [rule]);
    assert.equal(summary.heatmap.length, 7);
    assert.equal(summary.heatmap.every((row) => row.length === 24), true);
    assert.equal(summary.heatmap[0][9], 1800);
    assert.equal(summary.heatmap[0][10], 1800);
    assert.equal(summary.heatmap[1][23], 3600);
    assert.equal(summary.heatmap[2][0], 3600);
    assert.equal(summary.heatmap[0][12], 0, 'ignored app time stays out of the heatmap');
    const zoned = buildSummary(
      { name: 'Parth' },
      [GAME],
      [{ game_id: 'g1', started_at: '2026-12-14T14:00:00Z', ended_at: '2026-12-14T15:00:00Z', seconds: 3600 }],
      300,
      NOW,
      [],
      'America/New_York',
    );
    assert.equal(zoned.heatmap[0][9], 3600, 'New York EST puts 14:00 UTC at Monday 09:00');
  });

  test('the summary response merges game_details and still loads when that table is missing', async () => {
    const originalFetch = globalThis.fetch;
    const request = () => new Request('https://example.test/api/summary', {
      method: 'POST',
      headers: { 'content-type': 'application/json' },
      // Pin the recap anchor to the fixture month so this test does not depend on today's date.
      body: JSON.stringify({ key: 'test key', tzOffset: 0, timeZone: 'UTC', anchor: '2026-12-16' }),
    });
    const env = { SUPABASE_URL: 'https://example.test', SUPABASE_SERVICE_KEY: 'key' };
    const base = async (url) => {
      const target = String(url);
      const reply = (rows, status = 200) => new Response(JSON.stringify(rows), { status });
      if (target.includes('/profiles?')) return reply([{ id: 'p1', name: 'Parth' }]);
      if (target.includes('/games?')) return reply([{ id: 'g1', name: 'Hades II', source: 'Steam' }]);
      if (target.includes('/sessions?')) {
        return reply([{ game_id: 'g1', started_at: '2026-12-16T09:00:00Z', ended_at: '2026-12-16T10:00:00Z', seconds: 3600 }]);
      }
      return reply([]);
    };
    try {
      globalThis.fetch = async (url, init) => {
        if (String(url).includes('/game_details?')) {
          return new Response(JSON.stringify([{
            game_id: 'g1', status: 'finished', started_on: '2026-12-01', finished_on: '2026-12-16',
            half_stars: 8, verdict: 'Lovely', notes: 'One more run',
          }]), { status: 200 });
        }
        return base(url, init);
      };
      const first = await onRequest({ request: request(), env });
      assert.equal(first.status, 200);
      const body = await first.json();
      assert.equal(body.games[0].status, 'finished');
      assert.equal(body.games[0].halfStars, 8);
      assert.equal(body.games[0].verdict, 'Lovely');
      assert.equal(body.recap.month.games[0].halfStars, 8);
      assert.equal(body.heatmap[2][9], 3600);

      globalThis.fetch = async (url, init) => {
        if (String(url).includes('/game_details?')) return new Response('no table', { status: 404 });
        return base(url, init);
      };
      const second = await onRequest({ request: request(), env });
      assert.equal(second.status, 200);
      const without = await second.json();
      assert.equal(without.games[0].status ?? '', '');
      assert.equal(without.games[0].verdict ?? '', '');
    } finally {
      globalThis.fetch = originalFetch;
    }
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

test('missing game covers are fetched from Steam, cached in the database and custom art is kept', async () => {
  const originalFetch = globalThis.fetch;
  const games = [
    { id: 'g1', name: 'Euro Truck Simulator 2 Latest', source: 'Steam', poster_url: null, artwork_url: null, igdb_id: null },
    { id: 'g2', name: 'Unknown App', source: 'Other', poster_url: null, artwork_url: null, igdb_id: null },
    { id: 'g3', name: 'Custom Game', source: 'Other', poster_url: 'data:image/png;base64,AAAA', artwork_url: null, igdb_id: null },
  ];
  const patches = [];
  const searches = [];
  const env = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'key' };
  const request = () => new Request('https://gamehours.pages.dev/api/summary', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ key: 'test key', tzOffset: 0, timeZone: 'UTC' }),
  });
  try {
    globalThis.fetch = async (url, init = {}) => {
      const target = new URL(String(url));
      const method = (init.method || 'GET').toUpperCase();
      const reply = (rows, status = 200) => new Response(JSON.stringify(rows), { status });
      if (target.pathname.endsWith('/rest/v1/profiles')) return reply([{ id: 'p1', name: 'Parth' }]);
      if (target.pathname.endsWith('/rest/v1/games') && method === 'GET') return reply(games);
      if (target.pathname.endsWith('/rest/v1/games') && method === 'PATCH') {
        const id = target.searchParams.get('id').slice(3);
        const body = JSON.parse(init.body);
        patches.push({ id, body, query: target.search });
        const row = games.find((game) => game.id === id);
        if (row) Object.assign(row, body);
        return new Response(null, { status: 204 });
      }
      if (target.pathname.endsWith('/rest/v1/ignored_apps')) return reply([]);
      if (target.pathname.endsWith('/rest/v1/devices')) return reply([]);
      if (target.pathname.endsWith('/rest/v1/sessions')) {
        const range = String((init.headers && init.headers.range) || '0-999');
        if (!range.startsWith('0-')) return reply([]);
        return reply([{
          game_id: 'g1',
          started_at: '2026-12-16T09:00:00Z',
          ended_at: '2026-12-16T09:10:00Z',
          seconds: 600,
          rating: null,
          finished: false,
        }]);
      }
      if (target.hostname === 'store.steampowered.com') {
        const term = target.searchParams.get('term');
        searches.push(term);
        const items = term === 'Euro Truck Simulator 2'
          ? [{ type: 'app', id: 227300, name: 'Euro Truck Simulator 2', platforms: { windows: true } }]
          : [];
        return new Response(JSON.stringify({ items }), { status: 200 });
      }
      if (target.hostname === 'cdn.cloudflare.steamstatic.com') {
        return new Response('', { status: 200 });
      }
      return reply([]);
    };

    const first = await onRequest({ request: request(), env });
    assert.equal(first.status, 200);
    const body = await first.json();
    const covered = body.games.find((game) => game.id === 'g1');
    const missing = body.games.find((game) => game.id === 'g2');
    const custom = body.games.find((game) => game.id === 'g3');
    assert.equal(covered.posterUrl, 'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_600x900.jpg');
    assert.equal(covered.artworkUrl, 'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_hero.jpg');
    assert.equal(missing.posterUrl, '', 'a game with no real cover keeps the placeholder');
    assert.equal(custom.posterUrl, 'data:image/png;base64,AAAA', 'custom art is never replaced');
    assert.equal(patches.length, 1, 'only the game with a found cover is saved');
    assert.equal(patches[0].id, 'g1');
    assert.equal(patches[0].body.poster_url, covered.posterUrl);
    assert.equal(patches[0].body.igdb_id, 227300);
    assert.ok(patches[0].query.includes('poster_url=is.null'), 'the write never overwrites a cover set meanwhile');
    assert.ok(!searches.includes('Custom Game'), 'custom art skips the lookup');

    const searchCount = searches.length;
    const second = await onRequest({ request: request(), env });
    assert.equal(second.status, 200);
    const again = await second.json();
    assert.equal(again.games.find((game) => game.id === 'g1').posterUrl, covered.posterUrl);
    assert.equal(searches.length, searchCount, 'the cover lookup result is cached on the server');
    assert.equal(patches.length, 1, 'an existing cover is not saved again');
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

test('cleanDeviceList keeps real PCs and the web or phone device newest first and drops bad rows', () => {
  assert.deepEqual(cleanDeviceList(null), []);
  const list = cleanDeviceList([
    { id: 'secret-pc', name: 'Parth-PC', last_seen: '2026-12-16T10:00:00Z' },
    { id: 'secret-web', name: 'Game Hours Web', last_seen: '2026-12-16T11:00:00+00:00', key_hash: 'leak' },
    { name: 'Bad date', last_seen: 'not-a-date' },
    { name: '', last_seen: '2026-12-15T09:00:00Z' },
    null,
  ]);
  assert.deepEqual(list, [
    { name: 'Game Hours Web', kind: 'web', lastSeen: '2026-12-16T11:00:00.000Z' },
    { name: 'Parth-PC', kind: 'pc', lastSeen: '2026-12-16T10:00:00.000Z' },
    { name: 'PC', kind: 'pc', lastSeen: '2026-12-15T09:00:00.000Z' },
  ]);
  const many = Array.from({ length: 70 }, (_, index) => ({
    name: `PC ${index}`,
    last_seen: new Date(Date.UTC(2026, 0, 1, 0, index)).toISOString(),
  }));
  const capped = cleanDeviceList(many);
  assert.equal(capped.length, 50);
  assert.equal(capped[0].name, 'PC 69');
  assert.equal(JSON.stringify(list).includes('secret'), false);
  assert.equal(JSON.stringify(list).includes('leak'), false);
});

test('the summary response lists each synced PC and the web or phone device with its last sync time', async () => {
  const originalFetch = globalThis.fetch;
  const request = () => new Request('https://example.test/api/summary', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ key: 'test key', tzOffset: 0, timeZone: 'UTC' }),
  });
  const env = { SUPABASE_URL: 'https://example.test', SUPABASE_SERVICE_KEY: 'key' };
  try {
    let deviceQuery = '';
    globalThis.fetch = async (url) => {
      const target = String(url);
      const reply = (rows, status = 200) => new Response(JSON.stringify(rows), { status });
      if (target.includes('/profiles?')) return reply([{ id: 'p1', name: 'Parth' }]);
      if (target.includes('/devices?')) {
        deviceQuery = target;
        return reply([
          { id: 'device-secret', name: 'Parth-PC', last_seen: '2026-12-16T10:15:00+00:00' },
          { id: 'web-secret', name: 'Game Hours Web', last_seen: '2026-12-16T11:30:00+00:00' },
          { id: 'bad', name: 'Broken', last_seen: null },
        ]);
      }
      return reply([]);
    };
    const res = await onRequest({ request: request(), env });
    assert.equal(res.status, 200);
    const body = await res.json();
    assert.equal(body.lastUpdated, '2026-12-16T11:30:00.000Z');
    assert.deepEqual(body.devices, [
      { name: 'Game Hours Web', kind: 'web', lastSeen: '2026-12-16T11:30:00.000Z' },
      { name: 'Parth-PC', kind: 'pc', lastSeen: '2026-12-16T10:15:00.000Z' },
    ]);
    assert.match(deviceQuery, /devices\?select=id,name,last_seen/);
    const text = JSON.stringify(body);
    assert.doesNotMatch(text, /device-secret|web-secret|id":"web-secret/);

    globalThis.fetch = async (url) => {
      const target = String(url);
      if (target.includes('/profiles?')) return new Response(JSON.stringify([{ id: 'p1', name: 'Parth' }]), { status: 200 });
      if (target.includes('/devices?')) return new Response('{}', { status: 500 });
      return new Response('[]', { status: 200 });
    };
    const failed = await onRequest({ request: request(), env });
    const failedBody = await failed.json();
    assert.equal(failed.status, 200);
    assert.equal(failedBody.lastUpdated, null);
    assert.deepEqual(failedBody.devices, []);
  } finally {
    globalThis.fetch = originalFetch;
  }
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

test('game icons use the stored icon or a Steam capsule and reach the recap', () => {
  const steamPoster = 'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_600x900.jpg';
  const games = [
    { id: 'g1', name: 'Euro Truck Simulator 2 Latest', source: 'Steam', poster_url: steamPoster },
    {
      id: 'g2',
      name: 'Hades II',
      source: 'Steam',
      poster_url: 'data:image/png;base64,AAAA',
      icon_url: 'data:image/png;base64,BBBB',
    },
    { id: 'g3', name: 'Local Game', source: 'Other', poster_url: '', icon_url: 'javascript:alert(1)' },
  ];
  const sessions = [
    { game_id: 'g1', started_at: '2026-12-16T09:00:00Z', ended_at: '2026-12-16T10:00:00Z', seconds: 3600 },
    { game_id: 'g2', started_at: '2026-12-16T10:00:00Z', ended_at: '2026-12-16T10:30:00Z', seconds: 1800 },
    { game_id: 'g3', started_at: '2026-12-16T10:30:00Z', ended_at: '2026-12-16T10:45:00Z', seconds: 900 },
  ];
  const summary = buildSummary({ name: 'Parth' }, games, sessions, 0, NOW);
  const byName = Object.fromEntries(summary.games.map((game) => [game.name, game]));
  assert.equal(
    byName['Euro Truck Simulator 2 Latest'].iconUrl,
    'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/capsule_231x87.jpg',
  );
  assert.equal(byName['Hades II'].iconUrl, 'data:image/png;base64,BBBB');
  assert.equal(byName['Local Game'].iconUrl, '');
  const recapGame = summary.recap.month.games.find((game) => game.name === 'Euro Truck Simulator 2 Latest');
  assert.equal(
    recapGame.iconUrl,
    'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/capsule_231x87.jpg',
  );
});
