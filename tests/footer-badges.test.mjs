// Tests for the directory badges in the public site footer.
// Run with: node --test tests/footer-badges.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (path) => readFileSync(new URL(`../web/${path}`, import.meta.url), 'utf8').replace(/\r\n/g, '\n');
const pages = ['index.html', 'about.html', 'contact.html', 'privacy.html', 'login.html', '404.html'];
const css = read('css/site.css');
const headers = read('_headers');

const badges = [
  {
    name: 'Aura++',
    href: 'https://auraplusplus.com/projects/game-hours',
    image: 'https://auraplusplus.com/images/badges/featured-on-light.svg',
    dark: 'https://auraplusplus.com/images/badges/featured-on-dark.svg',
    alt: 'Featured on Aura++',
  },
  {
    name: 'FoundrList',
    href: 'https://foundrlist.com/product/gamehours?utm_source=badge&amp;utm_medium=embed',
    image: 'https://foundrlist.com/api/badge/gamehours',
    alt: 'Featured on FoundrList',
  },
  {
    name: 'Startup Fame',
    href: 'https://startupfa.me/s/game-hours?utm_source=gamehours.pages.dev',
    image: 'https://startupfa.me/badge?t=classic&amp;theme=default',
    dark: 'https://startupfa.me/badge?t=classic&amp;theme=dark',
    alt: 'Game Hours - Featured on Startup Fame',
  },
  {
    name: 'Fazier',
    href: 'https://fazier.com',
    image: 'https://fazier.com/api/v1//public/badges/launch_badges.svg?badge_type=launched&amp;theme=light',
    dark: 'https://fazier.com/api/v1//public/badges/launch_badges.svg?badge_type=launched&amp;theme=dark',
    alt: 'Launched on Fazier',
  },
  {
    name: 'LaunchIgniter',
    href: 'https://launchigniter.com/product/game-hours?ref=badge-game-hours',
    image: 'https://launchigniter.com/api/badge/game-hours?theme=light',
    dark: 'https://launchigniter.com/api/badge/game-hours?theme=dark',
    alt: 'Featured on LaunchIgniter',
  },
  {
    name: 'Turbo0',
    href: 'https://turbo0.com/item/game-hours',
    image: 'https://img.turbo0.com/badge-listed-light.svg',
    dark: 'https://img.turbo0.com/badge-listed-dark.svg',
    alt: 'Listed on Turbo0',
  },
];

function footerOf(html) {
  const start = html.indexOf('<footer class="site-footer');
  assert.notEqual(start, -1, 'missing site footer');
  const end = html.indexOf('</footer>', start);
  assert.notEqual(end, -1, 'unclosed site footer');
  return html.slice(start, end);
}

function rule(selector) {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = css.match(new RegExp(`(^|\\n)\\s*${escaped}\\s*\\{([^}]*)\\}`));
  assert.ok(match, `missing CSS rule ${selector}`);
  return match[2];
}

test('every public footer has the six real directory badge links', () => {
  for (const page of pages) {
    const footer = footerOf(read(page));
    assert.match(footer, /class="wrap site-footer__badges"/, page);
    assert.equal((footer.match(/id="footer-featured-label"/g) || []).length, 1, `${page} label id`);
    assert.equal((footer.match(/<a class="site-footer__badge"/g) || []).length, 6, `${page} badge count`);
    for (const badge of badges) {
      const anchor = footer.match(new RegExp(`<a class="site-footer__badge" href="${badge.href.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')}"[^>]*>`));
      assert.ok(anchor, `${page}: missing ${badge.name} link`);
      assert.match(anchor[0], /target="_blank"/, `${page}: ${badge.name} opens in a new tab`);
      assert.match(anchor[0], /rel="noopener"/, `${page}: ${badge.name} has rel noopener`);
      assert.ok(footer.includes(`src="${badge.image}"`), `${page}: missing ${badge.name} image`);
      assert.ok(footer.includes(`alt="${badge.alt}"`), `${page}: missing ${badge.name} alt text`);
      if (badge.dark) {
        assert.ok(
          footer.includes(`srcset="${badge.dark}" media="(prefers-color-scheme: dark)"`),
          `${page}: missing ${badge.name} dark image`,
        );
      }
    }
  }
});

test('the content security policy allows every directory badge image origin', () => {
  const csp = headers.split('\n').find((line) => line.includes('Content-Security-Policy'));
  assert.ok(csp, 'CSP header missing');
  const imgSrc = csp.match(/img-src([^;]+)/);
  assert.ok(imgSrc, 'img-src missing');
  for (const origin of ['https://auraplusplus.com', 'https://foundrlist.com', 'https://startupfa.me', 'https://fazier.com', 'https://launchigniter.com', 'https://img.turbo0.com']) {
    assert.ok(imgSrc[1].includes(origin), `img-src must allow ${origin}`);
  }
});

test('the footer badge row wraps and keeps 44px images in both themes', () => {
  assert.match(rule('.site-footer__badges'), /flex-wrap:\s*wrap/);
  assert.match(rule('.site-footer__badges-list'), /flex-wrap:\s*wrap/);
  const image = rule('.site-footer__badge img');
  assert.match(image, /height:\s*44px/);
  assert.match(image, /width:\s*auto/);
  assert.doesNotMatch(css, /\.site-footer__badge[^{]*\{[^}]*display:\s*none/);
});
