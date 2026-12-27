// Tests for active input vs recorded time in the web summary and upload path.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { buildSummary } from '../web/functions/api/summary.js';

const readWeb = (path) => readFileSync(new URL(`../web${path}`, import.meta.url), 'utf8');

const profile = { name: 'Player', daily_goal_minutes: 0 };
const games = [{ id: 1, name: 'Hades II', source: 'Steam' }];
const sessions = [
  {
    id: 's1',
    game_id: 1,
    started_at: '2026-12-21T10:00:00Z',
    ended_at: '2026-12-21T11:00:00Z',
    seconds: 3600,
  },
];

test('summary reports active seconds next to recorded seconds from real rows', () => {
  const now = Date.parse('2026-12-21T12:00:00Z');
  const withActive = buildSummary(
    profile,
    games,
    sessions,
    0,
    now,
    [],
    'UTC',
    undefined,
    null,
    new Map([['s1', 2400]]),
  );
  assert.equal(withActive.totalSeconds, 3600);
  assert.equal(withActive.totalActiveSeconds, 2400);
  assert.equal(withActive.activeSessionCount, 1);
  assert.equal(withActive.weekSessions[0].activeSeconds, 2400);
  assert.equal(withActive.recap.week.totalSeconds, 3600);

  const without = buildSummary(profile, games, sessions, 0, now, [], 'UTC');
  assert.equal(without.totalActiveSeconds, 0);
  assert.equal(without.activeSessionCount, 0);
  assert.equal(without.weekSessions[0].activeSeconds, undefined);
  // Old summaries keep their exact shape when there is no active data.
  assert.deepEqual(without.weekSessions[0], {
    game: 'Hades II',
    source: 'Steam',
    startedAt: '2026-12-21T10:00:00.000Z',
    endedAt: '2026-12-21T11:00:00.000Z',
    seconds: 3600,
  });
});

test('active seconds are capped at recorded seconds and never invented', () => {
  const now = Date.parse('2026-12-21T12:00:00Z');
  const capped = buildSummary(
    profile,
    games,
    sessions,
    0,
    now,
    [],
    'UTC',
    undefined,
    null,
    new Map([['s1', 999999]]),
  );
  assert.equal(capped.totalActiveSeconds, 3600);
  assert.equal(capped.weekActiveSeconds, 3600);
  assert.equal(capped.weekSessions[0].activeSeconds, 3600);
});

test('the upload path sends activeSeconds into its own optional table', () => {
  const upload = readWeb('/functions/api/upload.js');
  assert.match(upload, /session_active\?on_conflict=session_id/);
  assert.match(upload, /activeRows\.set/);
  assert.match(upload, /Math\.min\(seconds, rawActive\)/);
});

test('the active table migration creates a table only and never alters columns', () => {
  const sql = readWeb('/supabase/session-active.sql');
  assert.match(sql, /create table if not exists gamehours\.session_active/i);
  assert.doesNotMatch(sql, /alter\s+table/i);
  assert.match(sql, /active_seconds integer not null/i);
});

test('the dashboard shows active time next to recorded time in Insights', () => {
  const html = readWeb('/dashboard.html');
  assert.match(html, /id="active-panel"/);
  const js = readWeb('/js/insights.js');
  assert.match(js, /renderActive\(/);
  assert.match(js, /Active input time vs recorded time/);
  assert.match(js, /export function activeSplit/);
});

test('web dashboard shows a side-by-side recorded and active input table with clear labels', async () => {
  const { activeTableRows } = await import('../web/js/insights.js');
  const summary = {
    weekSessions: [
      { game: 'Hades II', startedAt: '2026-12-21T10:00:00Z', seconds: 3600, activeSeconds: 2400 },
      { game: 'Celeste', startedAt: '2026-12-22T10:00:00Z', seconds: 1800 },
    ],
  };
  const rows = activeTableRows(summary);
  assert.equal(rows.length, 2);
  assert.equal(rows[0].game, 'Celeste', 'newest first');
  assert.equal(rows[0].active, null, 'missing active time is not invented');
  assert.equal(rows[1].recorded, 3600);
  assert.equal(rows[1].active, 2400);
  const js = readWeb('/js/insights.js');
  assert.match(js, /export function activeTableRows/);
  assert.match(js, /Recorded \(full session time\)/);
  assert.match(js, /Active input \(keyboard or mouse\)/);
  assert.match(js, /Not recorded yet/);
  const css = readWeb('/css/extras.css');
  assert.match(css, /\.active-table/);
  assert.match(css, /overflow-wrap: anywhere/);
  const sessions = readFileSync(new URL('../src/ui/sessions.rs', import.meta.url), 'utf8');
  assert.match(sessions, /"RECORDED"/);
  assert.match(sessions, /Recorded = full session time\. Active input = time with keyboard or mouse input/);
  assert.match(sessions, /Active \{\}/);
  assert.doesNotMatch(sessions, /"PLAYED"/);
});
