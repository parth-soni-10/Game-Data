// Regression checks and budgets for the inline critical CSS on the pages that
// used to wait for a render-blocking stylesheet (home, login, leaderboard).
// Run with: node --test tests/critical-css.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { minifyCss } from '../scripts/minify-assets.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const web = join(root, 'web');
const read = (rel) => readFileSync(join(web, rel), 'utf8');

const pages = [
  {
    page: 'index.html',
    name: 'home',
    sheet: 'site',
    preload: true,
    budget: 12000,
    selectors: ['.hero__title', '.site-header__row', '.btn--primary'],
  },
  {
    page: 'login.html',
    name: 'login',
    sheet: 'site',
    preload: false,
    budget: 10500,
    selectors: ['.auth', '.field__input', '.site-header__row'],
  },
  {
    page: 'leaderboard.html',
    name: 'leaderboard',
    sheet: 'leaderboard',
    preload: true,
    budget: 29000,
    selectors: ['.leaderboard-public__title', '.leaderboard-ranges', '.recap-panel', '.ranked'],
  },
];

test('critical pages inline minified critical CSS inside the byte budget', () => {
  for (const item of pages) {
    const html = read(item.page);
    const match = html.match(new RegExp(`<style data-critical-css="${item.name}">([\\s\\S]*?)</style>`));
    assert.ok(match, `${item.page} has inline critical CSS`);
    const source = readFileSync(join(root, 'scripts', 'critical-css', `${item.name}.css`), 'utf8');
    assert.equal(match[1], minifyCss(source), `${item.page} inline critical CSS matches the source`);
    const bytes = Buffer.byteLength(match[1], 'utf8');
    assert.ok(bytes <= item.budget, `${item.page} critical CSS is ${bytes} bytes; budget is ${item.budget}`);
    const sheetFile = join(web, 'css', item.sheet + '.css');
    assert.ok(bytes < statSync(sheetFile).size, `${item.page} critical CSS is smaller than the full sheet`);
    for (const selector of item.selectors) {
      assert.ok(match[1].includes(selector), `${item.page} critical CSS keeps ${selector}`);
    }
    assert.match(html, /<!-- critical-css:start -->/);
    assert.match(html, /<!-- critical-css:end -->/);
  }
});

test('critical pages load the full hashed stylesheet without blocking first paint', () => {
  for (const item of pages) {
    const html = read(item.page);
    const hash = `[0-9a-f]{12}`;
    if (item.preload) {
      const hashedCss = `<link rel="preload" href="/css/hashed/${item.sheet}.${hash}.css" as="style" fetchpriority="high">`;
      assert.match(html, new RegExp(hashedCss.replace('/', '\\/').replaceAll('.', '\\.')));
    } else {
      assert.doesNotMatch(html, /<link rel="preload" href="\/css\/hashed\//, `${item.page} does not preload the full sheet at high priority`);
    }
    assert.match(
      html,
      new RegExp(`<link rel="stylesheet" href="\\/css\\/hashed\\/${item.sheet}\\.${hash}\\.css" media="print" data-async-stylesheet>`),
      `${item.page} loads the full sheet without blocking`,
    );
    assert.match(
      html,
      new RegExp(`<noscript><link rel="stylesheet" href="\\/css\\/hashed\\/${item.sheet}\\.${hash}\\.css"><\\/noscript>`),
      `${item.page} has a no-JS stylesheet fallback`,
    );
    assert.match(html, /<script src="\/js\/hashed\/css-async\.[0-9a-f]{12}\.js" defer><\/script>/);
    const asyncScript = readFileSync(join(web, 'js', 'css-async.js'), 'utf8');
    assert.match(asyncScript, /addEventListener\('load', activate/);
    assert.match(asyncScript, /link\.media = 'all'/);
    const headWithoutNoscript = html.slice(0, html.indexOf('</head>')).replace(/<noscript>[\s\S]*?<\/noscript>/g, '');
    const headStyles = [...headWithoutNoscript.matchAll(/<link[^>]+rel="stylesheet"[^>]*>/g)].map((match) => match[0]);
    assert.equal(headStyles.length, 1, `${item.page} has one deferred stylesheet link in the head`);
    assert.match(headStyles[0], /media="print"/, `${item.page} stylesheet link does not block first paint`);
    assert.doesNotMatch(headWithoutNoscript, /<link[^>]+rel="stylesheet"[^>]*media="all"/);
  }
});

test('login critical CSS keeps the narrow-screen header rules so the async sheet cannot move the header', () => {
  const source = readFileSync(join(root, 'scripts', 'critical-css', 'login.css'), 'utf8');
  const site = read('css/site.css');
  const siteNarrow = site.match(/@media \(max-width: 30rem\) \{([\s\S]*?)\n\}/)?.[1] ?? '';
  const loginNarrow = source.match(/@media \(max-width: 30rem\) \{([\s\S]*?)\n\}/)?.[1] ?? '';
  assert.ok(siteNarrow, 'site.css keeps the narrow header block');
  assert.ok(loginNarrow, 'login critical CSS includes the narrow header block');
  const normalize = (css) => css.replace(/\s+/g, ' ').trim();
  assert.equal(normalize(loginNarrow), normalize(siteNarrow), 'login critical narrow header rules match site.css');
  const inline = read('login.html').match(/<style data-critical-css="login">([\s\S]*?)<\/style>/)?.[1] ?? '';
  assert.match(inline, /@media\(max-width:30rem\)/, 'login inline critical CSS carries the narrow header block');
});

test('home critical CSS keeps the narrow-screen header rules so the async sheet cannot move the header', () => {
  const source = readFileSync(join(root, 'scripts', 'critical-css', 'home.css'), 'utf8');
  const site = read('css/site.css');
  const siteNarrow = site.match(/@media \(max-width: 30rem\) \{([\s\S]*?)\n\}/)?.[1] ?? '';
  const homeNarrow = source.match(/@media \(max-width: 30rem\) \{([\s\S]*?)\n\}/)?.[1] ?? '';
  assert.ok(siteNarrow, 'site.css keeps the narrow header block');
  assert.ok(homeNarrow, 'home critical CSS includes the narrow header block');
  const normalize = (css) => css.replace(/\s+/g, ' ').trim();
  assert.equal(normalize(homeNarrow), normalize(siteNarrow), 'home critical narrow header rules match site.css');
  const inline = read('index.html').match(/<style data-critical-css="home">([\s\S]*?)<\/style>/)?.[1] ?? '';
  assert.match(inline, /@media\(max-width:30rem\)/, 'home inline critical CSS carries the narrow header block');
});

test('other public pages keep their blocking hashed stylesheet', () => {
  for (const page of ['about.html', 'contact.html', 'privacy.html', 'how-detection-works.html', 'open-source.html', 'burn-rate-calculator.html', 'steam-backlog-calculator.html', 'compare.html', '404.html']) {
    const html = read(page);
    assert.match(html, /<link rel="stylesheet" href="\/css\/hashed\/(?:site|leaderboard|recap)\.[0-9a-f]{12}\.css">/, page);
  }
});
