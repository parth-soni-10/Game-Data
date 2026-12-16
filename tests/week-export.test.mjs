// Tests for the weekly export file builder in web/js/week-export.js.
// Run with: node --test tests/week-export.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { buildWeekExport, weekExportName, weekExportText } from '../web/js/week-export.js';

const SUMMARY = {
  weekStart: '2026-12-14',
  today: '2026-12-16',
  weekSeconds: 5400,
  weekSessions: [
    {
      game: 'Hollow Knight',
      source: 'Steam',
      startedAt: '2026-12-16T09:00:00.000Z',
      endedAt: '2026-12-16T09:30:00.000Z',
      seconds: 1800,
    },
    {
      game: 'Hades II',
      source: '',
      startedAt: '2026-12-14T08:00:00.000Z',
      endedAt: '2026-12-14T09:00:00.000Z',
      seconds: 3600,
    },
  ],
};

test('the weekly export has one small sorted JSON object', () => {
  const exported = buildWeekExport(SUMMARY);
  assert.equal(exported.app, 'Game Hours');
  assert.equal(exported.weekStart, '2026-12-14');
  assert.equal(exported.weekEnd, '2026-12-16');
  assert.equal(exported.weekSeconds, 5400);
  assert.equal(exported.sessions.length, 2);
  assert.equal(exported.sessions[0].game, 'Hades II');
  assert.equal(exported.sessions[1].game, 'Hollow Knight');
  assert.equal(exported.sessions[1].source, 'Steam');
  assert.equal(exported.sessions[1].seconds, 1800);

  const text = weekExportText(SUMMARY);
  assert.equal(text.endsWith('\n'), true);
  assert.deepEqual(JSON.parse(text), exported);
});

test('the export drops bad rows and uses a safe file name', () => {
  const exported = buildWeekExport({
    weekStart: '2026-12-14',
    today: '2026-12-16',
    weekSessions: [
      null,
      { game: 'Zero', startedAt: '2026-12-14T08:00:00.000Z', seconds: 0 },
      { game: 'No start', seconds: 600 },
      { game: 'Good', startedAt: '2026-12-14T10:00:00.000Z', seconds: '1200' },
    ],
  });
  assert.equal(exported.sessions.length, 1);
  assert.equal(exported.sessions[0].game, 'Good');
  assert.equal(exported.sessions[0].seconds, 1200);
  assert.equal(weekExportName(SUMMARY), 'gamehours-week-2026-12-14.json');
  assert.equal(weekExportName({ weekStart: '../bad' }), 'gamehours-week-export.json');
  assert.equal(weekExportName(null), 'gamehours-week-export.json');
  assert.deepEqual(buildWeekExport(null).sessions, []);
});
