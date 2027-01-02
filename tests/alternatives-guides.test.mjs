// Tests for the per-rival alternative pages (item 70) and install guides (item 73).
// Run with: node --test tests/alternatives-guides.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { SITEMAP_PAGES } from '../scripts/stamp-sitemap.mjs';

const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const exists = (path) => existsSync(new URL('../' + path, import.meta.url));
const data = JSON.parse(read('web/data/compare.json'));
const sitemap = read('web/sitemap.xml');
const llms = read('web/llms.txt');
const esc = (v) => String(v ?? '').replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;').replace(/"/g, '&quot;').replace(/'/g, '&#39;');

test('every rival has a real alternative page built from the checked comparison data', () => {
  assert.equal(data.rivals.length, 13);
  const index = read('web/alternatives.html');
  assert.match(index, /<h1>Game Hours alternatives<\/h1>/);
  assert.ok(index.includes('Facts checked <time datetime="' + data.checked + '">'));
  assert.ok(index.includes('"dateModified": "' + data.checked + '"'));
  const failures = new Map((data.failures || []).map((failure) => [failure.id, failure]));
  for (const rival of data.rivals) {
    const file = 'web/alternatives/' + rival.id + '.html';
    assert.ok(exists(file), file + ' exists');
    const html = read(file);
    assert.match(html, new RegExp('<link rel="canonical" href="https://gamehours.pages.dev/alternatives/' + rival.id + '">'));
    assert.match(html, new RegExp('<h1>' + rival.name.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + ' alternative<\\/h1>'));
    assert.ok(html.includes('Facts checked <time datetime="' + rival.checked + '">'), rival.id + ' checked date');
    assert.ok(html.includes('"dateModified": "' + rival.checked + '"'), rival.id + ' dateModified');
    assert.ok(html.includes(esc(rival.platforms)), rival.id + ' platforms');
    assert.ok(html.includes(esc(rival.price)), rival.id + ' price');
    assert.ok(html.includes(esc(rival.tracking)), rival.id + ' tracking');
    assert.ok(html.includes(esc(rival.launcher)), rival.id + ' launcher');
    assert.ok(html.includes(esc(data.baseline.tracking)), rival.id + ' baseline');
    for (const source of rival.sources || []) assert.ok(html.includes(esc(source.url)), rival.id + ' source ' + source.url);
    for (const win of rival.wins || []) assert.ok(html.includes(esc(win.text)), rival.id + ' rival win');
    const failure = failures.get(rival.id);
    if (failure) {
      assert.ok(html.includes('The last refresh could not check ' + esc(rival.name)), rival.id + ' failure notice');
      assert.ok(html.includes('keeps the last successful check from'), rival.id + ' failure keeps last check');
    } else {
      assert.doesNotMatch(html, /The last refresh could not check/, rival.id + ' has no failure notice');
    }
    assert.match(html, /<a href="\/compare">Full comparison table<\/a>/);
    assert.match(html, /<a href="\/alternatives" aria-current="page">Alternatives<\/a>/);
    assert.match(html, /Made by Parth and Aaradhya/);
    assert.ok(index.includes('href="/alternatives/' + rival.id + '"'), rival.id + ' linked in alternatives index');
    assert.ok(index.includes('<a href="/alternatives/' + rival.id + '">' + esc(rival.name) + ' alternative</a>'), rival.id + ' named in alternatives index');
    assert.ok(index.includes('<p>Checked ' + rival.checked + '</p>'), rival.id + ' checked date in alternatives index');
    assert.match(sitemap, new RegExp('<loc>https://gamehours.pages.dev/alternatives/' + rival.id + '</loc>'));
    assert.ok(SITEMAP_PAGES.some((entry) => entry.loc === 'https://gamehours.pages.dev/alternatives/' + rival.id && entry.file === file));
  }
  assert.match(read('web/compare.html'), /<a href="\/alternatives">Alternatives<\/a>/);
  assert.match(sitemap, /<loc>https:\/\/gamehours.pages.dev\/alternatives<\/loc>/);
  assert.match(llms, /\[Alternatives\]\(https:\/\/gamehours.pages.dev\/alternatives\)/);
});

test('the two install guides are linked from help, footer, sitemap and use real steps and facts', () => {
  const index = read('web/guides.html');
  const track = read('web/guides/how-to-track-playtime-on-windows.html');
  const steam = read('web/guides/steam-playtime-is-wrong.html');
  const help = read('web/help/why-is-my-playtime-wrong.html');
  for (const [file, html, canonical] of [
    ['web/guides.html', index, '/guides'],
    ['web/guides/how-to-track-playtime-on-windows.html', track, '/guides/how-to-track-playtime-on-windows'],
    ['web/guides/steam-playtime-is-wrong.html', steam, '/guides/steam-playtime-is-wrong'],
  ]) {
    assert.ok(exists(file), file + ' exists');
    assert.match(html, new RegExp('<link rel="canonical" href="https://gamehours.pages.dev' + canonical + '">'));
    assert.match(html, /<a href="\/guides" aria-current="page">Guides<\/a>/);
    assert.match(html, /Made by Parth and Aaradhya/);
    assert.match(html, /<meta name="description" content="[^"]{130,160}">/);
    assert.ok(sitemap.includes('<loc>https://gamehours.pages.dev' + canonical + '</loc>'), file + ' sitemap');
    assert.ok(SITEMAP_PAGES.some((entry) => entry.loc === 'https://gamehours.pages.dev' + canonical && entry.file === file), file + ' stamper');
  }
  assert.match(help, /href="\/guides\/how-to-track-playtime-on-windows"/);
  assert.match(help, /href="\/guides\/steam-playtime-is-wrong"/);
  assert.match(help, /<a href="\/guides">Guides<\/a>/);
  assert.match(index, /href="\/guides\/how-to-track-playtime-on-windows"/);
  assert.match(index, /href="\/guides\/steam-playtime-is-wrong"/);
  assert.match(track, /gamehours-windows-x64\.exe/);
  assert.match(track, /no installer, Python runtime, webview or admin rights/);
  assert.match(track, /checks running programs once a second/);
  assert.match(track, /pauses recording after 5 minutes/);
  assert.match(track, /closed and flagged for Undo/);
  assert.match(track, /%APPDATA%\\GameHours/);
  assert.match(track, /GAMEHOURS_HOME/);
  assert.match(track, /sessions\.db/);
  assert.match(track, /href="\/open-source"/);
  assert.ok(track.includes('/assets/img/shots/dashboard-desktop-light-2026-12-20.webp'));
  assert.match(track, /width="1280" height="800"/);
  assert.match(steam, /does not edit Steam hours/);
  assert.match(steam, /5 minutes without keyboard or mouse input/);
  assert.match(steam, /30 minutes is auto-closed/);
  assert.match(steam, /longer than 60 seconds/);
  assert.match(steam, /href="\/guides\/how-to-track-playtime-on-windows"/);
  assert.match(steam, /href="\/help\/why-is-my-playtime-wrong"/);
  assert.match(llms, /\[Guides\]\(https:\/\/gamehours.pages.dev\/guides\)/);
  assert.ok(exists('web/assets/img/shots/dashboard-desktop-light-2026-12-20.webp'));
  assert.ok(exists('web/assets/img/shots/dashboard-desktop-dark-2026-12-20.webp'));
});
