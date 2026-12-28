// Web-side checks for real statuses with dates, half-star reviews and the
// weekday by hour heatmap on the dashboard.
// Run with: node --test tests/game-details.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';

const root = new URL('../', import.meta.url);
const read = (path) => readFileSync(new URL(path, root), 'utf8');

test('game details migration is create-only, optional and granted only to the service role', () => {
  const path = 'web/supabase/game-details.sql';
  assert.ok(existsSync(new URL(path, root)));
  const sql = read(path);
  assert.match(sql, /create table if not exists gamehours\.game_details/i);
  assert.doesNotMatch(sql, /alter table[\s\S]*add column/i);
  for (const column of ['status text', 'started_on date', 'finished_on date', 'half_stars smallint', 'verdict text', 'notes text']) {
    assert.ok(sql.includes(column), 'missing column ' + column);
  }
  assert.match(sql, /primary key \(profile_id, game_id\)/i);
  assert.match(sql, /grant select, insert, update, delete on gamehours\.game_details to service_role/i);
  assert.match(sql, /revoke all on gamehours\.game_details from anon, authenticated/i);
});

test('the desktop upload carries gameDetails for statuses and reviews and the helper help page lists them', () => {
  const upload = read('src/upload.rs');
  assert.match(upload, /"gameDetails": game_details,/);
  assert.match(upload, /payload_carries_game_details_and_skips_private_titles/);
  const transparency = read('src/transparency.rs');
  for (const field of ['gameDetails[].name', 'gameDetails[].status', 'gameDetails[].startedOn', 'gameDetails[].finishedOn', 'gameDetails[].halfStars', 'gameDetails[].verdict', 'gameDetails[].notes']) {
    assert.ok(transparency.includes(field), 'missing transparency field ' + field);
  }
  const help = read('web/help/what-leaves-my-pc.html');
  assert.match(help, /<h3>Game details<\/h3>/);
  assert.match(help, /gameDetails\[\]\.halfStars/);
  assert.match(help, /gameDetails\[\]\.notes/);
  assert.match(help, /Game tags, manual entries, library views and watchlist/);
});

test('upload and summary read and write game_details without breaking older databases', () => {
  const upload = read('web/functions/api/upload.js');
  assert.match(upload, /async function saveGameDetails/);
  assert.match(upload, /game_details\?on_conflict=profile_id,game_id/);
  assert.match(upload, /hasGameDetails/);
  assert.match(upload, /game_id=not\.in\./);
  assert.match(upload, /cleanGameStatus/);
  const summary = read('web/functions/api/summary.js');
  assert.match(summary, /async function fetchGameDetails/);
  assert.match(summary, /game_details\?select=game_id,status,started_on,finished_on,half_stars,verdict,notes/);
  assert.match(summary, /buildHeatmap/);
  assert.match(summary, /heatmap,/);
  const recap = read('web/functions/lib/recap.js');
  assert.match(recap, /startedOn: date\(/);
  assert.match(recap, /halfStars:/);
});

test('dashboard markup, script and styles include the heatmap and game review surfaces', () => {
  const html = read('web/dashboard.html');
  assert.match(html, /<section class="recap-section recap-heatmap" id="play-rhythm" data-page-section="recap rhythm"/);
  assert.match(html, /id="play-heatmap" role="grid" aria-label="Play time by weekday and local hour"/);
  assert.match(html, /id="play-heatmap-empty" role="status" hidden/);
  assert.match(html, /class="heat-legend"/);
  const js = read('web/js/dashboard.js');
  const meta = read('web/js/dashboard-meta.js');
  assert.match(js, /renderPlayHeatmap\(/);
  assert.match(js, /appendGameMeta\(/);
  for (const token of ['function renderPlayHeatmap', 'function appendGameMeta', 'function gameStatusLine', 'function gameReviewLine', 'week-heatmap__cell', "prefix === 'poster-tile'", "add('review'"]) {
    assert.ok(meta.includes(token), 'dashboard-meta.js missing ' + token);
  }
  for (const selector of ['.recap-heatmap', '.week-heatmap {', '.week-heatmap__cell.is-level-4', '.poster-tile__review', '.game__meta']) {
    assert.ok(html.includes(selector), 'dashboard.html styles missing ' + selector);
  }
});
