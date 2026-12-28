// Upload transparency panel and help page checks.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { SITEMAP_PAGES } from '../scripts/stamp-sitemap.mjs';

const root = new URL('../', import.meta.url);
const read = (path) => readFileSync(new URL(path, root), 'utf8');
const source = read('src/transparency.rs');
const page = read('web/help/what-leaves-my-pc.html');
const route = '/help/what-leaves-my-pc';

test('the website upload help page lists every field from the app transparency source', () => {
  const fields = [...source.matchAll(/field: "([^"]+)"/g)].map((match) => match[1]);
  assert.ok(fields.length >= 30, 'transparency source fields found');
  for (const field of fields) {
    assert.ok(page.includes(field), 'help page missing field ' + field);
  }
  for (const phrase of [
    'Local-only mode is off by default for new installs.',
    'nothing is sent to the Game Hours server',
    '/api/upload',
    'Raw account key',
    'Session tags, notes, counters and extra fields',
    'Screenshots, covers, logs, backups and trust log',
  ]) {
    assert.ok(page.includes(phrase), 'help page missing: ' + phrase);
  }
  assert.match(page, /<link rel="canonical" href="https:\/\/gamehours\.pages\.dev\/help\/what-leaves-my-pc">/);
  assert.match(page, /<h1>What leaves my PC\?<\/h1>/);
  assert.match(page, /<meta name="description" content="[^"]{130,160}">/);
  assert.match(page, /<nav class="crumbs" aria-label="Breadcrumb">/);
  assert.match(page, /"@type": "WebPage"/);
  assert.match(page, /"@type": "BreadcrumbList"/);
});

test('the app Settings panel and privacy page link the upload transparency help', () => {
  assert.match(read('src/ui/settings.rs'), /fn transparency_card/);
  assert.match(read('src/ui/settings.rs'), /crate::transparency::SENT_FIELDS/);
  assert.match(read('src/ui/settings.rs'), /crate::transparency::STAYS_LOCAL/);
  assert.match(read('src/ui/settings.rs'), /https:\/\/gamehours\.pages\.dev\/help\/what-leaves-my-pc/);
  assert.match(read('web/privacy.html'), /href="\/help\/what-leaves-my-pc"/);
});

test('the help page is linked in the sitemap and stamp list', () => {
  const loc = 'https://gamehours.pages.dev' + route;
  const sitemap = read('web/sitemap.xml');
  assert.match(sitemap, new RegExp('<loc>' + loc + '</loc>\\s*<lastmod>\\d{4}-\\d{2}-\\d{2}</lastmod>'));
  assert.deepEqual(
    SITEMAP_PAGES.find((entry) => entry.loc === loc),
    { loc, file: 'web/help/what-leaves-my-pc.html' },
  );
});
