// DESIGN.md fact checks. The design doc must describe the real tokens, colors,
// fonts, files and Fluent 2 sources in this repository, and the small token
// move must keep exact CSS values.
// Run with: node --test tests/design-doc.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync } from 'node:fs';

const root = new URL('../', import.meta.url);
const read = (path) => readFileSync(new URL(path, root), 'utf8');
const doc = read('DESIGN.md');
const siteCss = read('web/css/site.css');
const recapCss = read('web/css/recap.css');
const contrastTest = read('tests/contrast.test.mjs');
const htmlFiles = readdirSync(new URL('web/', root)).filter((name) => name.endsWith('.html'));
const webSource = [siteCss, recapCss, ...htmlFiles.map((name) => read(`web/${name}`))].join('\n');
const allCssJs = [
  siteCss,
  recapCss,
  ...readdirSync(new URL('web/js/', root)).filter((name) => name.endsWith('.js')).map((name) => read(`web/js/${name}`)),
].join('\n');

function blockAfter(text, start) {
  const open = text.indexOf('{', start);
  assert.notEqual(open, -1, 'missing opening brace');
  let depth = 0;
  for (let i = open; i < text.length; i += 1) {
    if (text[i] === '{') depth += 1;
    else if (text[i] === '}') {
      depth -= 1;
      if (depth === 0) return text.slice(open + 1, i);
    }
  }
  assert.fail('unclosed block');
}

function tokensIn(block) {
  const tokens = {};
  for (const match of block.matchAll(/--([a-z0-9-]+):\s*([^;]+);/g)) {
    tokens[match[1]] = match[2].replace(/\s+/g, ' ').trim();
  }
  return tokens;
}

function siteLightTokens() {
  const start = siteCss.indexOf(':root {');
  assert.ok(start >= 0, 'site light token block exists');
  return tokensIn(blockAfter(siteCss, start));
}

function recapLightTokens() {
  const start = recapCss.indexOf('.recap-page {');
  assert.ok(start >= 0, 'recap light token block exists');
  return tokensIn(blockAfter(recapCss, start));
}

function rule(css, selector) {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = css.match(new RegExp(`${escaped}\\s*\\{([^}]*)\\}`));
  assert.ok(match, `missing rule: ${selector}`);
  return match[1];
}

test('DESIGN.md names the official Fluent 2 sources and real files', () => {
  for (const url of [
    'https://fluent2.microsoft.design/design-tokens',
    'https://fluent2.microsoft.design/color',
    'https://fluent2.microsoft.design/color-tokens',
    'https://fluent2.microsoft.design/color-tokens2',
    'https://fluent2.microsoft.design/typography',
    'https://fluent2.microsoft.design/layout',
    'https://fluent2.microsoft.design/shapes',
    'https://fluent2.microsoft.design/elevation',
    'https://fluent2.microsoft.design/motion',
    'https://fluent2.microsoft.design/accessibility',
  ]) {
    assert.ok(doc.includes(url), `missing Fluent 2 source: ${url}`);
  }
  for (const path of [
    'web/css/site.css',
    'web/css/recap.css',
    'web/js/dashboard.js',
    'web/js/leaderboard.js',
    'web/index.html',
    'web/about.html',
    'web/contact.html',
    'web/privacy.html',
    'web/changelog.html',
    'web/leaderboard.html',
    'web/login.html',
    'web/dashboard.html',
    'web/404.html',
    'tests/contrast.test.mjs',
    'ui-check-shots/',
    'web/assets/fonts/space-grotesk.woff2',
    'web/assets/fonts/plex-mono-400.woff2',
    'web/assets/fonts/plex-mono-500.woff2',
  ]) {
    assert.ok(existsSync(new URL(path, root)), `documented path is missing: ${path}`);
    assert.ok(doc.includes(path), `documented path not named in DESIGN.md: ${path}`);
  }
  assert.match(doc, /reusable token rules/i);
  assert.match(doc, /must never hard-code/i);
  assert.match(doc, /4\.5:1/);
  assert.match(contrastTest, /ratio >= 4\.5/, 'contrast test really enforces 4.5:1');
});

test('DESIGN.md documents every token in the site and recap token blocks', () => {
  const tokens = [...Object.keys(siteLightTokens()), ...Object.keys(recapLightTokens())];
  assert.ok(tokens.length > 40, 'real token blocks were parsed');
  for (const name of tokens) {
    assert.ok(doc.includes(`\`--${name}\``), `DESIGN.md does not document token --${name}`);
  }
  const mentioned = [...new Set([...doc.matchAll(/`--([a-z0-9]+(?:-[a-z0-9]+)*)`/g)].map((match) => match[1]))];
  const real = new Set([...allCssJs.matchAll(/--([a-z0-9-]+)/g)].map((match) => match[1]));
  for (const name of mentioned) {
    assert.ok(real.has(name), `DESIGN.md mentions unknown custom property --${name}`);
  }
});

test('DESIGN.md colors and fonts exist in the real web source', () => {
  const realColors = new Set([...webSource.matchAll(/#[0-9a-fA-F]{6}\b/g)].map((match) => match[0].toLowerCase()));
  for (const match of doc.matchAll(/#[0-9a-fA-F]{6}\b/g)) {
    assert.ok(realColors.has(match[0].toLowerCase()), `DESIGN.md mentions color not in web source: ${match[0]}`);
  }
  for (const family of ['Space Grotesk', 'IBM Plex Mono']) {
    assert.ok(doc.includes(family), `DESIGN.md missing real font family ${family}`);
    assert.ok(allCssJs.includes(family), `real CSS missing font family ${family}`);
  }
  assert.match(doc, /:root\[data-theme="dark"\] body\.recap-page/);
  assert.match(doc, /:root:not\(\[data-theme\]\) body\.recap-page/);
  assert.ok(doc.includes('@media (prefers-color-scheme: dark)'));
});

test('the token move keeps exact rendered values and uses the new tokens', () => {
  const site = siteLightTokens();
  const recap = recapLightTokens();
  const expected = {
    site: {
      'overlay-scrim': 'rgba(0, 0, 0, 0.45)',
      'shadow-pill': '0 2px 10px rgba(0, 0, 0, 0.12)',
      'shadow-toast': '0 6px 20px rgba(0, 0, 0, 0.22)',
      'shadow-dialog': '0 18px 48px rgba(0, 0, 0, 0.28)',
      'shadow-tooltip': '0 4px 14px rgba(0, 0, 0, 0.22)',
    },
    recap: {
      'recap-poster-scrim': 'rgba(14, 15, 13, 0.78)',
      'recap-poster-scrim-ink': '#f4f3ec',
      'recap-dialog-scrim': 'rgba(10, 11, 9, 0.5)',
      'recap-hatch-line': 'rgba(233, 178, 93, 0.16)',
      'recap-shadow-stats': '0 12px 26px -20px rgba(0, 0, 0, 0.5)',
    },
  };
  for (const [name, value] of Object.entries(expected.site)) assert.equal(site[name], value, `--${name}`);
  for (const [name, value] of Object.entries(expected.recap)) assert.equal(recap[name], value, `--${name}`);

  const pill = rule(siteCss, '.suggest-pill');
  assert.match(pill, /box-shadow:\s*var\(--shadow-pill\)/);
  assert.doesNotMatch(pill, /rgba\(/);
  assert.match(rule(siteCss, '.suggest-toast'), /box-shadow:\s*var\(--shadow-toast\)/);
  assert.match(rule(siteCss, '.suggest-dialog__backdrop'), /background:\s*var\(--overlay-scrim\)/);
  assert.match(rule(siteCss, '.suggest-dialog__panel'), /box-shadow:\s*var\(--shadow-dialog\)/);
  const tooltip = siteCss.slice(siteCss.indexOf('.gh-tooltip {'));
  assert.match(tooltip.slice(0, tooltip.indexOf('}')), /box-shadow:\s*var\(--shadow-tooltip\)/);

  const poster = rule(recapCss, '.poster-tile__time');
  assert.match(poster, /background:\s*var\(--recap-poster-scrim\)/);
  assert.match(poster, /color:\s*var\(--recap-poster-scrim-ink\)/);
  assert.doesNotMatch(poster, /rgba\(|#f4f3ec/);
  assert.match(rule(recapCss, '.recap-dialog__backdrop'), /background:\s*var\(--recap-dialog-scrim\)/);
  const hatch = rule(recapCss, '.recap-hero__hatch');
  assert.match(hatch, /repeating-linear-gradient\(118deg, var\(--recap-hatch-line\)/);
  assert.doesNotMatch(hatch, /rgba\(233, 178, 93/);
  const stats = rule(recapCss, '.leaderboard-public .site-stats__item');
  assert.match(stats, /var\(--recap-line-strong\)/);
  assert.doesNotMatch(stats, /recap-shadow-stats|gradient|box-shadow/);

  const spacing = rule(siteCss, '.site-stats');
  assert.match(spacing, /gap:\s*var\(--space-3\)/);
  assert.match(spacing, /margin-top:\s*var\(--space-5\)/);
  assert.match(rule(siteCss, '.site-stats__head'), /gap:\s*var\(--space-2\)/);
  assert.match(rule(siteCss, '.site-footer__row'), /gap:\s*var\(--space-4\)/);
});
