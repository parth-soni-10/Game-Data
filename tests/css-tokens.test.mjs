// Design-token guard tests. The guard fails on a raw colour literal and on a
// new raw spacing/radius value that is not in the frozen legacy baseline.
// Run with: node --test tests/css-tokens.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { scanCss, checkTokens } from '../scripts/check-css-tokens.mjs';

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const pagesCss = read('web/css/pages.css');
const recapCss = read('web/css/recap.css');
const ci = read('.github/workflows/ci.yml');

test('no raw colour literals and no new raw spacing or radius values in the site CSS', () => {
  const { colors, newRaw, baseline } = checkTokens();
  assert.equal(colors.length, 0, `raw colour literals: ${colors.map((item) => item.id).join(', ')}`);
  assert.equal(newRaw.length, 0, `new raw spacing/radius: ${newRaw.map((item) => item.id).join(', ')}`);
  assert.ok(baseline.size > 0, 'the legacy one-off baseline is present');
});

test('the demo page uses tokens instead of the removed spacing and radius one-offs', () => {
  const selectors = new Set([
    '.demo-page h1',
    '.demo-page__bar',
    '.demo-page__badge',
    '.demo-page__bar .demo-page__badge',
    '.demo-page__link',
    '.demo-frame-wrap',
    '.demo-page__note',
  ]);
  const leftover = scanCss().raw.filter((item) => item.file === 'pages.css' && selectors.has(item.selector));
  assert.deepEqual(leftover, [], 'the demo page rules have no frozen one-offs');
  assert.match(pagesCss, /\.demo-page__bar \.demo-page__badge\s*\{[^}]*color:\s*var\(--band-ink\)/);
  assert.match(pagesCss, /\.demo-page__bar\s*\{[^}]*gap:\s*var\(--space-2\) var\(--space-4\)/);
  assert.match(pagesCss, /\.demo-page__bar\s*\{[^}]*padding:\s*var\(--space-4\)/);
  assert.match(pagesCss, /\.demo-frame-wrap\s*\{[^}]*border-radius:\s*var\(--radius-card\)/);
  assert.match(pagesCss, /\.demo-page__link\s*\{[^}]*border-radius:\s*var\(--radius-pill\)/);
});

test('the theme icon button keeps a 44px target and cannot shrink', () => {
  const rule = recapCss.match(/\.recap-icon-button\s*\{([^}]*)\}/);
  assert.ok(rule, 'theme icon button rule exists');
  assert.match(rule[1], /flex:\s*none/);
  assert.match(rule[1], /width:\s*2\.75rem/);
  assert.match(rule[1], /height:\s*2\.75rem/);
});

test('CI runs the raw-value guard in the web job', () => {
  const webJob = ci.slice(ci.indexOf('  web:'));
  assert.match(webJob, /node scripts\/check-css-tokens\.mjs/);
});
