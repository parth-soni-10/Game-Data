// Help centre hub and topic pages.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import { SITEMAP_PAGES } from '../scripts/stamp-sitemap.mjs';
const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const pages = [
  ['web/help.html', '/help', 'Game Hours help centre: detection, privacy and updates'],
  ['web/help/export.html', '/help/export', 'Export and backup Game Hours data: JSON, CSV and full export'],
  ['web/help/web-dashboard.html', '/help/web-dashboard', 'Web dashboard help: sign in, sync, manual sessions'],
  ['web/help/pairing.html', '/help/pairing', 'Device pairing help: encrypted invites and revoke'],
  ['web/help/updates.html', '/help/updates', 'Game Hours updates help: stable channel, automatic install'],
];
test('the help centre and every topic page exist with real navigation, metadata and breadcrumbs', () => {
  for (const [file, route, title] of pages) {
    assert.ok(existsSync(new URL('../' + file, import.meta.url)), file);
    const html = read(file);
    assert.match(html, new RegExp('<title>' + title + '</title>'));
    assert.match(html, new RegExp('<link rel="canonical" href="https://gamehours.pages.dev' + route + '">'));
    assert.match(html, /<meta name="description" content="[^"]{130,160}">/);
    assert.match(html, /<nav class="nav" aria-label="Main">[\s\S]*href="\/help" aria-current="page"/);
    assert.match(html, /<a href="\/help" aria-current="page">Help centre<\/a>/);
    assert.match(html, /<nav class="crumbs" aria-label="Breadcrumb">/);
    assert.match(html, /"@type": "WebPage"/);
    assert.match(html, /"@type": "BreadcrumbList"/);
    const loc = 'https://gamehours.pages.dev' + route;
    assert.ok(SITEMAP_PAGES.some((entry) => entry.loc === loc && entry.file === file), 'sitemap ' + file);
  }
});
test('the hub covers each required topic with real pages and links every public footer to the help centre', () => {
  const hub = read('web/help.html');
  for (const link of ['/help/why-is-my-playtime-wrong', '/privacy', '/help/what-leaves-my-pc', '/help/export', '/help/web-dashboard', '/help/pairing', '/help/updates', '/guides']) {
    assert.ok(hub.includes('href="' + link + '"'), 'hub missing ' + link);
  }
  for (const page of ['web/index.html', 'web/about.html', 'web/privacy.html', 'web/contact.html', 'web/changelog.html', 'web/help/why-is-my-playtime-wrong.html']) {
    assert.match(read(page), /href="\/help">Help centre<\/a>/, page + ' footer');
  }
  assert.match(read('web/help/export.html'), /sessions-export-\*\.json/);
  assert.match(read('web/help/export.html'), /pre-restore-\*\.db/);
  assert.match(read('web/help/web-dashboard.html'), /local-only mode/i);
  assert.match(read('web/help/pairing.html'), /X25519/);
  assert.match(read('web/help/pairing.html'), /5 minutes/);
  assert.match(read('web/help/updates.html'), /gamehours\.previous\.exe/);
  assert.match(read('web/help/updates.html'), /no beta or preview builds/);
  const pairing = read('src/ui/settings.rs');
  assert.match(pairing, /5 MINUTES/);
  assert.match(read('src/updater.rs'), /gamehours\.previous\.exe|PREVIOUS_EXE_NAME/);
});
