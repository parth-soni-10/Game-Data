// Tests for the site-wide instant tooltip in web/js/tooltip.js.
// Run with: node --test tests/tooltip.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import vm from 'node:vm';

const source = readFileSync(new URL('../web/js/tooltip.js', import.meta.url), 'utf8');
const siteCss = readFileSync(new URL('../web/css/site.css', import.meta.url), 'utf8');

function makeEl(tag = 'div') {
  const attrs = new Map();
  const classes = new Set();
  const el = {
    tagName: tag.toUpperCase(),
    nodeType: 1,
    id: '',
    className: '',
    hidden: false,
    isConnected: true,
    parentNode: null,
    textContent: '',
    style: {},
    offsetWidth: 0,
    offsetHeight: 0,
    classList: {
      add(...names) { for (const name of names) classes.add(name); },
      remove(...names) { for (const name of names) classes.delete(name); },
      contains(name) { return classes.has(name); },
    },
    setAttribute(name, value) { attrs.set(name, String(value)); },
    getAttribute(name) { return attrs.has(name) ? attrs.get(name) : null; },
    hasAttribute(name) { return attrs.has(name); },
    removeAttribute(name) { attrs.delete(name); },
    appendChild(child) { child.parentNode = this; this.children.push(child); return child; },
    getBoundingClientRect() { return this._rect || { left: 0, top: 0, width: 0, height: 0, right: 0, bottom: 0 }; },
    children: [],
  };
  return el;
}

function runTooltip() {
  const docListeners = new Map();
  const winListeners = new Map();
  const body = makeEl('body');
  const created = [];
  const document = {
    readyState: 'complete',
    body,
    documentElement: { clientWidth: 1280, clientHeight: 800 },
    createElement(tag) {
      const el = makeEl(tag);
      created.push(el);
      return el;
    },
    addEventListener(type, fn) {
      if (!docListeners.has(type)) docListeners.set(type, []);
      docListeners.get(type).push(fn);
    },
    removeEventListener(type, fn) {
      docListeners.set(type, (docListeners.get(type) || []).filter((item) => item !== fn));
    },
  };
  const window = {
    innerWidth: 1280,
    innerHeight: 800,
    matchMedia: () => ({ matches: false }),
    addEventListener(type, fn) {
      if (!winListeners.has(type)) winListeners.set(type, []);
      winListeners.get(type).push(fn);
    },
  };
  vm.runInNewContext(source, { window, document, console }, { filename: 'tooltip.js' });
  const fire = (type, event = {}) => {
    for (const fn of docListeners.get(type) || []) fn(event);
  };
  const fireWindow = (type, event = {}) => {
    for (const fn of winListeners.get(type) || []) fn(event);
  };
  return { window, document, body, created, fire, fireWindow };
}

test('the tooltip shows at once on hover and focus, follows the element and closes on Escape', () => {
  const page = runTooltip();
  const tip = page.window.GHTooltip.tip;
  assert.ok(tip, 'tooltip element is created on init');
  assert.equal(tip.id, 'gh-tooltip');
  assert.equal(tip.getAttribute('role'), 'tooltip');
  assert.equal(tip.getAttribute('aria-hidden'), 'true');
  assert.equal(tip.parentNode, page.body);
  tip.offsetWidth = 80;
  tip.offsetHeight = 24;
  assert.ok(page.window.GHTooltip.duration >= 120 && page.window.GHTooltip.duration <= 250, 'duration stays between 120 and 250 ms');

  const cell = makeEl('button');
  cell._rect = { left: 100, top: 200, width: 40, height: 20, right: 140, bottom: 220 };
  cell.setAttribute('data-tooltip', 'Mon 14 Dec · 1h 30m');
  cell.setAttribute('aria-label', 'Mon 14 Dec · 1h 30m');
  page.body.appendChild(cell);

  page.fire('pointerover', { target: cell, relatedTarget: null });
  assert.equal(page.window.GHTooltip.visible, true, 'hover shows the tooltip at once');
  assert.equal(tip.textContent, 'Mon 14 Dec · 1h 30m');
  assert.equal(tip.getAttribute('aria-hidden'), 'false');
  assert.equal(tip.classList.contains('is-visible'), true);
  assert.equal(cell.getAttribute('aria-describedby'), 'gh-tooltip');
  assert.equal(tip.style.left, '80px', 'centered over the element');
  assert.equal(tip.style.top, '168px', 'placed above the element with an 8px gap');

  cell._rect = { left: 500, top: 400, width: 40, height: 20, right: 540, bottom: 420 };
  page.fire('scroll', {});
  assert.equal(tip.style.left, '480px', 'scroll moves the tooltip with its element');
  assert.equal(tip.style.top, '368px');

  cell.setAttribute('data-tooltip', '');
  const row = makeEl('li');
  row._rect = { left: 20, top: 10, width: 300, height: 30, right: 320, bottom: 40 };
  row.setAttribute('data-tooltip', '1. Parth_7: 2h 30m');
  page.body.appendChild(row);
  page.fire('focusin', { target: row, relatedTarget: null });
  assert.equal(page.window.GHTooltip.visible, true, 'keyboard focus shows the tooltip');
  assert.equal(tip.textContent, '1. Parth_7: 2h 30m');
  assert.equal(cell.getAttribute('aria-describedby'), null, 'the previous target is restored');
  assert.equal(row.getAttribute('aria-describedby'), 'gh-tooltip');
  assert.equal(tip.style.top, '48px', 'flips below when there is no room above');

  page.fire('keydown', { key: 'Escape' });
  assert.equal(page.window.GHTooltip.visible, false);
  assert.equal(tip.getAttribute('aria-hidden'), 'true');
  assert.equal(tip.classList.contains('is-visible'), false);
  assert.equal(row.getAttribute('aria-describedby'), null, 'Escape clears the description link');

  page.fire('pointerover', { target: cell, relatedTarget: null });
  assert.equal(page.window.GHTooltip.visible, false, 'an empty data-tooltip value shows nothing');
  cell.setAttribute('data-tooltip', 'Cell');
  page.fire('pointerover', { target: cell, relatedTarget: null });
  page.fire('pointerout', { target: cell, relatedTarget: null });
  assert.equal(page.window.GHTooltip.visible, false, 'leaving the element closes the tooltip');

  page.fire('focusin', { target: row, relatedTarget: null });
  row.isConnected = false;
  page.fireWindow('resize', {});
  assert.equal(page.window.GHTooltip.visible, false, 'a removed focused element closes the tooltip');
});

test('the tooltip style is fixed, ignores pointer events, fades in 160 ms and stops for reduced motion', () => {
  const rule = siteCss.match(/\.gh-tooltip\s*\{([^}]*)\}/)?.[1] || '';
  assert.match(rule, /position:\s*fixed/);
  assert.match(rule, /pointer-events:\s*none/);
  assert.match(rule, /z-index:\s*95/);
  assert.match(rule, /transition:[^;]*160ms/);
  assert.match(siteCss, /@media \(prefers-reduced-motion: reduce\)\s*\{\s*\.gh-tooltip\s*\{[^}]*transition:\s*none/);
  const dur = Number(source.match(/const DURATION_MS = (\d+);/)?.[1]);
  assert.ok(dur >= 120 && dur <= 250, `tooltip duration ${dur} must be 120 to 250 ms`);
});

test('every page loads the shared tooltip script and the service worker shell caches it', () => {
  const pages = [
    ...readdirSync(new URL('../web', import.meta.url)).filter((name) => name.endsWith('.html')),
    'help/why-is-my-playtime-wrong.html',
  ];
  assert.ok(pages.length >= 8);
  const guard = readFileSync(new URL('../web/js/dashboard-guard.js', import.meta.url), 'utf8');
  for (const page of pages) {
    if (page === 'dashboard.html') {
      assert.match(guard, /\/js\/tooltip\.js/, `${page} guard must load tooltip.js`);
      continue;
    }
    const html = readFileSync(new URL(`../web/${page}`, import.meta.url), 'utf8');
    assert.match(html, /<script src="\/js\/hashed\/tooltip\.[0-9a-f]{12}\.js" defer><\/script>/, `${page} must load hashed tooltip.js`);
  }
  const sw = readFileSync(new URL('../web/sw.js', import.meta.url), 'utf8');
  assert.match(sw, /'\/js\/hashed\/tooltip\.[0-9a-f]{12}\.js'/);
});

test('heatmap cells, poster tiles and ranked rows use data-tooltip instead of native title tips', () => {
  const leaderboard = readFileSync(new URL('../web/js/leaderboard.js', import.meta.url), 'utf8');
  const dashboard = readFileSync(new URL('../web/js/dashboard.js', import.meta.url), 'utf8');
  assert.match(leaderboard, /node\.setAttribute\('data-tooltip', text\)/);
  assert.match(leaderboard, /li\.setAttribute\('data-tooltip', label\)/);
  assert.doesNotMatch(leaderboard, /nameEl\.title\s*=/);
  assert.doesNotMatch(leaderboard, /leaderboard-heatmap__tip/);
  assert.match(dashboard, /li\.setAttribute\('data-tooltip', name\)/);
  assert.match(dashboard, /li\.setAttribute\('data-tooltip', label\)/);
  assert.doesNotMatch(dashboard, /caption\.title\s*=/);
  assert.doesNotMatch(dashboard, /nameEl\.title = nameText/);
});

test('the tooltip DOM node is created lazily on the first show', () => {
  const page = runTooltip();
  assert.equal(page.body.children.length, 0, 'no tooltip node before the first hover or focus');
  const target = makeEl('li');
  target._rect = { left: 20, top: 40, width: 100, height: 20, right: 120, bottom: 60 };
  target.setAttribute('data-tooltip', 'Hades II');
  page.window.GHTooltip.show(target, 'Hades II');
  assert.equal(page.body.children.length, 1, 'the first show appends the tooltip');
  assert.equal(page.window.GHTooltip.tip.id, 'gh-tooltip');
  assert.equal(page.window.GHTooltip.visible, true);
  page.window.GHTooltip.hide();
  assert.equal(page.body.children.length, 1, 'the node is reused after hiding');
});
