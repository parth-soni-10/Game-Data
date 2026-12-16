// Tests for the dashboard summary builder in web/functions/api/summary.js.
// Run with: node --test tests/summary-api.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { buildSummary } from '../web/functions/api/summary.js';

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
