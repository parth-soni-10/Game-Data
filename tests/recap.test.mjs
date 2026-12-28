// Tests for the Week / Month / Year recap builder in web/functions/lib/recap.js.
import test from 'node:test';
import assert from 'node:assert/strict';
import { buildRecap, buildRecapPeriod } from '../web/functions/lib/recap.js';

const NOW = Date.parse('2026-12-16T12:00:00Z');
const DEC_ANCHOR = Math.floor(Date.UTC(2026, 11, 16) / 86400000);
const GAMES = [
  { id: 'g1', name: 'Scary Game', source: 'Steam', poster_url: 'https://images.igdb.com/igdb/image/upload/t_cover_big_2x/aaa.jpg', artwork_url: 'https://images.igdb.com/igdb/image/upload/t_1080p/bbb.jpg', igdb_id: 11 },
  { id: 'g2', name: 'Cozy Game', source: 'Xbox', poster_url: '', artwork_url: '', igdb_id: null },
];

function rows() {
  return [
    { game_id: 'g1', started_at: '2026-12-01T10:00:00Z', ended_at: '2026-12-01T12:00:00Z', seconds: 7200, rating: 5, finished: true },
    { game_id: 'g1', started_at: '2026-12-14T20:00:00Z', ended_at: '2026-12-14T21:00:00Z', seconds: 3600, rating: null, finished: false },
    { game_id: 'g2', started_at: '2026-12-14T21:00:00Z', ended_at: '2026-12-14T23:00:00Z', seconds: 7200, rating: 3, finished: false },
    { game_id: 'g2', started_at: '2026-11-10T10:00:00Z', ended_at: '2026-11-10T11:40:00Z', seconds: 6000, rating: 4, finished: false },
  ];
}

test('a monthly recap uses real totals, entries, posters and the busiest day', () => {
  const recap = buildRecap(GAMES, rows(), 0, NOW, '2026-12-16');
  const month = recap.month;
  assert.equal(month.label, 'December 2026');
  assert.equal(month.totalSeconds, 18000);
  assert.equal(month.gamesPlayed, 2);
  assert.equal(month.finished, 1, 'one game was marked finished, not every session');
  assert.equal(month.averageRating, 4);
  assert.equal(month.ratedCount, 2);
  assert.equal(month.previousSeconds, 6000);
  assert.equal(month.changePercent, 200);
  assert.equal(month.games[0].name, 'Scary Game');
  assert.equal(month.games[0].posterUrl.includes('t_cover_big_2x'), true);
  assert.equal(month.games[1].name, 'Cozy Game');
  assert.equal(month.buckets.length, 31);
  assert.equal(month.buckets[13].seconds, 10800);
  assert.equal(month.busiest.date, '2026-12-14');
  assert.equal(month.busiest.seconds, 10800);
  assert.equal(month.heroArtUrl.includes('t_1080p'), true);
});

test('Week, Month and Year stay inside their own calendar periods', () => {
  const recap = buildRecap(GAMES, rows(), 0, NOW, '2026-12-16');
  assert.equal(recap.week.label, 'Dec 14 – 20, 2026');
  assert.equal(recap.week.totalSeconds, 10800);
  assert.equal(recap.week.buckets.length, 7);
  assert.equal(recap.week.gamesPlayed, 2);

  assert.equal(recap.year.label, '2026');
  assert.equal(recap.year.totalSeconds, 24000, 'the year includes November and December');
  assert.equal(recap.year.buckets.length, 12);
  assert.equal(recap.year.buckets[11].seconds, 18000);
  assert.equal(recap.year.buckets[10].seconds, 6000);
  assert.equal(recap.year.buckets[9].seconds, 0);
  assert.equal(recap.year.finished, 1, 'only Scary Game has a finished entry');
});

test('an empty period has no invented ratings or finished games', () => {
  const recap = buildRecap(GAMES, [], 0, NOW, '2026-12-16');
  for (const period of [recap.week, recap.month, recap.year]) {
    assert.equal(period.hasSessions, false);
    assert.equal(period.totalSeconds, 0);
    assert.equal(period.gamesPlayed, 0);
    assert.equal(period.finished, 0);
    assert.equal(period.averageRating, null);
    assert.equal(period.ratedCount, 0);
    assert.equal(period.changePercent, null);
    assert.equal(period.busiest, null);
  }
});

test('a month with no previous play time says there is no percentage', () => {
  const single = [
    { game_id: 'g1', started_at: '2026-12-02T10:00:00Z', ended_at: '2026-12-02T11:00:00Z', seconds: 3600 },
  ];
  const month = buildRecapPeriod(GAMES, single, 'month', DEC_ANCHOR, 0, NOW);
  assert.equal(month.totalSeconds, 3600);
  assert.equal(month.previousSeconds, 0);
  assert.equal(month.changePercent, null);
  assert.equal(month.averageRating, null);
});

test('period games are sorted by time in that period, with a name tie-break', () => {
  const games = [
    { id: 'g1', name: 'Long Game', source: 'Steam' },
    { id: 'g2', name: 'Short Game', source: 'Steam' },
    { id: 'g3', name: 'Tie B', source: 'Steam' },
    { id: 'g4', name: 'Tie A', source: 'Steam' },
  ];
  const sessions = [
    { game_id: 'g1', started_at: '2026-12-05T10:00:00Z', ended_at: '2026-12-05T10:15:00Z', seconds: 900 },
    { game_id: 'g2', started_at: '2026-12-05T11:00:00Z', ended_at: '2026-12-05T11:05:00Z', seconds: 300 },
    { game_id: 'g3', started_at: '2026-12-05T12:00:00Z', ended_at: '2026-12-05T12:10:00Z', seconds: 600 },
    { game_id: 'g4', started_at: '2026-12-05T13:00:00Z', ended_at: '2026-12-05T13:10:00Z', seconds: 600 },
  ];
  const month = buildRecapPeriod(games, sessions, 'month', DEC_ANCHOR, 0, NOW);
  assert.deepEqual(
    month.games.map((game) => [game.name, game.seconds]),
    [['Long Game', 900], ['Tie A', 600], ['Tie B', 600], ['Short Game', 300]],
  );
});

test('period game cards keep the status, dates and half-star review fields', () => {
    const games = [{
      id: 'g1', name: 'Hades II', source: 'Steam',
      status: 'completed', started_on: '2026-12-01', finished_on: '2026-12-20',
      half_stars: 9, verdict: 'Great bosses', notes: 'Finish it',
    }];
    const month = buildRecapPeriod(
      games,
      [{ game_id: 'g1', started_at: '2026-12-05T10:00:00Z', ended_at: '2026-12-05T11:00:00Z', seconds: 3600 }],
      'month',
      DEC_ANCHOR,
      0,
      NOW,
    );
    assert.equal(month.games[0].status, 'completed');
    assert.equal(month.games[0].startedOn, '2026-12-01');
    assert.equal(month.games[0].finishedOn, '2026-12-20');
    assert.equal(month.games[0].halfStars, 9);
    assert.equal(month.games[0].verdict, 'Great bosses');
    assert.equal(month.games[0].notes, 'Finish it');
  });

test('the anchor moves Week, Month and Year together and previous labels are right', () => {
  const recap = buildRecap(GAMES, rows(), 0, NOW, '2026-11-10');
  assert.equal(recap.month.label, 'November 2026');
  assert.equal(recap.month.totalSeconds, 6000);
  assert.equal(recap.month.previousLabel, 'October');
  assert.equal(recap.year.totalSeconds, 24000, 'the year includes both November and December');
  const week = buildRecapPeriod(GAMES, rows(), 'week', DEC_ANCHOR, 0, NOW);
  assert.equal(week.previousLabel, 'last week');
});

test('bad values and unknown extra fields never reach the stats', () => {
  const retiredKey = ['mo', 'ods'].join('');
  const messy = [
    {
      game_id: 'g1',
      started_at: '2026-12-05T10:00:00Z',
      ended_at: '2026-12-05T11:00:00Z',
      seconds: 3600,
      rating: 9,
      [retiredKey]: ['scary'],
      finished: 'yes',
    },
  ];
  const month = buildRecapPeriod(GAMES, messy, 'month', DEC_ANCHOR, 0, NOW);
  assert.equal(month.ratedCount, 0);
  assert.equal(month.averageRating, null);
  assert.equal(month.finished, 0);
  assert.equal(Object.hasOwn(month, retiredKey), false);
});
