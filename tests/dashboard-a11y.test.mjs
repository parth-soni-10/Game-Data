// Accessibility checks for the dashboard page: light-theme text contrast,
// the export button name, and the rhythm chart control nesting.
// Run with: node --test tests/dashboard-a11y.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const css = readFileSync(new URL('../web/css/recap.css', import.meta.url), 'utf8');
const html = readFileSync(new URL('../web/dashboard.html', import.meta.url), 'utf8');
const js = readFileSync(new URL('../web/js/dashboard.js', import.meta.url), 'utf8');

function lightTokens() {
  const start = css.indexOf('.recap-page {');
  assert.ok(start >= 0, 'light theme token block exists');
  const end = css.indexOf('\n}', start);
  const block = css.slice(start, end);
  const tokens = {};
  for (const match of block.matchAll(/--([a-z0-9-]+):\s*([^;]+);/g)) {
    tokens[match[1]] = match[2].trim();
  }
  return tokens;
}

function rgb(hex) {
  const m = /^#([0-9a-f]{6})$/i.exec(hex.trim());
  assert.ok(m, `hex colour: ${hex}`);
  return [0, 2, 4].map((i) => parseInt(m[1].slice(i, i + 2), 16));
}

function luminance(color) {
  const [r, g, b] = rgb(color).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(a, b) {
  const la = luminance(a);
  const lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

function hexStops(value) {
  return [...value.matchAll(/#[0-9a-fA-F]{6}/g)].map((m) => m[0].toLowerCase());
}

function mix(fg, bg, part) {
  const a = rgb(fg);
  const b = rgb(bg);
  return `#${a.map((v, i) => Math.round(v * part + b[i] * (1 - part)).toString(16).padStart(2, '0')).join('')}`;
}

test('light-theme faint and muted text passes WCAG AA on every light surface', () => {
  const tokens = lightTokens();
  const text = (name) => {
    const value = tokens[name];
    assert.match(value, /^#[0-9a-fA-F]{6}$/, `--${name} is a hex colour`);
    return value;
  };
  const faint = text('recap-faint');
  const muted = text('recap-muted');
  const surfaces = [
    tokens['recap-side'],
    tokens['recap-bg'],
    tokens['recap-panel'],
    tokens['recap-frame'],
    tokens['recap-panel-2'],
    tokens['recap-soft'],
    ...hexStops(tokens['recap-sidecard-bg']),
  ];
  for (const surface of surfaces) {
    assert.ok(contrast(faint, surface) >= 4.5, `faint ${faint} on ${surface}: ${contrast(faint, surface).toFixed(2)}`);
  }
  const mutedSurfaces = [
    ...surfaces,
    ...hexStops(tokens['recap-hero-bg']),
    ...hexStops(tokens['recap-chart-bg']),
  ];
  for (const surface of mutedSurfaces) {
    assert.ok(contrast(muted, surface) >= 4.5, `muted ${muted} on ${surface}: ${contrast(muted, surface).toFixed(2)}`);
  }
  assert.ok(luminance(faint) > luminance(muted), 'faint stays lighter than muted to keep the hierarchy');
});

test('the light-theme good chip text passes WCAG AA on its tinted background', () => {
  const tokens = lightTokens();
  const good = tokens['recap-good'];
  const chipBg = mix(good, tokens['recap-panel'], 0.10);
  assert.ok(contrast(good, chipBg) >= 4.5, `good ${good} on ${chipBg}: ${contrast(good, chipBg).toFixed(2)}`);
});

test('the export button accessible name includes its visible label', () => {
  const match = /<button\b[^>]*\bid="export-week"[^>]*>([\s\S]*?)<\/button>/.exec(html);
  assert.ok(match, 'export button exists');
  const opening = match[0].slice(0, match[0].indexOf('>') + 1);
  const visible = match[1].replace(/<[^>]+>/g, '').replace(/\s+/g, ' ').trim();
  const label = /aria-label="([^"]+)"/.exec(opening);
  assert.ok(label, 'export button has an aria-label');
  assert.equal(visible, 'Export');
  assert.ok(label[1].includes(visible), `accessible name "${label[1]}" includes visible label "${visible}"`);
  assert.equal(label[1], 'Export this week');
});

test('the rhythm chart keeps its controls out of an interactive wrapper', () => {
  const tag = /<div\b[^>]*\bid="recap-bars"[^>]*>/.exec(html);
  assert.ok(tag, 'rhythm chart wrapper exists');
  const role = /role="([^"]+)"/.exec(tag[0]);
  assert.ok(role, 'rhythm chart wrapper has a role');
  assert.equal(role[1], 'group', 'wrapper is a non-interactive group');
  assert.doesNotMatch(js, /els\.bars\.setAttribute\(\s*['"]role['"]/, 'script does not add an interactive role');
  assert.match(js, /zone\.type = 'button'/, 'day zones are buttons');
  assert.match(js, /els\.bars\.setAttribute\(\s*'aria-label'/, 'script labels the chart group');
});
