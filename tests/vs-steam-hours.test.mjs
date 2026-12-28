// Tests for the measured Game Hours vs Steam hours page.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { SITEMAP_PAGES } from '../scripts/stamp-sitemap.mjs';
const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const page = read('web/guides/game-hours-vs-steam-hours.html');
const detector = read('src/detector.rs');
const upload = read('src/upload.rs');
test('the Steam hours page publishes only measured engine values and marks Steam live data not checked', () => {
  assert.match(page, /<title>Game Hours vs Steam hours: measured examples<\/title>/);
  assert.match(page, /<h1>Game Hours vs Steam hours<\/h1>/);
  assert.match(page, /<link rel="canonical" href="https:\/\/gamehours\.pages\.dev\/guides\/game-hours-vs-steam-hours">/);
  assert.match(page, /<meta name="description" content="[^"]{130,160}">/);
  assert.match(page, /10 seconds recorded/);
  assert.match(page, /20 seconds recorded/);
  assert.match(page, /7,210 s/);
  assert.match(page, /away_auto_pause_uses_the_configured_limit_and_resumes_on_input/);
  assert.match(page, /sleep_hibernate_and_lid_close_trim_sessions_honestly/);
  assert.match(page, /offline_session_stays_queued_and_is_sent_at_next_start/);
  assert.match(page, /not checked/);
  assert.match(detector, /fn away_auto_pause_uses_the_configured_limit_and_resumes_on_input/);
  assert.match(detector, /fn sleep_hibernate_and_lid_close_trim_sessions_honestly/);
  assert.match(upload, /fn offline_session_stays_queued_and_is_sent_at_next_start/);
  assert.match(detector, /"10s after input returned only; away gap excluded"/);
  assert.match(detector, /"10s before sleep plus 10s after wake"/);
});
test('the comparison page is linked from guides, help, llms, sitemap and the section index', () => {
  const loc = 'https://gamehours.pages.dev/guides/game-hours-vs-steam-hours';
  assert.match(read('web/guides.html'), /href="\/guides\/game-hours-vs-steam-hours"/);
  assert.match(read('web/guides/steam-playtime-is-wrong.html'), /href="\/guides\/game-hours-vs-steam-hours"/);
  assert.match(read('web/sitemap.xml'), new RegExp('<loc>' + loc + '</loc>'));
  assert.ok(SITEMAP_PAGES.some((entry) => entry.loc === loc && entry.file === 'web/guides/game-hours-vs-steam-hours.html'));
  assert.ok(read('web/llms.txt').includes(loc));
  assert.match(page, /Made by Parth and Aaradhya/);
});
