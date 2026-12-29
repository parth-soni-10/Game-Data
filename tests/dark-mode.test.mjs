// Dark-mode finish guard: tinted surfaces, elevation, dim nav, softened
// status colors, near-white text, lit card top edges, dimmed light images and
// the hero photo scrim. Runs in the normal suite.
// Run with: node --test tests/dark-mode.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const siteCss = read('web/css/site.css');
const recapCss = read('web/css/recap.css');
const leaderboardCss = read('web/css/leaderboard.css');
const pagesCss = read('web/css/pages.css');
const wrappedCss = read('web/css/wrapped.css');
const homeCritical = read('scripts/critical-css/home.css');
const loginCritical = read('scripts/critical-css/login.css');
const leaderboardCritical = read('scripts/critical-css/leaderboard.css');
const dashboardHtml = read('web/dashboard.html');
const leaderboardHtml = read('web/leaderboard.html');
const dashboardJs = read('web/js/dashboard.js');
const leaderboardJs = read('web/js/leaderboard.js');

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

function siteLight(css) {
  return tokensIn(blockAfter(css, css.indexOf(':root {')));
}

function siteDark(css) {
  const media = css.indexOf('@media (prefers-color-scheme: dark)');
  assert.ok(media >= 0, 'site dark media block exists');
  return tokensIn(blockAfter(css, css.indexOf(':root {', media)));
}

function recapLight(css) {
  return tokensIn(blockAfter(css, css.indexOf('.recap-page {')));
}

function recapDark(css, system = false) {
  let start;
  if (system) {
    const media = css.indexOf('@media (prefers-color-scheme: dark)');
    assert.ok(media >= 0, 'recap system dark media block exists');
    start = css.indexOf(':root:not([data-theme]) body.recap-page {', media);
  } else {
    start = css.indexOf(':root[data-theme="dark"] body.recap-page {');
  }
  assert.ok(start >= 0, 'recap dark token block exists');
  return tokensIn(blockAfter(css, start));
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
  assert.ok(fg && bg, `valid colours: ${fgValue} on ${bgValue}`);
  const la = luminance(fg);
  const lb = luminance(bg);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

function hexStops(value) {
  return [...value.matchAll(/#[0-9a-fA-F]{6}/g)].map((m) => m[0].toLowerCase());
}

function mix(fgValue, bgValue, part) {
  const fg = parseColor(fgValue);
  const bg = parseColor(bgValue);
  const out = fg.slice(0, 3).map((v, i) => Math.round(v * part + bg[i] * (1 - part)));
  return `rgb(${out.join(' ')})`;
}

function assertPair(fg, bg, label) {
  const ratio = contrast(fg, bg);
  assert.ok(ratio >= 4.5, `${label}: ${fg} on ${bg}: ${ratio.toFixed(2)} < 4.5`);
}

function rule(css, selector) {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = css.match(new RegExp(`${escaped}\\s*\\{([^}]*)\\}`));
  assert.ok(match, `missing rule: ${selector}`);
  return match[1];
}

function darkMediaBlocks(css) {
  const blocks = [];
  let index = 0;
  while ((index = css.indexOf('@media (prefers-color-scheme: dark)', index)) >= 0) {
    blocks.push(blockAfter(css, index));
    index += 10;
  }
  return blocks.join('\n');
}

test('dark tokens match across site, leaderboard and critical CSS; light tokens are unchanged', () => {
  const siteDarkRef = siteDark(siteCss);
  for (const [name, css] of [['leaderboard.css', leaderboardCss], ['critical home', homeCritical], ['critical login', loginCritical], ['critical leaderboard', leaderboardCritical]]) {
    assert.deepEqual(siteDark(css), siteDarkRef, `${name} site dark tokens must match site.css`);
  }
  const recapDarkRef = recapDark(recapCss);
  const recapSystemRef = recapDark(recapCss, true);
  assert.deepEqual(recapSystemRef, recapDarkRef, 'recap explicit and system dark tokens must match');
  for (const [name, css] of [['leaderboard.css', leaderboardCss], ['critical leaderboard', leaderboardCritical]]) {
    assert.deepEqual(recapDark(css), recapDarkRef, `${name} explicit recap dark tokens must match recap.css`);
    assert.deepEqual(recapDark(css, true), recapDarkRef, `${name} system recap dark tokens must match recap.css`);
  }

  const siteLightTokens = siteLight(siteCss);
  const expectedSiteLight = {
    paper: '#f4f1e8',
    panel: '#eae7da',
    ink: '#1c2215',
    muted: '#535b46',
    accent: '#c6ee4a',
    error: '#962913',
    'surface-raised': '#eae7da',
    'surface-float': '#1c2215',
    'float-ink': '#f4f1e8',
    'edge-top': '#d8d4c3',
  };
  for (const [name, value] of Object.entries(expectedSiteLight)) assert.equal(siteLightTokens[name], value, `light --${name} changed`);

  const recapLightTokens = recapLight(recapCss);
  const expectedRecapLight = {
    'recap-canvas': '#f1f1f5',
    'recap-side': '#f5f5f8',
    'recap-panel': '#ffffff',
    'recap-text': '#1b1d24',
    'recap-accent': '#4053d6',
    'recap-good': '#2e7a59',
    'recap-bad': '#b14034',
    'recap-warn': '#6b4812',
    'recap-overlay': '#ffffff',
    'recap-edge-top': '#e8e9f0',
  };
  for (const [name, value] of Object.entries(expectedRecapLight)) assert.equal(recapLightTokens[name], value, `light --${name} changed`);
});

test('dark backgrounds are tinted green and darker than their elevated surfaces and sidebar', () => {
  const site = siteDark(siteCss);
  assert.ok(parseColor(site.paper)[1] > parseColor(site.paper)[0], 'site paper is green-tinted');
  assert.ok(parseColor(site.paper)[1] > parseColor(site.paper)[2], 'site paper is green-tinted');
  assert.ok(luminance(parseColor(site.panel)) > luminance(parseColor(site.paper)), 'site panel lighter than paper');
  assert.ok(luminance(parseColor(site['surface-raised'])) > luminance(parseColor(site.panel)), 'site raised lighter than panel');
  assert.ok(luminance(parseColor(site['surface-float'])) > luminance(parseColor(site.panel)), 'site float lighter than panel');
  assert.equal(site['surface-raised'], '#222a1f');
  assert.equal(site['surface-float'], '#222a1f');
  assert.equal(site['float-ink'], '#f0efe4');

  const recap = recapDark(recapCss);
  for (const name of ['recap-canvas', 'recap-frame', 'recap-side', 'recap-bg', 'recap-panel', 'recap-panel-2', 'recap-overlay']) {
    const [r, g, b] = parseColor(recap[name]);
    assert.ok(g > r && g > b, `${name} is green-tinted`);
    assert.notEqual(`${r},${g},${b}`, '0,0,0', `${name} is not pure black`);
  }
  assert.ok(luminance(parseColor(recap['recap-panel'])) > luminance(parseColor(recap['recap-bg'])), 'panel lighter than body');
  assert.ok(luminance(parseColor(recap['recap-panel-2'])) > luminance(parseColor(recap['recap-panel'])), 'panel-2 lighter than panel');
  assert.ok(luminance(parseColor(recap['recap-overlay'])) > luminance(parseColor(recap['recap-panel'])), 'overlay lighter than panel');
  assert.ok(luminance(parseColor(recap['recap-hover'])) > luminance(parseColor(recap['recap-panel'])), 'hover lighter than panel');
  assert.ok(luminance(parseColor(recap['recap-side'])) < luminance(parseColor(recap['recap-bg'])), 'sidebar dimmer than body');
  assert.ok(luminance(parseColor(recap['recap-field'])) < luminance(parseColor(recap['recap-bg'])), 'field darker than body');
});

test('dark text, softened accents and status colors meet 4.5:1 on every surface', () => {
  const site = siteDark(siteCss);
  for (const [label, fg, bg] of [
    ['site ink on paper', site.ink, site.paper],
    ['site muted on paper', site.muted, site.paper],
    ['site error on paper', site.error, site.paper],
    ['site ink on panel', site.ink, site.panel],
    ['site muted on panel', site.muted, site.panel],
    ['site error on panel', site.error, site.panel],
    ['site ink on raised', site.ink, site['surface-raised']],
    ['site muted on raised', site.muted, site['surface-raised']],
    ['site error on raised', site.error, site['surface-raised']],
    ['site float text on float', site['float-ink'], site['surface-float']],
    ['site accent-ink on accent', site['accent-ink'], site.accent],
  ]) assertPair(fg, bg, label);
  assert.notEqual(site.ink.toLowerCase(), '#ffffff', 'site dark ink is not pure white');
  assert.notEqual(site.ink.toLowerCase(), '#fff', 'site dark ink is not pure white');
  assert.notEqual(site['float-ink'].toLowerCase(), '#ffffff', 'float ink is not pure white');

  const recap = recapDark(recapCss);
  for (const text of ['recap-text', 'recap-muted', 'recap-faint']) {
    assert.notEqual(recap[text].toLowerCase(), '#ffffff', `${text} is not pure white`);
  }
  const surfaces = [
    ...['recap-canvas', 'recap-frame', 'recap-side', 'recap-bg', 'recap-panel', 'recap-panel-2',
      'recap-soft', 'recap-field', 'recap-overlay', 'recap-hover'].map((name) => [name, recap[name]]),
    ...hexStops(recap['recap-hero-bg']).map((value) => ['hero stop', value]),
    ...hexStops(recap['recap-chart-bg']).map((value) => ['chart stop', value]),
    ...hexStops(recap['recap-sidecard-bg']).map((value) => ['sidecard stop', value]),
  ];
  for (const [surfaceName, surface] of surfaces) {
    for (const text of ['recap-text', 'recap-muted', 'recap-faint']) {
      assertPair(recap[text], surface, `${text} on ${surfaceName}`);
    }
  }
  const panel = recap['recap-panel'];
  const overlay = recap['recap-overlay'];
  const goodChip = mix(recap['recap-good'], panel, 0.10);
  const badChip = mix(recap['recap-bad'], panel, 0.10);
  const warnChip = mix(recap['recap-warn'], panel, 0.12);
  for (const [label, fg, bg] of [
    ['good on panel', recap['recap-good'], panel],
    ['bad on panel', recap['recap-bad'], panel],
    ['warn on panel', recap['recap-warn'], panel],
    ['good on overlay', recap['recap-good'], overlay],
    ['bad on overlay', recap['recap-bad'], overlay],
    ['warn on overlay', recap['recap-warn'], overlay],
    ['good chip', recap['recap-good'], goodChip],
    ['bad chip', recap['recap-bad'], badChip],
    ['warn chip', recap['recap-warn'], warnChip],
    ['accent on panel', recap['recap-accent'], panel],
    ['accent on overlay', recap['recap-accent'], overlay],
    ['on-accent on accent', recap['recap-on-accent'], recap['recap-accent']],
    ['on-bad on bad', recap['recap-on-bad'], recap['recap-bad']],
    ['on-ink on ink', recap['recap-on-ink'], recap['recap-ink']],
  ]) assertPair(fg, bg, label);
});

test('dark component rules raise popups, dim nav and light card top edges without hiding images', () => {
  assert.match(rule(siteCss, '.suggest-dialog__panel'), /background:\s*var\(--surface-raised\)/);
  const toast = rule(siteCss, '.suggest-toast');
  assert.match(toast, /background:\s*var\(--surface-float\)/);
  assert.match(toast, /color:\s*var\(--float-ink\)/);
  const siteTooltip = siteCss.slice(siteCss.indexOf('.gh-tooltip {'));
  assert.match(siteTooltip.slice(0, siteTooltip.indexOf('}')), /background:\s*var\(--surface-float\)/);
  assert.match(siteTooltip.slice(0, siteTooltip.indexOf('}')), /color:\s*var\(--float-ink\)/);

  const siteDarkCss = darkMediaBlocks(siteCss);
  assert.match(siteDarkCss, /\.nav a\s*\{[^}]*color:\s*var\(--muted\)/);
  assert.match(siteDarkCss, /\.nav a\[aria-current='page'\][\s\S]*?color:\s*var\(--ink\)/);
  assert.match(siteDarkCss, /\.shot img\[src\*='-light'\],\s*\.appshot img\s*\{[^}]*filter:\s*brightness\(0\.86\)/);
  assert.doesNotMatch(siteDarkCss, /display:\s*none|visibility:\s*hidden/, 'dark image treatment must not hide images');
  assert.match(siteDarkCss, /\.suggest-dialog__panel,[\s\S]*?border-top-color:\s*var\(--edge-top\)/);

  const pagesDarkCss = darkMediaBlocks(pagesCss);
  assert.match(pagesDarkCss, /\.help__card,[\s\S]*?border-top-color:\s*var\(--edge-top\)/);
  assert.match(pagesDarkCss, /\.press-card img\[src\*='-light'\],\s*\.press-card img\[src\*='\/app\/'\]\s*\{[^}]*filter:\s*brightness\(0\.86\)/);
  assert.doesNotMatch(pagesDarkCss, /display:\s*none|visibility:\s*hidden/);
  assert.match(darkMediaBlocks(wrappedCss), /\.wrapped__panel\s*\{[^}]*border-top-color:\s*var\(--edge-top\)/);

  for (const selector of ['.recap-menu', '.recap-dialog__panel', '.rhythm__tip']) {
    assert.match(rule(recapCss, selector), /background:\s*var\(--recap-overlay\)/, `${selector} overlay surface`);
  }
  for (const selector of ['.recap-panel', '.recap-kpis', '.recap-games', '.recap-manage', '.recap-side__card', '.recap-hero__main', '.poster-tile__art', '.recap-menu', '.recap-dialog__panel', '.rhythm__tip']) {
    assert.match(rule(recapCss, selector), /border-top-color:\s*var\(--recap-edge-top\)/, `${selector} lit top edge`);
  }
  for (const selector of ['.recap-panel', '.recap-dialog__panel', '.leaderboard-search__empty']) {
    const block = rule(leaderboardCss, selector);
    assert.match(block, /border-top-color:\s*var\(--recap-edge-top\)/, `${selector} edge in leaderboard.css`);
  }
  assert.match(rule(leaderboardCss, '.recap-dialog__panel'), /background:\s*var\(--recap-overlay\)/);
  assert.match(rule(leaderboardCss, '.suggest-dialog__panel'), /background:\s*var\(--surface-raised\)/);
  assert.match(rule(leaderboardCritical, '.recap-dialog__panel'), /background:\s*var\(--recap-overlay\)/);

  // Softened bright colors, not the older harsh dark red/green values.
  assert.equal(recapDark(recapCss)['recap-good'], '#a8c99a');
  assert.equal(recapDark(recapCss)['recap-bad'], '#e5a095');
  assert.equal(siteDark(siteCss).error, '#e6a394');
  assert.equal(siteDark(siteCss).accent, '#b9df64');
  assert.doesNotMatch(siteCss, /font-weight:\s*(100|200|300)\b/, 'no thin font weight below 4.5:1 safety');
});

test('hero photo colour and scrim exist, and dark browser chrome uses the tinted canvas', () => {
  const heroShade = rule(recapCss, '.recap-hero__shade');
  assert.match(heroShade, /linear-gradient\(/);
  assert.match(heroShade, /rgba\(var\(--recap-card-rgb\)/);
  const heroHasArt = rule(recapCss, '.recap-hero.has-art .recap-hero__shade');
  assert.match(heroHasArt, /opacity:\s*1/);
  assert.match(dashboardJs, /heroArtUrl\)\s*\|\|\s*safeImage\(period\.heroPosterUrl\)/);
  assert.match(recapDark(recapCss)['recap-hero-bg'], /linear-gradient/);

  assert.match(dashboardHtml, /name="theme-color" content="#09100d" media="\(prefers-color-scheme: dark\)"/);
  assert.match(leaderboardHtml, /name="theme-color" content="#09100d" media="\(prefers-color-scheme: dark\)"/);
  assert.match(dashboardJs, /#09100d/);
  assert.match(leaderboardJs, /#09100d/);
});

test('no old Primer-dark color values remain in web source files', () => {
  const oldValues = ['#0d1117', '#161b22', '#1f242c', '#30363d', '#484f58', '#e6edf3', '#8b949e', '#b1bac4', '#ff9f88', '#f5c276', '#b9d38a', '#f08a7a'];
  const files = [];
  const walk = (dir) => {
    for (const entry of readdirSync(new URL(`../${dir}`, import.meta.url), { withFileTypes: true })) {
      const path = `${dir}/${entry.name}`;
      if (entry.isDirectory()) {
        if (entry.name !== 'assets' && entry.name !== 'hashed') walk(path);
      } else if (/\.(css|js|html)$/.test(entry.name)) files.push(path);
    }
  };
  walk('web');
  walk('scripts/critical-css');
  for (const file of files) {
    const text = read(file).toLowerCase();
    for (const value of oldValues) assert.ok(!text.includes(value), `${file} still contains ${value}`);
  }
});
