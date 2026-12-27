// Tests that the directory "Featured on" badges are gone from the public
// footer, its CSS and the image CSP, while the footer itself still reads well.
// Run with: node --test tests/footer-badges.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';

const read = (path) => readFileSync(new URL(`../web/${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const pages = ['index.html', 'about.html', 'help/why-is-my-playtime-wrong.html', 'contact.html', 'privacy.html', 'changelog.html', 'login.html', '404.html', 'how-detection-works.html', 'head-to-head.html', 'roadmap.html', 'open-source.html', 'steam-backlog-calculator.html', 'burn-rate-calculator.html', 'compare.html'];
const css = read('css/site.css');
const headers = read('_headers');
const home = read('index.html');

const badgeOrigins = [
  'https://auraplusplus.com',
  'https://foundrlist.com',
  'https://startupfa.me',
  'https://fazier.com',
  'https://img.turbo0.com',
];
const badgeHosts = ['auraplusplus.com', 'foundrlist.com', 'startupfa.me', 'fazier.com', 'turbo0.com'];

function footerOf(html) {
  const start = html.indexOf('<footer class="site-footer');
  assert.notEqual(start, -1, 'missing site footer');
  const end = html.indexOf('</footer>', start);
  assert.notEqual(end, -1, 'unclosed site footer');
  return html.slice(start, end);
}

test('no public footer carries "Featured on" or directory badge links', () => {
  for (const page of pages) {
    const footer = footerOf(read(page));
    assert.doesNotMatch(footer, /Featured on/i, page);
    assert.doesNotMatch(footer, /site-footer__badge/i, page);
    assert.doesNotMatch(footer, /footer-featured-label/, page);
    for (const host of badgeHosts) {
      assert.ok(!footer.includes(host), `${page} footer still links or embeds ${host}`);
    }
  }
});

test('the footer keeps its brand, navigation and note so it reads well alone', () => {
  for (const page of pages) {
    const footer = footerOf(read(page));
    assert.match(footer, /class="wrap site-footer__row"/, `${page}: footer row`);
    assert.match(footer, /<p class="site-footer__brand">Game Hours<\/p>/, `${page}: footer brand line`);
    assert.match(footer, /<nav aria-label="Footer">/, `${page}: footer navigation`);
    assert.match(footer, /class="site-footer__note"/, `${page}: footer note`);
  }
  const row = css.match(/@media \(min-width: 56rem\) \{\s*\.site-footer__row\s*\{([^}]*)\}/);
  assert.ok(row, 'wide footer row rule missing');
  assert.match(row[1], /flex-direction:\s*row/);
  assert.match(row[1], /justify-content:\s*space-between/);
  assert.match(css, /\.site-footer__row\s*\{[^}]*flex-direction:\s*column/s, 'narrow footer stacks');
  assert.match(css, /\.site-footer nav \{[^}]*flex-wrap:\s*wrap/s, 'footer links wrap at 390');
});

test('the content security policy no longer allows the removed badge origins', () => {
  const csp = headers.split('\n').find((line) => line.includes('Content-Security-Policy'));
  assert.ok(csp, 'CSP header missing');
  const imgSrc = csp.match(/img-src([^;]+)/);
  assert.ok(imgSrc, 'img-src missing');
  for (const origin of badgeOrigins) {
    assert.ok(!imgSrc[1].includes(origin), `img-src must not allow ${origin}`);
  }
  assert.match(imgSrc[1], /https:\/\/images\.igdb\.com/);
  assert.match(imgSrc[1], /https:\/\/cdn\.cloudflare\.steamstatic\.com/);
});

test('the badge-only CSS is gone and no local asset exists only for the badges', () => {
  assert.doesNotMatch(css, /\.site-footer__badge/);
  assert.doesNotMatch(css, /site-footer__badges/);
  assert.doesNotMatch(home, /auraplusplus|foundrlist|startupfa|fazier|turbo0/i);
  const assetNames = [];
  for (const dir of ['assets', 'assets/img', 'assets/img/badges']) {
    try {
      for (const entry of readdirSync(new URL(`../web/${dir}/`, import.meta.url))) {
        assetNames.push(`${dir}/${entry}`);
      }
    } catch (_) {
      // Optional folder; nothing to list.
    }
  }
  for (const name of assetNames) {
    assert.doesNotMatch(name, /badge|aura|foundr|fazier|turbo0/i, `badge-only asset still present: ${name}`);
  }
});
