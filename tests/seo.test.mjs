// SEO and discovery files for the static Cloudflare Pages site.
// Run with: node --test tests/seo.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { SITEMAP_PAGES, commitDate, sitemapDates, stampSitemap } from '../scripts/stamp-sitemap.mjs';

const BASE = 'https://gamehours.pages.dev';
const webUrl = (path) => new URL(`../web${path}`, import.meta.url);
const readWeb = (path) => readFileSync(webUrl(path), 'utf8');
const existsWeb = (path) => existsSync(webUrl(path));

const pages = [
  { file: '/index.html', route: '/', title: 'Game Hours: automatic play time tracker for Windows' },
  { file: '/about.html', route: '/about', title: 'About Game Hours: how automatic play time tracking works' },
  { file: '/help/why-is-my-playtime-wrong.html', route: '/help/why-is-my-playtime-wrong', title: 'Why is my playtime wrong? Game Hours playtime help' },
  { file: '/help/what-leaves-my-pc.html', route: '/help/what-leaves-my-pc', title: 'What leaves my PC? Game Hours upload help' },
  { file: '/contact.html', route: '/contact', title: 'Contact Game Hours: bugs, questions and data removal' },
  { file: '/privacy.html', route: '/privacy', title: 'Game Hours privacy: what stays on your PC and what syncs' },
  { file: '/leaderboard.html', route: '/leaderboard', title: 'Game Hours leaderboard: most played games and top players' },
  { file: '/changelog.html', route: '/changelog', title: 'Game Hours changelog: every release and its notes' },
  { file: '/how-detection-works.html', route: '/how-detection-works', title: 'How Game Hours detects games: interactive demo' },
  { file: '/open-source.html', route: '/open-source', title: 'Open source: Game Hours code, licence and data' },
  { file: '/steam-backlog-calculator.html', route: '/steam-backlog-calculator', title: 'Steam backlog calculator: real hours left and shortest wins' },
  { file: '/burn-rate-calculator.html', route: '/burn-rate-calculator', title: 'Burn rate calculator: when will your backlog clear?' },
  { file: '/compare.html', route: '/compare', title: 'How Game Hours compares with play time trackers' },
  { file: '/demo.html', route: '/demo', title: 'Try the Game Hours dashboard demo with sample data' },
  { file: '/press.html', route: '/press', title: 'Game Hours press kit: logos, screenshots and facts' },
  { file: '/login.html', route: '/login', title: 'Sign in to your Game Hours dashboard with your key' },
  { file: '/dashboard.html', route: '/dashboard', title: 'Your Game Hours recap: play time, games and rhythm' },
  { file: '/404.html', route: '/404.html', title: 'Page not found: Game Hours play time tracker' },
];

function metaMap(html) {
  const map = new Map();
  for (const match of html.matchAll(/<meta\s+([^>]+)>/g)) {
    const attrs = {};
    for (const attr of match[1].matchAll(/([a-z:-]+)="([^"]*)"/g)) attrs[attr[1]] = attr[2];
    const key = attrs.property || attrs.name;
    if (key) map.set(key, attrs.content ?? '');
  }
  return map;
}

function jsonLdBlocks(html) {
  return [...html.matchAll(/<script type="application\/ld\+json">([\s\S]*?)<\/script>/g)].map((match) =>
    JSON.parse(match[1]),
  );
}

function collect(value, key, out = []) {
  if (Array.isArray(value)) {
    for (const item of value) collect(item, key, out);
  } else if (value && typeof value === 'object') {
    for (const [name, child] of Object.entries(value)) {
      if (name === key) out.push(child);
      collect(child, key, out);
    }
  }
  return out;
}

const typesOf = (blocks) => blocks.flatMap((block) => collect(block, '@type'));
const jsonLdOn = (file) => jsonLdBlocks(readWeb(file));

function jpegSize(bytes) {
  let index = 2;
  while (index < bytes.length) {
    if (bytes[index] !== 0xff) {
      index += 1;
      continue;
    }
    const marker = bytes[index + 1];
    index += 2;
    if (marker === 0xd8 || marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue;
    const length = bytes.readUInt16BE(index);
    if (marker >= 0xc0 && marker <= 0xc3) {
      return { height: bytes.readUInt16BE(index + 3), width: bytes.readUInt16BE(index + 5) };
    }
    index += length;
  }
  return null;
}

test('every page has a unique title, a 130-160 character description, canonical rules and a complete social head', () => {
  const titles = new Set();
  const descriptions = new Set();
  for (const page of pages) {
    const html = readWeb(page.file);
    const metas = metaMap(html);
    assert.equal(metas.get('description')?.length >= 130 && metas.get('description')?.length <= 160, true, `${page.file} description length`);
    assert.equal(metas.get('og:description'), metas.get('description'), `${page.file} og:description`);
    assert.equal(metas.get('twitter:description'), metas.get('description'), `${page.file} twitter:description`);
    assert.equal(metas.get('og:site_name'), 'Game Hours', `${page.file} og:site_name`);
    assert.equal(metas.get('og:locale'), 'en_US', `${page.file} og:locale`);
    assert.equal(metas.get('og:type'), 'website', `${page.file} og:type`);
    const ogImage = {
      '/index.html': 'social-card-2026-12.jpg',
      '/about.html': 'about-card-2026-12.jpg',
      '/help/why-is-my-playtime-wrong.html': 'social-card-2026-12.jpg',
      '/help/what-leaves-my-pc.html': 'social-card-2026-12.jpg',
      '/contact.html': 'contact-card-2026-12.jpg',
      '/privacy.html': 'privacy-card-2026-12.jpg',
      '/leaderboard.html': 'leaderboard-card-2026-12.jpg',
      '/changelog.html': 'social-card-2026-12.jpg',
      '/how-detection-works.html': 'social-card-2026-12.jpg',
      '/open-source.html': 'social-card-2026-12.jpg',
      '/steam-backlog-calculator.html': 'social-card-2026-12.jpg',
      '/burn-rate-calculator.html': 'social-card-2026-12.jpg',
      '/compare.html': 'social-card-2026-12.jpg',
      '/demo.html': 'social-card-2026-12.jpg',
      '/press.html': 'social-card-2026-12.jpg',
      '/login.html': 'social-card-2026-12.jpg',
      '/dashboard.html': 'social-card-2026-12.jpg',
      '/404.html': 'social-card-2026-12.jpg',
    }[page.file];
    assert.equal(metas.get('og:image'), `${BASE}/assets/img/${ogImage}`, `${page.file} og:image`);
    assert.equal(metas.get('og:image:width'), '1200', `${page.file} og:image:width`);
    assert.equal(metas.get('og:image:height'), '630', `${page.file} og:image:height`);
    assert.equal(metas.get('og:image:type'), 'image/jpeg', `${page.file} og:image:type`);
    assert.equal(metas.get('twitter:card'), 'summary_large_image', `${page.file} twitter:card`);
    assert.equal(metas.get('twitter:image'), `${BASE}/assets/img/${ogImage}`, `${page.file} twitter:image`);
    for (const key of ['og:title', 'og:description', 'og:url', 'og:image:alt', 'twitter:title', 'twitter:description', 'twitter:image:alt']) {
      assert.ok(metas.get(key), `${page.file} missing ${key}`);
    }
    assert.doesNotMatch(metas.get('og:image:alt'), /downloads/i, `${page.file} og:image:alt must not hardcode a count`);
    const title = html.match(/<title>([^<]+)<\/title>/)?.[1];
    assert.equal(title, page.title, `${page.file} title`);
    assert.ok(title.length >= 30 && title.length <= 60, `${page.file} title length`);
    assert.equal(metas.get('og:title'), title, `${page.file} og:title should match title`);
    assert.equal(metas.get('twitter:title'), title, `${page.file} twitter:title should match title`);
    titles.add(title);
    descriptions.add(metas.get('description'));

    const canonical = html.match(/<link rel="canonical" href="([^"]+)">/)?.[1];
    const robots = metas.get('robots') || '';
    if (page.file === '/404.html') {
      assert.equal(canonical, undefined, '404 must not declare a canonical URL');
      assert.match(robots, /noindex/, '404 must be noindex');
    } else {
      assert.equal(canonical, `${BASE}${page.route}`, `${page.file} canonical`);
      assert.equal(metas.get('og:url'), canonical, `${page.file} og:url`);
      if (page.file === '/login.html' || page.file === '/dashboard.html') {
        assert.match(robots, /noindex/, `${page.file} must be noindex`);
      } else {
        assert.match(robots, /index/, `${page.file} must be indexable`);
      }
    }
    if (page.file === '/dashboard.html') {
      const guard = readFileSync(new URL('../web/js/dashboard-guard.js', import.meta.url), 'utf8');
      assert.ok(guard.includes('/favicon.ico'), `${page.file} favicon.ico link`);
      assert.ok(guard.includes('/assets/icon.svg'), `${page.file} svg icon link`);
    } else {
      assert.equal(html.includes('<link rel="icon" href="/favicon.ico"'), true, `${page.file} favicon.ico link`);
      assert.equal(html.includes('<link rel="icon" href="/assets/icon.svg" type="image/svg+xml">'), true, `${page.file} svg icon link`);
    }
  }
  assert.equal(titles.size, pages.length, 'page titles must be unique');
  assert.equal(descriptions.size, pages.length, 'page descriptions must be unique');
});

test('the homepage has Organization, WebSite and SoftwareApplication JSON-LD with no invented ratings or reviews', () => {
  const html = readWeb('/index.html');
  const blocks = jsonLdOn('/index.html');
  const types = typesOf(blocks);
  for (const type of ['Organization', 'WebSite', 'SoftwareApplication']) {
    assert.ok(types.includes(type), `homepage JSON-LD missing ${type}`);
  }
  const app = collect(blocks, 'operatingSystem')[0];
  assert.equal(app, 'Windows');
  const offers = collect(blocks, 'offers')[0];
  assert.equal(offers.price, '0');
  assert.equal(collect(blocks, 'isAccessibleForFree')[0], true);
  const founders = collect(blocks, 'founder')[0];
  assert.deepEqual(founders.map((person) => person.name), ['Parth Soni', 'Aaradhya']);
  assert.deepEqual(founders.map((person) => person.url), ['https://github.com/parth-soni-10', 'https://github.com/Aarson13']);
  const features = collect(blocks, 'featureList')[0];
  assert.ok(Array.isArray(features) && features.length >= 5, 'homepage featureList');
  const screenshots = collect(blocks, 'screenshot')[0];
  assert.ok(Array.isArray(screenshots) && screenshots.length >= 3, 'homepage screenshots');
  for (const screenshot of screenshots) {
    assert.match(screenshot, /^https:\/\/gamehours\.pages\.dev\/assets\/img\//);
    assert.ok(existsWeb(new URL(screenshot).pathname), `screenshot file ${screenshot}`);
  }
  for (const forbidden of ['aggregateRating', 'review', 'ratingValue', 'reviewCount']) {
    assert.equal(collect(blocks, forbidden).length, 0, `homepage JSON-LD must not invent ${forbidden}`);
  }
  assert.equal(typesOf(jsonLdBlocks(html)).length > 0, true);
  assert.match(html, /<p class="hero__count" id="download-count" aria-live="polite"><\/p>/, 'the live downloads counter must stay visible and announced');
  assert.equal(html.includes('id="download"'), true, 'the download button must stay');
});

test('every JSON-LD page node matches the served title, description and canonical URL', () => {
  const pageFiles = ['/index.html', '/about.html', '/help/why-is-my-playtime-wrong.html', '/help/what-leaves-my-pc.html', '/contact.html', '/privacy.html', '/leaderboard.html', '/changelog.html', '/how-detection-works.html', '/open-source.html', '/steam-backlog-calculator.html', '/burn-rate-calculator.html', '/compare.html'];
  const pageTypes = ['WebPage', 'AboutPage', 'ContactPage', 'CollectionPage'];
  for (const file of pageFiles) {
    const html = readWeb(file);
    const metas = metaMap(html);
    const canonical = html.match(/<link rel="canonical" href="([^"]+)">/)?.[1];
    const title = html.match(/<title>([^<]+)<\/title>/)?.[1];
    const nodes = jsonLdOn(file).flatMap((block) => block['@graph'] || [block]);
    const node = nodes.find((item) => pageTypes.includes(item['@type']));
    assert.ok(node, `${file} missing page JSON-LD node`);
    assert.equal(node.name, title, `${file} JSON-LD name matches title`);
    assert.equal(node.description, metas.get('description'), `${file} JSON-LD description matches meta description`);
    assert.equal(node.url, canonical, `${file} JSON-LD URL matches canonical`);
  }
});

test('public pages carry their main text in the served HTML, not only in JavaScript', () => {
  const index = readWeb('/index.html');
  assert.match(index, /Game Hours is a free tray app for Windows\. It sees which game is running/);
  assert.match(index, /By default, every second it looks at which games are running\./);
  assert.doesNotMatch(index, /every five seconds/i);
  assert.doesNotMatch(readWeb('/about.html'), /every five seconds/i);
  assert.match(index, /Download for Windows/);
  assert.match(index, /id="download-count"/);
  const about = readWeb('/about.html');
  assert.match(about, /Game Hours is a free Windows tray app that records how long you play each game/);
  assert.match(about, /How does Game Hours detect games\?/);
  const contact = readWeb('/contact.html');
  assert.match(contact, /Questions, bug reports and data removal requests go through/);
  assert.match(contact, /Open a GitHub issue/);
  const privacy = readWeb('/privacy.html');
  assert.match(privacy, /Game Hours is a small play-time tracker for Windows, with a web dashboard\./);
  assert.match(privacy, /The Windows app/);
  assert.match(privacy, /Local-only mode is off by default for new installs\./);
  assert.doesNotMatch(privacy, /Local-only mode is on by default/);
  assert.match(privacy, /sends nothing to the Game Hours server: no key hash, device id or name, game names, sessions, ratings, rules, goals or deletes/);
  assert.match(privacy, /turning it on stops uploads to this site/);
  const leaderboard = readWeb('/leaderboard.html');
  assert.match(leaderboard, /All time play time across Game Hours players\. Only players who turned it on appear here\./);
  assert.match(leaderboard, /<h1 class="leaderboard-public__title">Most played<\/h1>/);
  assert.match(leaderboard, /<h2 id="public-games-title">Top games<\/h2>/);
  assert.match(leaderboard, /<h2 id="public-users-title">Top players<\/h2>/);
});

test('About, Privacy and Leaderboard JSON-LD are valid and match visible breadcrumbs and FAQ content', () => {
  const about = readWeb('/about.html');
  const aboutBlocks = jsonLdOn('/about.html');
  const aboutTypes = typesOf(aboutBlocks);
  for (const type of ['AboutPage', 'BreadcrumbList']) {
    assert.ok(aboutTypes.includes(type), `about JSON-LD missing ${type}`);
  }
  const aboutNode = aboutBlocks.flatMap((block) => block['@graph'] || []).find((node) => node['@type'] === 'AboutPage');
  assert.equal(aboutNode.breadcrumb?.['@id'], 'https://gamehours.pages.dev/about#breadcrumb', 'about breadcrumb link');
  assert.deepEqual(collect(aboutNode, 'founder')[0].map((person) => person.name), ['Parth Soni', 'Aaradhya']);
  assert.equal(aboutTypes.includes('FAQPage'), false, 'FAQPage markup was removed because Google retired the rich result');
  const visible = about.replace(/<script[\s\S]*?<\/script>/g, '');
  const h3s = [...visible.matchAll(/<h3>([\s\S]*?)<\/h3>/g)].map((match) => match[1].replace(/<[^>]+>/g, '').trim());
  assert.ok(h3s.length >= 4, 'the visible FAQ answers must stay on the About page');
  assert.ok(h3s.includes('Is Game Hours free?'), 'visible FAQ question missing');
  assert.ok(h3s.includes('How do I remove my data?'), 'visible FAQ question missing');

  for (const [file, pageType] of [['/help/why-is-my-playtime-wrong.html', 'WebPage'], ['/help/what-leaves-my-pc.html', 'WebPage'], ['/contact.html', 'ContactPage'], ['/privacy.html', 'WebPage'], ['/leaderboard.html', 'CollectionPage'], ['/changelog.html', 'CollectionPage'], ['/how-detection-works.html', 'WebPage'], ['/open-source.html', 'WebPage'], ['/steam-backlog-calculator.html', 'WebPage'], ['/burn-rate-calculator.html', 'WebPage'], ['/compare.html', 'WebPage']]) {
    const blocks = jsonLdOn(file);
    const types = typesOf(blocks);
    assert.ok(types.includes(pageType), `${file} missing ${pageType}`);
    assert.ok(types.includes('BreadcrumbList'), `${file} missing BreadcrumbList`);
    const items = collect(blocks, 'itemListElement').flat();
    assert.ok(items.length >= 2, `${file} breadcrumb list too short`);
    for (const item of items) assert.match(item.item, /^https:\/\/gamehours\.pages\.dev\//, `${file} breadcrumb URL`);
    assert.match(readWeb(file), /<nav class="crumbs" aria-label="Breadcrumb">/, `${file} visible breadcrumbs`);
  }
  for (const file of ['/index.html', '/about.html', '/help/why-is-my-playtime-wrong.html', '/contact.html', '/privacy.html', '/leaderboard.html', '/changelog.html', '/compare.html']) {
    for (const forbidden of ['aggregateRating', 'review', 'ratingValue', 'reviewCount']) {
      assert.equal(collect(jsonLdOn(file), forbidden).length, 0, `${file} must not invent ${forbidden}`);
    }
  }
});

test('heading order never skips a level and each page has exactly one h1', () => {
  for (const page of pages) {
    const html = readWeb(page.file).replace(/<script[\s\S]*?<\/script>/g, '').replace(/<svg[\s\S]*?<\/svg>/g, '');
    const levels = [...html.matchAll(/<h([1-6])\b/g)].map((match) => Number(match[1]));
    assert.equal(levels.filter((level) => level === 1).length, 1, `${page.file} must have one h1`);
    assert.equal(levels[0], 1, `${page.file} must start with h1`);
    let previous = 0;
    for (const level of levels) {
      assert.ok(level <= previous + 1, `${page.file} skipped from h${previous} to h${level}`);
      previous = level;
    }
  }
});

test('sitemap stamper writes real dates and rejects any other URL list', () => {
  const sitemap = readWeb('/sitemap.xml');
  const dates = new Map(SITEMAP_PAGES.map((page, index) => [page.file, new Date(Date.UTC(2026, 11, 1 + index)).toISOString().slice(0, 10)]));
  const stamped = stampSitemap(sitemap, (file) => dates.get(file));
  assert.deepEqual(sitemapDates(stamped), [...dates.values()]);
  assert.deepEqual(
    [...stamped.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1]),
    SITEMAP_PAGES.map((page) => page.loc),
  );
  assert.throws(
    () => stampSitemap(sitemap.replace(`${BASE}/about`, `${BASE}/login`), (file) => dates.get(file)),
    /sitemap URLs must be exactly/,
  );
  assert.throws(
    () => stampSitemap(sitemap, () => '21 December 2026'),
    /bad sitemap date/,
  );
});

test('robots.txt, sitemap.xml and llms.txt are real text files with only the right public URLs', () => {
  const robots = readWeb('/robots.txt');
  assert.doesNotMatch(robots, /<!doctype|<html/i, 'robots.txt must not be HTML');
  assert.match(robots, /^User-agent: \*$/m);
  assert.match(robots, /^Allow: \/$/m);
  assert.match(robots, /^Disallow: \/api\/$/m);
  assert.match(robots, /^Sitemap: https:\/\/gamehours\.pages\.dev\/sitemap\.xml$/m);

  const sitemap = readWeb('/sitemap.xml');
  assert.match(sitemap, /^<\?xml version="1\.0" encoding="UTF-8"\?>/);
  assert.match(sitemap, /<urlset xmlns="http:\/\/www\.sitemaps\.org\/schemas\/sitemap\/0\.9">/);
  const locs = [...sitemap.matchAll(/<loc>([^<]+)<\/loc>/g)].map((match) => match[1]);
  assert.deepEqual(locs, [`${BASE}/`, `${BASE}/about`, `${BASE}/help/why-is-my-playtime-wrong`, `${BASE}/help/what-leaves-my-pc`, `${BASE}/help`, `${BASE}/help/export`, `${BASE}/help/web-dashboard`, `${BASE}/help/pairing`, `${BASE}/help/updates`, `${BASE}/contact`, `${BASE}/privacy`, `${BASE}/leaderboard`, `${BASE}/changelog`, `${BASE}/releases`, `${BASE}/how-detection-works`, `${BASE}/open-source`, `${BASE}/steam-backlog-calculator`, `${BASE}/burn-rate-calculator`, `${BASE}/compare`, `${BASE}/alternatives`, `${BASE}/alternatives/playnite`, `${BASE}/alternatives/playcounter`, `${BASE}/alternatives/vaultime`, `${BASE}/alternatives/moth`, `${BASE}/alternatives/kibby`, `${BASE}/alternatives/altair-play`, `${BASE}/alternatives/game-library`, `${BASE}/alternatives/pyroblast`, `${BASE}/alternatives/gametrack`, `${BASE}/alternatives/gamelog`, `${BASE}/alternatives/gameshard`, `${BASE}/alternatives/exophase`, `${BASE}/alternatives/timeplayed`, `${BASE}/guides`, `${BASE}/guides/how-to-track-playtime-on-windows`, `${BASE}/guides/steam-playtime-is-wrong`, `${BASE}/guides/game-hours-vs-steam-hours`, `${BASE}/profile`, `${BASE}/status`, `${BASE}/demo`, `${BASE}/press`]);
  const lastmods = sitemapDates(sitemap);
  assert.equal(lastmods.length, locs.length);
  const repoRoot = fileURLToPath(new URL('..', import.meta.url));
  const realDates = SITEMAP_PAGES.map((page) => commitDate(repoRoot, page.file));
  assert.deepEqual(lastmods, realDates, 'sitemap lastmod must match each page last commit date');
  for (const date of lastmods) {
    assert.equal(Number.isNaN(Date.parse(date)), false);
  }
  for (const privatePath of ['/login', '/dashboard', '/404', '/api/']) {
    assert.equal(sitemap.includes(privatePath), false, `sitemap must not include ${privatePath}`);
  }

  const llms = readWeb('/llms.txt');
  assert.doesNotMatch(llms, /<!doctype|<html/i, 'llms.txt must not be HTML');
  assert.match(llms, /^# Game Hours$/m);
  assert.match(llms, /^> /m);
  for (const url of [`${BASE}/`, `${BASE}/about`, `${BASE}/help/why-is-my-playtime-wrong`, `${BASE}/help/what-leaves-my-pc`, `${BASE}/contact`, `${BASE}/privacy`, `${BASE}/leaderboard`, `${BASE}/changelog`, `${BASE}/compare`, `${BASE}/steam-backlog-calculator`]) {
    assert.ok(llms.includes(url), `llms.txt missing ${url}`);
  }
  assert.equal(llms.includes(`${BASE}/login`), false, 'llms.txt should not send agents to sign in');
  assert.equal(llms.includes(`${BASE}/dashboard`), false, 'llms.txt should not send agents to the private dashboard');
});

test('the real 404 page is not the homepage, links home, and is excluded from discovery files', () => {
  const notFound = readWeb('/404.html');
  const index = readWeb('/index.html');
  assert.notEqual(notFound, index);
  assert.match(notFound, /<h1>Page not found\.<\/h1>/);
  assert.match(notFound, /href="\/"/);
  assert.match(notFound, /href="\/about"/);
  assert.doesNotMatch(notFound, /rel="canonical"/);
  assert.match(notFound, /<meta name="robots" content="noindex, follow">/);
  assert.equal(readWeb('/sitemap.xml').includes('/404'), false);
  assert.equal(readWeb('/robots.txt').includes('404'), false);
});

test('favicon set, hero image, image alt text and the social card are real and complete', () => {
  assert.ok(existsWeb('/favicon.ico'));
  assert.deepEqual([...readFileSync(webUrl('/favicon.ico')).subarray(0, 4)], [0, 0, 1, 0], 'favicon.ico header');
  assert.ok(existsWeb('/assets/icon.svg'));
  assert.match(readWeb('/assets/icon.svg'), /<svg[\s\S]*viewBox="0 0 64 64"/);
  const pageCards = ['/assets/img/social-card-2026-12.jpg', '/assets/img/about-card-2026-12.jpg', '/assets/img/contact-card-2026-12.jpg', '/assets/img/privacy-card-2026-12.jpg', '/assets/img/leaderboard-card-2026-12.jpg'];
  const seenCards = new Set();
  for (const cardPath of pageCards) {
    const bytes = readFileSync(webUrl(cardPath));
    assert.ok(bytes.length > 5000, `${cardPath} too small to be a real card`);
    assert.deepEqual(jpegSize(bytes), { width: 1200, height: 630 }, `${cardPath} dimensions`);
    seenCards.add(cardPath);
  }
  assert.equal(seenCards.size, 5, 'each public page must have its own social card');

  const index = readWeb('/index.html');
  const heroFigure = index.match(/<figure class="hero__shot">([\s\S]*?)<\/figure>/)?.[1] || '';
  assert.match(heroFigure, /<source media="\(prefers-color-scheme: dark\)" srcset="(?:\/assets\/img\/shots\/dashboard-desktop-dark-2026-12-20-480w\.webp 480w, )?\/assets\/img\/shots\/dashboard-desktop-dark-2026-12-20-640w\.webp 640w, \/assets\/img\/shots\/dashboard-desktop-dark-2026-12-20-720w\.webp 720w, \/assets\/img\/shots\/dashboard-desktop-dark-2026-12-20-960w\.webp 960w, \/assets\/img\/shots\/dashboard-desktop-dark-2026-12-20\.webp 1280w" sizes="[^"]+">/);
  assert.match(heroFigure, /<source type="image\/avif" media="\(prefers-color-scheme: dark\)" srcset="[^"]*dashboard-desktop-dark-2026-12-20\.avif 1280w"/);
  assert.match(heroFigure, /<img src="\/assets\/img\/shots\/dashboard-desktop-light-2026-12-20\.webp" srcset="[^"]*dashboard-desktop-light-2026-12-20-640w\.webp 640w[^"]*" sizes="[^"]+"[^>]*fetchpriority="high"/);
  assert.doesNotMatch(heroFigure, /\bloading="lazy"/, 'the hero LCP image must load eagerly');
  for (const match of index.matchAll(/srcset="([^"]+)"/g)) {
    for (const [url] of match[1].matchAll(/(\/assets\/img\/[^\s,]+)/g)) {
      assert.ok(existsSync(webUrl(url)), `srcset image must exist: ${url}`);
    }
  }
  assert.doesNotMatch(index, /\/assets\/img\/headers\//);
  for (const img of index.matchAll(/<img\b[^>]*>/g)) {
    const tag = img[0];
    assert.match(tag, /\bwidth="\d+"/, `hero and landing images need a width: ${tag.slice(0, 80)}`);
    assert.match(tag, /\bheight="\d+"/, `hero and landing images need a height: ${tag.slice(0, 80)}`);
    if (/\bfetchpriority="high"/.test(tag)) {
      assert.doesNotMatch(tag, /\bloading="lazy"/, 'the hero LCP image must not be lazy');
    } else {
      assert.match(tag, /\bloading="lazy"/, `landing images need lazy loading: ${tag.slice(0, 80)}`);
    }
    assert.match(tag, /\bdecoding="async"/, `landing images need async decoding: ${tag.slice(0, 80)}`);
  }

  for (const page of pages) {
    const html = readWeb(page.file);
    for (const img of html.matchAll(/<img\b[^>]*>/g)) {
      const alt = img[0].match(/\balt="([^"]*)"/);
      assert.ok(alt, `${page.file} image needs an alt attribute: ${img[0].slice(0, 80)}`);
      const decorativeLogo = /class="(?:brand__mark|recap-brand__mark)"/.test(img[0]);
      if (page.file !== '/dashboard.html' && !decorativeLogo) {
        assert.ok(alt[1].trim().length > 0, `${page.file} image needs alt text: ${img[0].slice(0, 80)}`);
      }
    }
    assert.doesNotMatch(html, /2 downloads/i, `${page.file} must not hardcode a download count in metadata or markup`);
  }
});

test('the main nav marks the current page, including Sign in on the login page', () => {
  for (const [file, route, label] of [
    ['/about.html', '/about', 'About'],
    ['/contact.html', '/contact', 'Contact'],
    ['/privacy.html', '/privacy', 'Privacy'],
    ['/changelog.html', '/changelog', 'Changelog'],
    ['/compare.html', '/compare', 'Compare'],
    ['/login.html', '/login', 'Sign in'],
  ]) {
    const html = readWeb(file);
    const header = html.match(/<header class="site-header">([\s\S]*?)<\/header>/)?.[1] ?? '';
    const nav = header.match(/<nav class="nav" aria-label="Main">([\s\S]*?)<\/nav>/)?.[1] ?? '';
    const links = [...nav.matchAll(/<a\b([^>]*)>([\s\S]*?)<\/a>/g)];
    const current = links.filter((match) => /\baria-current="page"/.test(match[1]));
    assert.equal(current.length, 1, `${file} has one current main nav link`);
    assert.equal(current[0][2].trim(), label, `${file} current main nav label`);
    assert.match(current[0][1], new RegExp(`\\bhref="${route}"`), `${file} current main nav href`);
  }
});

test('Compare is linked in the main nav and footer of every public page', () => {
  for (const file of ['/index.html', '/about.html', '/help/why-is-my-playtime-wrong.html', '/help/what-leaves-my-pc.html', '/contact.html', '/privacy.html', '/leaderboard.html', '/changelog.html', '/login.html', '/404.html', '/how-detection-works.html', '/open-source.html', '/burn-rate-calculator.html', '/compare.html']) {
    const html = readWeb(file);
    const header = html.match(/<header[\s\S]*?<\/header>/)?.[0] ?? '';
    const footer = html.match(/<footer[\s\S]*?<\/footer>/)?.[0] ?? '';
    assert.match(header, /<a href="\/compare"(?: aria-current="page")?>Compare<\/a>/, `${file} main nav Compare`);
    assert.match(footer, /<a href="\/compare">Compare<\/a>/, `${file} footer Compare`);
  }
  const dashboard = readWeb('/dashboard.html');
  const dashboardFooter = dashboard.match(/<footer[\s\S]*?<\/footer>/)?.[0] ?? '';
  assert.match(dashboardFooter, /<a href="\/compare">Compare<\/a>/, 'dashboard footer Compare');
});

test('every page links to About, About links to the public pages, and every public page is discoverable', () => {
  for (const page of pages) {
    assert.match(readWeb(page.file), /href="\/about"/, `${page.file} must link to /about`);
    assert.match(readWeb(page.file), /href="\/contact"/, `${page.file} must link to /contact`);
  }
  const about = readWeb('/about.html');
  for (const route of ['/contact', '/privacy', '/login', '/leaderboard', '/help/why-is-my-playtime-wrong']) {
    assert.ok(about.includes(`href="${route}"`), `/about must link to ${route}`);
  }
  const index = readWeb('/index.html');
  for (const route of ['/about', '/contact', '/privacy', '/leaderboard', '/login', '/help/why-is-my-playtime-wrong']) {
    assert.ok(index.includes(`href="${route}"`), `/ must link to ${route}`);
  }
});

test('the Contact page has a working GitHub issue form, real labels and no third-party script other than the shared Google Analytics tag', () => {
  const html = readWeb('/contact.html');
  assert.match(html, /<form class="contact-form" action="https:\/\/github\.com\/parth-soni-10\/Game-Data\/issues\/new" method="get" target="_blank" rel="noopener">/);
  assert.match(html, /<label class="field__label" for="contact-title">Title<\/label>/);
  assert.match(html, /<input class="field__input" id="contact-title" name="title" type="text"/);
  assert.match(html, /<label class="field__label" for="contact-body">Message<\/label>/);
  assert.match(html, /<textarea class="field__input" id="contact-body" name="body"/);
  assert.match(html, /<button class="btn btn--primary" type="submit">/);
  assert.match(html, /href="https:\/\/github\.com\/parth-soni-10\/Game-Data\/issues"/);
  assert.match(html, /href="\/privacy"/);
  const scripts = [...html.matchAll(/<script[^>]*src="([^"]+)"/g)].map((match) => match[1]);
  const localScripts = scripts.filter((url) => url.startsWith('/'));
  assert.deepEqual(scripts, [...localScripts, 'https://www.googletagmanager.com/gtag/js?id=G-8WM7BRH1TZ']);
  assert.equal(localScripts.length, 3);
  for (const [index, name] of ['suggest', 'tooltip', 'sw-cleanup'].entries()) {
    assert.match(localScripts[index], new RegExp(`^/js/hashed/${name}\\.[0-9a-f]{12}\\.js$`));
  }
  assert.equal(typesOf(jsonLdOn('/contact.html')).includes('ContactPage'), true);
  assert.match(html, /<nav class="crumbs" aria-label="Breadcrumb">/);
});

test('security headers stay in place and discovery files are served with sensible headers', () => {
  const headers = readWeb('/_headers');
  assert.match(headers, /Content-Security-Policy: default-src 'self';/);
  assert.match(headers, /frame-ancestors 'self'/);
  assert.match(headers, /form-action 'self' https:\/\/github\.com/);
  assert.match(headers, /Strict-Transport-Security: max-age=31536000/);
  assert.match(headers, /X-Content-Type-Options: nosniff/);
  assert.match(headers, /X-Frame-Options: SAMEORIGIN/);
  assert.match(headers, /Referrer-Policy: same-origin/);
  assert.match(headers, /Permissions-Policy: camera=\(\), microphone=\(\), geolocation=\(\)/);
  for (const path of ['/assets/img/*', '/assets/video/*', '/assets/icons/*', '/favicon.ico', '/assets/icon.svg']) {
    const start = headers.indexOf(`${path}\n`);
    assert.notEqual(start, -1, `missing header block ${path}`);
    const next = headers.indexOf('\n\n', start);
    const block = headers.slice(start, next === -1 ? undefined : next);
    const age = Number(block.match(/max-age=(\d+)/)?.[1]);
    assert.ok(age >= 2592000, `${path} cache lifetime must be at least 30 days`);
  }
});

test('the home page carries the exact Google Search Console verification tag in its head', () => {
  const tag = '<meta name="google-site-verification" content="HkazW2pbKNbaIJp901Sa-uoQz8MDAvnu9Sk01uhfFCo" />';
  const html = readWeb('/index.html');
  const head = html.match(/<head>([\s\S]*?)<\/head>/)?.[1] ?? '';
  assert.equal(head.split(tag).length - 1, 1, 'verification tag appears once in the home page head');
});
