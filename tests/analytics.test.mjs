// Guards for the Google Analytics 4 tag on the Game Hours website.
// Every page head must carry the direct gtag.js snippet for G-8WM7BRH1TZ,
// the Content-Security-Policy must allow it without unsafe-inline, and the
// privacy pages must disclose it.
// Run with: node --test tests/analytics.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readdirSync, readFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

const web = fileURLToPath(new URL('../web/', import.meta.url));
const MEASUREMENT_ID = 'G-8WM7BRH1TZ';
const SCRIPT_URL = `https://www.googletagmanager.com/gtag/js?id=${MEASUREMENT_ID}`;
const SCRIPT_TAG = `<script async src="${SCRIPT_URL}"></script>`;
const INLINE = `window.dataLayer = window.dataLayer || []; function gtag(){dataLayer.push(arguments);} gtag('js', new Date()); gtag('config', '${MEASUREMENT_ID}');`;

function htmlPages(dir = web, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) htmlPages(full, out);
    else if (entry.name.endsWith('.html')) out.push(relative(web, full).split(sep).join('/'));
  }
  return out;
}

const read = (rel) => readFileSync(join(web, rel), 'utf8');
const headOf = (html) => html.match(/<head>([\s\S]*?)<\/head>/)?.[1] ?? '';
const pages = htmlPages();

test('every served page head loads the GA4 gtag.js script once with the real measurement ID', () => {
  assert.ok(pages.length >= 44, `expected every site page, found ${pages.length}`);
  for (const page of pages) {
    const html = read(page);
    const head = headOf(html);
    assert.ok(head, `${page} has a head`);
    assert.equal(head.split(SCRIPT_TAG).length - 1, 1, `${page} loads ${SCRIPT_URL} once in the head`);
    assert.ok(head.includes(`<script>${INLINE}</script>`), `${page} has the inline gtag config in the head`);
    assert.ok(head.indexOf(SCRIPT_TAG) < head.indexOf(`<script>${INLINE}</script>`), `${page} loads the script before the config`);
    const ids = [...new Set(html.match(/\bG-[A-Z0-9]{6,}\b/g) || [])];
    assert.deepEqual(ids, [MEASUREMENT_ID], `${page} uses only ${MEASUREMENT_ID}`);
    assert.doesNotMatch(html, /GTM-WS4V55CM|googletagmanager\.com\/gtm\.js/, `${page} must not load the GTM container`);
  }
});

test('all pages carry the same snippet and the CSP hash matches the inline block', () => {
  const inlineBlocks = new Set();
  for (const page of pages) {
    const inline = headOf(read(page)).match(/<script>([\s\S]*?)<\/script>/)?.[1];
    assert.ok(inline, `${page} has one plain inline script in the head`);
    inlineBlocks.add(inline);
  }
  assert.deepEqual([...inlineBlocks], [INLINE], 'every page uses the same inline gtag config block');

  const headers = read('_headers');
  const csp = headers.split('\n').find((line) => line.includes('Content-Security-Policy'));
  assert.ok(csp, 'CSP header missing');
  const scriptSrc = csp.match(/script-src([^;]+)/)?.[1] ?? '';
  const connectSrc = csp.match(/connect-src([^;]+)/)?.[1] ?? '';
  const imgSrc = csp.match(/img-src([^;]+)/)?.[1] ?? '';
  assert.match(scriptSrc, /https:\/\/www\.googletagmanager\.com/, 'script-src allows the gtag script');
  assert.match(connectSrc, /https:\/\/www\.google-analytics\.com/, 'connect-src allows the GA collect endpoint');
  assert.match(connectSrc, /https:\/\/region1\.google-analytics\.com/, 'connect-src allows the regional GA collect endpoint');
  assert.match(imgSrc, /https:\/\/www\.googletagmanager\.com/, 'img-src allows the GA4 /td timing image beacon');
  assert.doesNotMatch(scriptSrc, /unsafe-inline|unsafe-eval|\*/, 'script-src stays strict');
  assert.doesNotMatch(imgSrc, /unsafe-inline|unsafe-eval|\*/, 'img-src stays strict');
  const hash = createHash('sha256').update(INLINE, 'utf8').digest('base64');
  assert.ok(scriptSrc.includes(`'sha256-${hash}'`), `script-src allows the inline config by its real hash sha256-${hash}`);
});

test('privacy, about and llms disclose Google Analytics and the cookies it sets', () => {
  const privacy = read('privacy.html');
  assert.match(privacy, /Google Analytics/);
  assert.match(privacy, /www\.googletagmanager\.com/);
  assert.match(privacy, /www\.google-analytics\.com/);
  assert.match(privacy, /region1\.google-analytics\.com/);
  assert.match(privacy, /sets cookies in your browser/);
  const about = read('about.html');
  assert.match(about, /Google Analytics/);
  assert.match(about, /www\.googletagmanager\.com/);
  assert.match(read('llms.txt'), /Google Analytics/);
});
