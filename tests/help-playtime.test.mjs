// Public help page: "Why is my playtime wrong?"
// Run with: node --test tests/help-playtime.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { SITEMAP_PAGES } from '../scripts/stamp-sitemap.mjs';

const root = new URL('../', import.meta.url);
const read = (path) => readFileSync(new URL(path, root), 'utf8');
const pagePath = 'web/help/why-is-my-playtime-wrong.html';
const route = '/help/why-is-my-playtime-wrong';
const loc = `https://gamehours.pages.dev${route}`;

const footerPages = [
  'web/index.html',
  'web/about.html',
  pagePath,
  'web/help/what-leaves-my-pc.html',
  'web/contact.html',
  'web/privacy.html',
  'web/compare.html',
  'web/open-source.html',
  'web/burn-rate-calculator.html',
  'web/steam-backlog-calculator.html',
  'web/how-detection-works.html',
  'web/changelog.html',
  'web/login.html',
  'web/404.html',
  'web/leaderboard.html',
  'web/dashboard.html',
];

function footerOf(html) {
  const start = html.indexOf('<footer');
  assert.notEqual(start, -1, 'missing footer');
  const end = html.indexOf('</footer>', start);
  assert.notEqual(end, -1, 'unclosed footer');
  return html.slice(start, end);
}

test('the playtime help page exists with its own title, heading and canonical URL', () => {
  assert.ok(existsSync(new URL(pagePath, root)), 'help page file exists');
  const html = read(pagePath);
  assert.match(html, /<title>Why is my playtime wrong\? Game Hours playtime help<\/title>/);
  assert.match(html, /<h1>Why is my playtime wrong\?<\/h1>/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours\.pages\.dev\/help\/why-is-my-playtime-wrong">/);
  assert.match(html, /<meta name="description" content="[^"]{130,160}">/);
  assert.match(html, /<nav class="crumbs" aria-label="Breadcrumb">/);
  assert.match(html, /<script type="application\/ld\+json">[\s\S]*?"@type": "WebPage"[\s\S]*?"@type": "BreadcrumbList"/);
  assert.match(html, /<script src="\/js\/hashed\/suggest\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.match(html, /<script src="\/js\/hashed\/tooltip\.[0-9a-f]{12}\.js" defer><\/script>/);
});

test('the playtime help page states the real detection defaults from the app code', () => {
  const config = read('src/config.rs');
  const poll = Number(config.match(/poll_seconds:\s*(\d+)/)?.[1]);
  const grace = Number(config.match(/grace_seconds:\s*(\d+)/)?.[1]);
  const idle = Number(config.match(/idle_pause_seconds:\s*(\d+)/)?.[1]);
  const autoClose = Number(read('src/detector.rs').match(/AUTO_CLOSE_IDLE_SECONDS: i64 = (\d+)/)?.[1]);
  assert.equal(poll, 1, 'poll default in src/config.rs');
  assert.equal(grace, 60, 'grace default in src/config.rs');
  assert.equal(idle, 300, 'idle pause default in src/config.rs');
  assert.equal(autoClose, 1800, 'auto-close idle default in src/detector.rs');

  const html = read(pagePath);
  assert.match(html, /checks running programs once a second/);
  assert.match(html, new RegExp(`${grace} seconds at minimum`));
  assert.match(html, new RegExp(`${idle / 60} minutes by default`));
  assert.match(html, new RegExp(`closes the session after ${autoClose / 60} minutes`));
  assert.match(html, /under 2 minutes is dropped/);
  assert.match(html, /idle gap of 15 minutes or more/);
  assert.match(html, /Gaps of 6 hours to 7 days/);
  assert.match(html, /Focus-only tracking/);
  assert.match(html, /even if <strong>Focus-only tracking<\/strong> is switched off/);
  assert.match(html, /This page is written from the Game Hours app code\. It has not been checked against every launcher, store, game or PC setup/);
});

test('the help page is linked in every public footer and from the About and Contact help text', () => {
  for (const page of footerPages) {
    const footer = footerOf(read(page));
    assert.match(
      footer,
      new RegExp(`<a href="${route}"(?: aria-current="page")?>Playtime help</a>`),
      `${page} footer Help link`,
    );
  }
  const about = read('web/about.html');
  const aboutBody = about.slice(0, about.indexOf('<footer'));
  assert.match(aboutBody, new RegExp(`href="${route}"`), 'About help sentence links the help page');
  const contact = read('web/contact.html');
  const contactBody = contact.slice(0, contact.indexOf('<footer'));
  assert.match(contactBody, new RegExp(`href="${route}"`), 'Contact help text links the help page');
});

test('the help page is in the sitemap, llms.txt and sitemap stamper', () => {
  const sitemap = read('web/sitemap.xml');
  assert.match(sitemap, new RegExp(`<loc>${loc}</loc>\\s*<lastmod>\\d{4}-\\d{2}-\\d{2}</lastmod>`));
  assert.deepEqual(
    SITEMAP_PAGES.find((entry) => entry.loc === loc),
    { loc, file: pagePath },
    'sitemap stamper lists the real page file',
  );
  assert.match(read('web/llms.txt'), new RegExp(`\\[Why is my playtime wrong\\?\\]\\(${loc}\\)`));
});


test('the crash section matches the real session journal and recovery path', () => {
  const html = read(pagePath);
  const start = html.indexOf('<h3>A crash or PC shutdown</h3>');
  assert.notEqual(start, -1, 'missing crash section');
  const section = html.slice(start, html.indexOf('<h3>', start + 10));
  assert.match(section, /session_journal\.json/);
  assert.match(section, /last heartbeat/);
  assert.match(section, /never counted twice/);
  assert.doesNotMatch(section, /lives in memory|loses only that open automatic session/);
});
