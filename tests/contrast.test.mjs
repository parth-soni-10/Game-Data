// Text contrast checks for the public site and dashboard theme tokens.
// Parth's rule: every text colour passes WCAG AA 4.5:1 against its real
// background. The browser audit also checks rendered pages, hover and focus
// states; this test catches token and component-rule regressions after copy or
// colour changes because the CI web job runs the full test suite.
// Run with: node --test tests/contrast.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const siteCss = readFileSync(new URL('../web/css/site.css', import.meta.url), 'utf8');
const recapCss = readFileSync(new URL('../web/css/recap.css', import.meta.url), 'utf8');
const pagesCss = readFileSync(new URL('../web/css/pages.css', import.meta.url), 'utf8');
const ci = readFileSync(new URL('../.github/workflows/ci.yml', import.meta.url), 'utf8');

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

function siteTokens(theme) {
  if (theme === 'light') {
    const start = siteCss.indexOf(':root {');
    assert.ok(start >= 0, 'site light token block exists');
    return tokensIn(blockAfter(siteCss, start));
  }
  const media = siteCss.indexOf('@media (prefers-color-scheme: dark)');
  assert.ok(media >= 0, 'site dark media block exists');
  const start = siteCss.indexOf(':root {', media);
  assert.ok(start >= 0, 'site dark token block exists');
  return tokensIn(blockAfter(siteCss, start));
}

function recapTokens(theme, system = false) {
  let selector = '.recap-page {';
  if (theme === 'dark') selector = ':root[data-theme="dark"] body.recap-page {';
  let start;
  if (system) {
    const media = recapCss.indexOf('@media (prefers-color-scheme: dark)');
    assert.ok(media >= 0, 'recap dark media block exists');
    start = recapCss.indexOf(':root:not([data-theme]) body.recap-page {', media);
  } else {
    start = recapCss.indexOf(selector);
  }
  assert.ok(start >= 0, `recap token block exists: ${selector}`);
  return tokensIn(blockAfter(recapCss, start));
}

function parseColor(value) {
  if (!value) return null;
  const text = value.trim();
  const hex = /^#([0-9a-f]{3}|[0-9a-f]{6})$/i.exec(text);
  if (hex) {
    const raw = hex[1].length === 3 ? [...hex[1]].map((c) => c + c).join('') : hex[1];
    return [0, 2, 4].map((i) => parseInt(raw.slice(i, i + 2), 16)).concat(1);
  }
  const rgb = /^rgba?\(([^)]+)\)$/i.exec(text);
  if (rgb) {
    const parts = rgb[1].split(/[ ,/]+/).filter(Boolean).map(Number);
    return [parts[0], parts[1], parts[2], parts.length > 3 ? parts[3] : 1];
  }
  return null;
}

function composite(fg, bg) {
  const a = fg[3];
  return [
    fg[0] * a + bg[0] * (1 - a),
    fg[1] * a + bg[1] * (1 - a),
    fg[2] * a + bg[2] * (1 - a),
    1,
  ];
}

function luminance(color) {
  const [r, g, b] = color.slice(0, 3).map((v) => {
    const c = v / 255;
    return c <= 0.03928 ? c / 12.92 : ((c + 0.055) / 1.055) ** 2.4;
  });
  return 0.2126 * r + 0.7152 * g + 0.0722 * b;
}

function contrast(fgValue, bgValue) {
  const fg = parseColor(fgValue);
  const bg = parseColor(bgValue);
  assert.ok(fg, `valid foreground colour: ${fgValue}`);
  assert.ok(bg, `valid background colour: ${bgValue}`);
  const la = luminance(fg);
  const lb = luminance(bg);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

function token(tokens, name) {
  const value = tokens[name];
  assert.ok(value, `missing token --${name}`);
  return value;
}

function hexStops(value) {
  return [...value.matchAll(/#[0-9a-fA-F]{6}/g)].map((m) => m[0].toLowerCase());
}

function mix(fgValue, bgValue, part) {
  const fg = parseColor(fgValue);
  const bg = parseColor(bgValue);
  assert.ok(fg && bg, 'valid mix colours');
  const out = fg.slice(0, 3).map((v, i) => Math.round(v * part + bg[i] * (1 - part)));
  return `rgb(${out.join(' ')})`;
}

function assertPair(fg, bg, label) {
  const ratio = contrast(fg, bg);
  assert.ok(ratio >= 4.5, `${label}: ${fg} on ${bg}: ${ratio.toFixed(2)} < 4.5`);
}

test('public site theme tokens pass 4.5:1 for all real text/background pairs', () => {
  for (const theme of ['light', 'dark']) {
    const t = siteTokens(theme);
    const ink = token(t, 'ink');
    const paper = token(t, 'paper');
    const panel = token(t, 'panel');
    const muted = token(t, 'muted');
    const error = token(t, 'error');
    const accent = token(t, 'accent');
    const accentInk = token(t, 'accent-ink');
    const bandBg = token(t, 'band-bg');
    const bandInk = token(t, 'band-ink');
    const statTop = mix(accent, panel, 0.12);
    const raised = token(t, 'surface-raised');
    const surfaces = [
      ['paper', paper],
      ['panel', panel],
      ['raised', raised],
      ['stats top', statTop],
    ];
    for (const [surfaceName, surface] of surfaces) {
      for (const [name, fg] of [['ink', ink], ['muted', muted], ['error', error]]) {
        assertPair(fg, surface, `${theme} ${name} on ${surfaceName}`);
      }
    }
    assertPair(accentInk, accent, `${theme} accent-ink on accent`);
    assertPair(token(t, 'float-ink'), token(t, 'surface-float'), `${theme} float text on float surface`);
    assertPair(paper, ink, `${theme} primary button hover text`);
    assertPair(ink, paper, `${theme} primary button hover background text`);
    assertPair(bandInk, bandBg, `${theme} band text`);
    assertPair(bandBg, bandInk, `${theme} band button hover text`);
  }
});

test('dashboard theme tokens pass 4.5:1 for text, accent labels and status chips', () => {
  const light = recapTokens('light');
  const dark = recapTokens('dark');
  const darkSystem = recapTokens('dark', true);
  assert.deepEqual(dark, darkSystem, 'explicit dark and system dark recap tokens must match');
  for (const [theme, t] of [['light', light], ['dark', dark]]) {
    const surfaceTokens = ['recap-canvas', 'recap-frame', 'recap-side', 'recap-bg', 'recap-panel', 'recap-panel-2', 'recap-soft', 'recap-field', 'recap-overlay', 'recap-hover'];
    const surfaces = [
      ...surfaceTokens.map((name) => [name, token(t, name)]),
      ...hexStops(token(t, 'recap-sidecard-bg')).map((c) => ['side card', c]),
      ...hexStops(token(t, 'recap-hero-bg')).map((c) => ['hero', c]),
      ...hexStops(token(t, 'recap-chart-bg')).map((c) => ['chart', c]),
    ];
    for (const [surfaceName, surface] of surfaces) {
      for (const name of ['recap-text', 'recap-muted', 'recap-faint']) {
        assertPair(token(t, name), surface, `${theme} ${name} on ${surfaceName}`);
      }
    }
    const accent = token(t, 'recap-accent');
    const accentSoft = token(t, 'recap-accent-soft').startsWith('rgba')
      ? mix(accent, token(t, 'recap-panel'), parseColor(token(t, 'recap-accent-soft'))[3])
      : token(t, 'recap-accent-soft');
    assertPair(accent, accentSoft, `${theme} accent on accent-soft`);
    assertPair(token(t, 'recap-on-accent'), accent, `${theme} on-accent on accent`);
    assertPair(token(t, 'recap-on-ink'), token(t, 'recap-ink'), `${theme} on-ink on ink`);
    assertPair(token(t, 'recap-on-bad'), token(t, 'recap-bad'), `${theme} on-bad on bad`);
    const goodChip = mix(token(t, 'recap-good'), token(t, 'recap-panel'), 0.10);
    const badChip = mix(token(t, 'recap-bad'), token(t, 'recap-panel'), 0.10);
    assertPair(token(t, 'recap-good'), goodChip, `${theme} good text on good chip`);
    assertPair(token(t, 'recap-bad'), badChip, `${theme} bad text on bad chip`);
  }
});

test('breadcrumb separators use a 4.5:1 text token instead of a line token', () => {
  const site = siteCss.match(/\.crumbs li \+ li::before\s*\{([^}]*)\}/);
  assert.ok(site, 'site breadcrumb separator rule exists');
  assert.match(site[1], /color:\s*var\(--muted\)/);
  assert.doesNotMatch(site[1], /--line-strong/);
  const recap = siteCss.match(/\.recap-page \.crumbs li \+ li::before\s*\{([^}]*)\}/);
  assert.ok(recap, 'recap breadcrumb separator rule exists');
  assert.match(recap[1], /color:\s*var\(--recap-muted\)/);
  assert.doesNotMatch(recap[1], /--recap-line-strong/);
});

test('disabled leaderboard pager buttons keep readable text without opacity dimming', () => {
  const disabled = recapCss.match(/\.leaderboard-pager__btn:disabled\s*\{([^}]*)\}/);
  assert.ok(disabled, 'disabled pager rule exists');
  assert.doesNotMatch(disabled[1], /opacity\s*:/);
  assert.match(disabled[1], /background:\s*var\(--recap-soft\)/);
  assert.match(disabled[1], /color:\s*var\(--recap-muted\)/);
  const disabledState = recapCss.match(/\.leaderboard-pager__btn:disabled:hover,\s*\.leaderboard-pager__btn:disabled:focus-visible\s*\{([^}]*)\}/);
  assert.ok(disabledState, 'disabled pager hover/focus rule exists');
  assert.match(disabledState[1], /color:\s*var\(--recap-muted\)/);
  for (const theme of ['light', 'dark']) {
    const t = recapTokens(theme);
    assertPair(token(t, 'recap-muted'), token(t, 'recap-soft'), `${theme} disabled pager text`);
  }
});

test('disabled dashboard controls and busy content keep readable text without opacity dimming', () => {
  const button = recapCss.match(/\.recap-button:disabled,\s*\n\.recap-button:disabled:hover,\s*\n\.recap-button:disabled:active\s*\{([^}]*)\}/);
  assert.ok(button, 'disabled button rule exists');
  assert.doesNotMatch(button[1], /opacity\s*:/, 'disabled buttons must not dim text with opacity');
  assert.match(button[1], /background:\s*var\(--recap-soft\)/);
  assert.match(button[1], /color:\s*var\(--recap-muted\)/);
  assert.match(button[1], /border-color:\s*var\(--recap-line\)/);

  const action = recapCss.match(/\.recap-page \.game__action:disabled,\s*\n\.recap-page \.game__action:disabled:hover\s*\{([^}]*)\}/);
  assert.ok(action, 'disabled game action rule exists');
  assert.doesNotMatch(action[1], /opacity\s*:/, 'disabled game actions must not dim text with opacity');
  assert.match(action[1], /background:\s*var\(--recap-soft\)/);
  assert.match(action[1], /color:\s*var\(--recap-muted\)/);

  const input = recapCss.match(/\.leaderboard-input:disabled,\s*\n\.leaderboard-input\[readonly\]\s*\{([^}]*)\}/);
  assert.ok(input, 'disabled and read-only input rule exists');
  assert.doesNotMatch(input[1], /opacity\s*:/, 'read-only inputs must not dim their value with opacity');
  assert.match(input[1], /background:\s*var\(--recap-soft\)/);
  assert.match(input[1], /color:\s*var\(--recap-muted\)/);

  const busy = recapCss.match(/#recap-content\[aria-busy="true"\]\s*\{([^}]*)\}/);
  assert.ok(busy, 'busy content rule exists');
  assert.doesNotMatch(busy[1], /opacity\s*:/, 'busy content must stay at full text contrast');

  for (const theme of ['light', 'dark']) {
    const t = recapTokens(theme);
    assertPair(token(t, 'recap-muted'), token(t, 'recap-soft'), `${theme} disabled control text`);
  }
});

test('tinted hero text uses the primary text token and the accent passes the chart gradient', () => {
  const who = recapCss.match(/\.recap-who\s*\{([^}]*)\}/);
  assert.ok(who, 'recap-who rule exists');
  assert.match(who[1], /color:\s*var\(--recap-text\)/);
  const freshness = recapCss.match(/\.recap-hero \.recap-freshness\s*\{([^}]*)\}/);
  assert.ok(freshness, 'hero freshness rule exists');
  assert.match(freshness[1], /color:\s*var\(--recap-text\)/);
  const change = recapCss.match(/\.recap-change\s*\{([^}]*)\}/);
  assert.ok(change, 'recap-change rule exists');
  assert.match(change[1], /color:\s*var\(--recap-text\)/);
  const legend = recapCss.match(/\.share__legend-item\s*\{([^}]*)\}/);
  assert.ok(legend, 'share legend rule exists');
  assert.match(legend[1], /color:\s*var\(--recap-text\)/);

  for (const theme of ['light', 'dark']) {
    const t = recapTokens(theme);
    const accent = token(t, 'recap-accent');
    const bg = token(t, 'recap-chart-bg');
    const stops = [...bg.matchAll(/rgba?\([^)]+\)|#[0-9a-fA-F]{6}/g)].map((m) => ({ raw: m[0], color: parseColor(m[0]) }));
    const bases = stops.filter((s) => s.raw.startsWith('#') && s.color);
    const overlays = stops.filter((s) => s.raw.startsWith('rgb') && s.color && s.color[3] > 0 && s.color[3] < 1);
    assert.ok(bases.length && overlays.length, `${theme} chart gradient has base and overlay stops`);
    for (const base of bases) {
      for (const overlay of overlays) {
        const blended = composite(overlay.color, base.color);
        const blendedHex = `rgb(${blended.slice(0, 3).map((v) => Math.round(v)).join(' ')})`;
        assertPair(accent, blendedHex, `${theme} chart accent on ${overlay.raw} over ${base.raw}`);
        assertPair(token(t, 'recap-muted'), blendedHex, `${theme} chart muted text on ${overlay.raw} over ${base.raw}`);
      }
    }
  }
});

test('form field and quiet-button boundaries meet 3:1 with existing stroke tokens', () => {
  const input = recapCss.match(/\.leaderboard-input\s*\{([^}]*)\}/);
  assert.ok(input, 'leaderboard-input rule exists');
  assert.match(input[1], /border:\s*1px solid var\(--recap-muted\)/);
  assert.doesNotMatch(input[1], /--recap-line-strong/);
  for (const theme of ['light', 'dark']) {
    const t = recapTokens(theme);
    const stroke = token(t, 'recap-muted');
    for (const surface of ['recap-field', 'recap-panel', 'recap-bg', 'recap-canvas']) {
      const ratio = contrast(stroke, token(t, surface));
      assert.ok(ratio >= 3, `${theme} input stroke on ${surface}: ${ratio.toFixed(2)} < 3`);
    }
  }

  for (const selector of ['.suggest-pill', '.suggest-close']) {
    const rule = siteCss.match(new RegExp(`\\${selector}\\s*\\{([^}]*)\\}`));
    assert.ok(rule, `${selector} rule exists`);
    assert.match(rule[1], /border:\s*1px solid var\(--line-control\)/);
    assert.doesNotMatch(rule[1], /--line-strong/);
  }
  for (const theme of ['light', 'dark']) {
    const site = siteTokens(theme);
    const recap = recapTokens(theme);
    const stroke = token(site, 'line-control');
    const surfaces = [
      ['site paper', token(site, 'paper')],
      ['site panel', token(site, 'panel')],
      ['recap canvas', token(recap, 'recap-canvas')],
      ['recap frame', token(recap, 'recap-frame')],
      ['recap panel', token(recap, 'recap-panel')],
    ];
    for (const [name, surface] of surfaces) {
      const ratio = contrast(stroke, surface);
      assert.ok(ratio >= 3, `${theme} ${stroke} on ${name}: ${ratio.toFixed(2)} < 3`);
    }
  }
});

test('demo badge and stale warning text pass on their real tinted backgrounds', () => {
  const badge = pagesCss.match(/\.demo-page__bar \.demo-page__badge\s*\{([^}]*)\}/);
  assert.ok(badge, 'demo badge override rule exists');
  assert.match(badge[1], /color:\s*var\(--band-ink\)/);
  assert.doesNotMatch(badge[1], /#[0-9a-f]{3,8}/i);
  const bar = pagesCss.match(/\.demo-page__bar\s*\{([^}]*)\}/);
  assert.ok(bar, 'demo bar rule exists');
  assert.match(bar[1], /gap:\s*var\(--space-2\) var\(--space-4\)/);

  for (const theme of ['light', 'dark']) {
    const site = siteTokens(theme);
    assertPair(token(site, 'band-ink'), token(site, 'band-bg'), `${theme} demo badge text on band`);
  }

  function rgbString(color) {
    return `rgb(${color.slice(0, 3).map((value) => Math.round(value)).join(' ')})`;
  }
  for (const theme of ['light', 'dark']) {
    const t = recapTokens(theme);
    const warn = token(t, 'recap-warn');
    const surfaces = [token(t, 'recap-panel'), token(t, 'recap-bg'), token(t, 'recap-field')];
    const hero = token(t, 'recap-hero-bg');
    const stops = [...hero.matchAll(/rgba?\([^)]+\)|#[0-9a-fA-F]{6}/g)]
      .map((match) => parseColor(match[0]))
      .filter(Boolean);
    const bases = stops.filter((color) => color[3] === 1);
    const overlays = stops.filter((color) => color[3] > 0 && color[3] < 1);
    for (const base of bases) {
      for (const overlay of overlays) surfaces.push(rgbString(composite(overlay, base)));
    }
    for (const surface of surfaces) {
      const chip = mix(warn, surface, 0.12);
      assertPair(warn, chip, `${theme} stale warning text on its tinted chip over ${surface}`);
    }
  }
});

test('the CI web job runs the contrast test on every pull request and main push', () => {
  assert.match(ci, /on:\s*\n\s+pull_request:/);
  assert.match(ci, /push:\s*\n\s+branches:\s*\[main\]/);
  const webJob = ci.slice(ci.indexOf('  web:'));
  assert.match(webJob, /node --test tests\/\*\.test\.mjs/);
});
