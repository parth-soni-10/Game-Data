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
    tokens[match[1]] = match[2].replace(/\s+/g, ' ').trim();
  }
  return tokens;
}

function tokensIn(block) {
  const tokens = {};
  for (const match of block.matchAll(/--([a-z0-9-]+):\s*([^;]+);/g)) {
    tokens[match[1]] = match[2].replace(/\s+/g, ' ').trim();
  }
  return tokens;
}

function darkTokens(selector = ':root[data-theme="dark"] body.recap-page') {
  const start = css.indexOf(`${selector} {`);
  assert.ok(start >= 0, `dark theme token block exists: ${selector}`);
  const end = css.indexOf('\n}', start);
  return tokensIn(css.slice(start, end));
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

test('dark-theme surfaces use green-tinted values with the amber accent', () => {
  const tokens = darkTokens();
  assert.equal(tokens['recap-canvas'], '#09100d');
  assert.equal(tokens['recap-frame'], '#0b130f');
  assert.equal(tokens['recap-side'], '#070c0a');
  assert.equal(tokens['recap-bg'], '#0d1511');
  assert.equal(tokens['recap-panel'], '#141d18');
  assert.equal(tokens['recap-panel-2'], '#19241e');
  assert.equal(tokens['recap-soft'], '#1b2821');
  assert.equal(tokens['recap-field'], '#0a120e');
  assert.equal(tokens['recap-overlay'], '#1e2b24');
  assert.equal(tokens['recap-edge-top'], '#466052');
  assert.equal(tokens['recap-hover'], '#203029');
  assert.equal(tokens['recap-line'], '#26362e');
  assert.equal(tokens['recap-line-strong'], '#3c5245');
  assert.equal(tokens['recap-text'], '#e2eae3');
  assert.equal(tokens['recap-muted'], '#9aaba2');
  assert.equal(tokens['recap-faint'], '#b6c5bd');
  assert.equal(tokens['recap-accent'], '#e9b25d');
  assert.equal(tokens['recap-warn'], '#edc07f');
  assert.equal(tokens['recap-good'], '#a8c99a');
  assert.equal(tokens['recap-bad'], '#e5a095');
  const mediaStart = css.indexOf('@media (prefers-color-scheme: dark)');
  const mediaBlock = css.slice(mediaStart, css.indexOf('\n  }\n}', mediaStart));
  const mediaTokens = tokensIn(mediaBlock);
  assert.deepEqual(mediaTokens, tokens, 'the explicit and system dark blocks must match');
});

test('dark-theme text, chips and button labels pass WCAG AA on their real surfaces', () => {
  const tokens = darkTokens();
  const textColor = (name) => {
    const value = tokens[name];
    assert.match(value, /^#[0-9a-fA-F]{6}$/, `--${name} is a hex colour`);
    return value;
  };
  const surfaces = [
    textColor('recap-canvas'),
    textColor('recap-frame'),
    textColor('recap-side'),
    textColor('recap-bg'),
    textColor('recap-panel'),
    textColor('recap-panel-2'),
    textColor('recap-soft'),
    textColor('recap-field'),
    textColor('recap-overlay'),
    textColor('recap-hover'),
    ...hexStops(tokens['recap-sidecard-bg']),
    ...hexStops(tokens['recap-hero-bg']),
    ...hexStops(tokens['recap-chart-bg']),
  ];
  for (const name of ['recap-text', 'recap-muted', 'recap-faint']) {
    const fg = textColor(name);
    for (const surface of surfaces) {
      assert.ok(
        contrast(fg, surface) >= 4.5,
        `dark ${name} ${fg} on ${surface}: ${contrast(fg, surface).toFixed(2)}`,
      );
    }
  }
  assert.ok(luminance(textColor('recap-faint')) > luminance(textColor('recap-muted')), 'faint is a step above muted');
  const accent = textColor('recap-accent');
  for (const surface of surfaces) {
    assert.ok(
      contrast(accent, surface) >= 3,
      `dark accent ${accent} on ${surface}: ${contrast(accent, surface).toFixed(2)}`,
    );
  }
  const panel = textColor('recap-panel');
  const accentSoft = mix(accent, panel, 0.13);
  const goodChip = mix(textColor('recap-good'), panel, 0.10);
  const badChip = mix(textColor('recap-bad'), panel, 0.10);
  const warnChip = mix(textColor('recap-warn'), panel, 0.12);
  const pairs = [
    ['text on accent-soft', textColor('recap-text'), accentSoft],
    ['accent on accent-soft', accent, accentSoft],
    ['on-accent on accent', textColor('recap-on-accent'), accent],
    ['on-ink on ink', textColor('recap-on-ink'), textColor('recap-ink')],
    ['good chip', textColor('recap-good'), goodChip],
    ['bad chip', textColor('recap-bad'), badChip],
    ['warn chip', textColor('recap-warn'), warnChip],
    ['good on panel', textColor('recap-good'), panel],
    ['bad on panel', textColor('recap-bad'), panel],
    ['warn on panel', textColor('recap-warn'), panel],
  ];
  for (const [label, fg, bg] of pairs) {
    assert.ok(contrast(fg, bg) >= 4.5, `dark ${label} ${fg} on ${bg}: ${contrast(fg, bg).toFixed(2)}`);
  }
});

test('the light-theme good chip text passes WCAG AA on its tinted background', () => {
  const tokens = lightTokens();
  const good = tokens['recap-good'];
  const chipBg = mix(good, tokens['recap-panel'], 0.10);
  assert.ok(contrast(good, chipBg) >= 4.5, `good ${good} on ${chipBg}: ${contrast(good, chipBg).toFixed(2)}`);
});

function ruleBlock(selector) {
  const start = css.indexOf(`${selector} {`);
  assert.ok(start >= 0, `rule exists: ${selector}`);
  const end = css.indexOf('\n}', start);
  return css.slice(start, end);
}

test('the light-theme bad change pill and danger button text pass WCAG AA', () => {
  const tokens = lightTokens();
  const bad = tokens['recap-bad'];
  assert.match(bad, /^#[0-9a-fA-F]{6}$/, '--recap-bad is a hex colour');
  const pill = ruleBlock('.recap-change[data-tone="bad"]');
  assert.match(
    pill,
    /background:\s*color-mix\(in srgb, var\(--recap-bad\) 10%, var\(--recap-panel\)\)/,
    'the change pill mixes 10% bad into the panel colour',
  );
  assert.match(pill, /color:\s*var\(--recap-bad\)/, 'the change pill text uses the bad colour');
  const pillBg = mix(bad, tokens['recap-panel'], 0.10);
  assert.ok(contrast(bad, pillBg) >= 4.5, `bad pill ${bad} on ${pillBg}: ${contrast(bad, pillBg).toFixed(2)}`);
  assert.ok(
    contrast(bad, tokens['recap-panel']) >= 4.5,
    `bad text on panel ${bad} on ${tokens['recap-panel']}: ${contrast(bad, tokens['recap-panel']).toFixed(2)}`,
  );
  assert.ok(
    contrast(tokens['recap-on-bad'], bad) >= 4.5,
    `on-bad on bad ${tokens['recap-on-bad']} on ${bad}: ${contrast(tokens['recap-on-bad'], bad).toFixed(2)}`,
  );
});

test('the active sidebar and phone nav count pills pass WCAG AA in light and dark', () => {
  const light = lightTokens();
  const dark = darkTokens();
  const selectors = [
    '.recap-nav__row.is-active .recap-nav__count',
    '.recap-mobilenav__row.is-active .recap-nav__count',
  ];
  for (const selector of selectors) {
    const rule = ruleBlock(selector);
    const mixRule = /color-mix\(in srgb, var\(--recap-ink\) (\d+)%, transparent\)/.exec(rule);
    assert.ok(mixRule, `${selector} mixes the ink token into the count background`);
    assert.match(rule, /color:\s*var\(--recap-on-accent\)/, `${selector} text uses the on-accent colour`);
    const part = Number(mixRule[1]) / 100;
    for (const [theme, tokens] of [['light', light], ['dark', dark]]) {
      const bg = mix(tokens['recap-ink'], tokens['recap-accent'], part);
      const ratio = contrast(tokens['recap-on-accent'], bg);
      assert.ok(
        ratio >= 4.5,
        `${theme} active count ${tokens['recap-on-accent']} on ${bg}: ${ratio.toFixed(2)}`,
      );
    }
  }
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

test('the hide zero play time button uses dashboard button markup and pressed theme styles', () => {
  const manageHead = html.slice(
    html.indexOf('<section class="recap-section recap-manage"'),
    html.indexOf('id="action-note"'),
  );
  assert.match(
    manageHead,
    /<div class="recap-section__head">[\s\S]*<div class="recap-manage__actions">\s*<button class="recap-button" type="button" id="hide-zero-games" aria-pressed="false" aria-controls="games">Hide games with 0 play time<\/button>/,
    'the toggle sits in the Manage games header with the shared button style and default off state',
  );
  assert.match(
    html,
    /<p class="games__empty" id="games-empty" role="status" hidden>No games with play time yet\.<\/p>/,
    'the empty note is present and hidden by default',
  );
  assert.match(js, /let hideZeroPlaytime = false;/);
  assert.match(js, /setAttribute\('aria-pressed', hideZeroPlaytime \? 'true' : 'false'\)/);
  const actions = ruleBlock('.recap-manage__actions');
  assert.match(actions, /display:\s*flex/);
  assert.match(actions, /flex-wrap:\s*wrap/);
  const pressed = ruleBlock('.recap-manage__actions .recap-button[aria-pressed="true"]');
  assert.match(pressed, /border-color:\s*var\(--recap-accent\)/);
  assert.match(pressed, /background:\s*var\(--recap-accent-soft\)/);
  assert.match(pressed, /color:\s*var\(--recap-accent\)/);
  const hover = ruleBlock('.recap-manage__actions .recap-button[aria-pressed="true"]:hover');
  assert.match(hover, /background:\s*color-mix\(in srgb, var\(--recap-accent\) 8%, var\(--recap-panel\)\)/);
  const light = lightTokens();
  const dark = darkTokens();
  assert.ok(
    contrast(light['recap-accent'], light['recap-accent-soft']) >= 4.5,
    'light pressed toggle text passes WCAG AA on its soft accent background',
  );
  const lightHover = mix(light['recap-accent'], light['recap-panel'], 0.08);
  assert.ok(
    contrast(light['recap-accent'], lightHover) >= 4.5,
    `light pressed toggle hover text on ${lightHover}`,
  );
  const darkSoft = mix(dark['recap-accent'], dark['recap-panel'], 0.13);
  assert.ok(
    contrast(dark['recap-accent'], darkSoft) >= 4.5,
    'dark pressed toggle text passes WCAG AA on its soft accent background',
  );
  const darkHover = mix(dark['recap-accent'], dark['recap-panel'], 0.08);
  assert.ok(
    contrast(dark['recap-accent'], darkHover) >= 4.5,
    `dark pressed toggle hover text on ${darkHover}`,
  );
  assert.match(ruleBlock('.recap-page .game[hidden]'), /display:\s*none/);
  assert.match(ruleBlock('.games__empty[hidden]'), /display:\s*none/);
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
