// Tests for the free client-only burn rate calculator page and math.
// Run with: node --test tests/burn-rate-calculator.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const html = readFileSync(new URL('../web/burn-rate-calculator.html', import.meta.url), 'utf8');
const js = readFileSync(new URL('../web/js/burn-rate-calculator.js', import.meta.url), 'utf8');

function makeEl(tag = 'div') {
  let text = '';
  const listeners = new Map();
  const attrs = new Map();
  const el = {
    tagName: tag.toUpperCase(),
    id: '',
    value: '',
    hidden: false,
    dataset: {},
    children: [],
    addEventListener(type, fn) { if (!listeners.has(type)) listeners.set(type, []); listeners.get(type).push(fn); },
    dispatch(type, event = {}) { for (const fn of listeners.get(type) || []) fn(event); },
    setAttribute(name, value) { attrs.set(name, String(value)); },
    getAttribute(name) { return attrs.has(name) ? attrs.get(name) : null; },
    removeAttribute(name) { attrs.delete(name); },
    appendChild(child) { this.children.push(child); return child; },
  };
  Object.defineProperty(el, 'textContent', { get() { return text; }, set(value) { text = String(value); if (text === '') el.children = []; } });
  return el;
}
function flatten(node, out = []) {
  if (!node) return out;
  if (node.textContent) out.push(node.textContent);
  for (const child of node.children || []) flatten(child, out);
  return out;
}
function runPage() {
  const ids = ['burn-form', 'burn-remaining', 'burn-beaten', 'burn-added', 'burn-result', 'burn-status'];
  const els = Object.fromEntries(ids.map((id) => [id, makeEl()]));
  for (const [id, el] of Object.entries(els)) el.id = id;
  els['burn-result'].hidden = true;
  const document = {
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
  };
  const window = {};
  vm.runInNewContext(js, { window, document, Date, console }, { filename: 'burn-rate-calculator.js' });
  return { window, els };
}

test('the burn rate page is local-only, responsive and has real number inputs', () => {
  assert.match(html, /<title>Burn rate calculator: when will your backlog clear\?<\/title>/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours.pages.dev\/burn-rate-calculator">/);
  assert.match(html, /<h1>Burn rate calculator<\/h1>/);
  assert.match(html, /<form class="burn__card" id="burn-form" novalidate>/);
  for (const id of ['burn-remaining', 'burn-beaten', 'burn-added']) {
    assert.ok(html.includes('id="' + id + '"'), id);
  }
  assert.match(html, /id="burn-status" role="alert" aria-live="assertive"/);
  assert.match(html, /id="burn-result" role="status" aria-live="polite" hidden/);
  assert.match(html, /No account is needed\. Everything stays in this browser and nothing is sent or stored\./);
  assert.match(html, /30\.44 days per month, the same formula as the Game Hours app\./);
  assert.match(html, /<script src="\/js\/hashed\/burn-rate-calculator\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.match(html, /Made by Parth and Aaradhya/);
  assert.doesNotMatch(js, /fetch\(|XMLHttpRequest|localStorage|sessionStorage|sendBeacon/);
});

test('the calculator uses the same net pace and clear date rule as the app', () => {
  const { window } = runPage();
  const calc = window.GHBurnRate.calculateBurnRate;
  const clear = calc({ remaining: 120, beaten: 12, added: 4, today: '2026-12-27' });
  assert.equal(clear.state, 'clear');
  assert.equal(clear.netHours, 8);
  const expectedDays = Math.max(1, Math.ceil((120 / 8) * 30.44));
  assert.equal(clear.days, expectedDays);
  assert.equal(clear.clearOn, '2028-03-28');
  assert.match(clear.line, /2028-03-28/);
  assert.match(clear.note, /net 8 h a month/);

  const growing = calc({ remaining: 120, beaten: 4, added: 12, today: '2026-12-27' });
  assert.equal(growing.state, 'growing');
  assert.equal(growing.clearOn, '');
  assert.match(growing.line, /No clear date/);

  const flat = calc({ remaining: 120, beaten: 8, added: 8, today: '2026-12-27' });
  assert.equal(flat.state, 'growing');
  assert.equal(flat.netHours, 0);

  const empty = calc({ remaining: 0, beaten: 12, added: 4, today: '2026-12-27' });
  assert.equal(empty.state, 'empty');
  assert.match(empty.line, /0 backlog hours left/);

  const invalid = calc({ remaining: '', beaten: 12, added: 4, today: '2026-12-27' });
  assert.equal(invalid.state, 'invalid');
  assert.match(invalid.line, /non-negative hours/);
  assert.equal(calc({ remaining: -2, beaten: 12, added: 4, today: '2026-12-27' }).state, 'invalid');
});

test('submitting the form shows the local result and invalid input hides stale numbers', () => {
  const page = runPage();
  page.els['burn-remaining'].value = '120';
  page.els['burn-beaten'].value = '12';
  page.els['burn-added'].value = '4';
  page.els['burn-form'].dispatch('submit', { preventDefault() {} });
  assert.equal(page.els['burn-result'].hidden, false);
  assert.equal(page.els['burn-result'].dataset.state, 'clear');
  assert.match(flatten(page.els['burn-result']).join(' '), /clears around \d{4}-\d{2}-\d{2}/);
  assert.equal(page.els['burn-status'].textContent, '');

  page.els['burn-beaten'].value = '2';
  page.els['burn-form'].dispatch('submit', { preventDefault() {} });
  assert.equal(page.els['burn-result'].dataset.state, 'growing');
  assert.match(flatten(page.els['burn-result']).join(' '), /No clear date/);

  page.els['burn-remaining'].value = '';
  page.els['burn-form'].dispatch('submit', { preventDefault() {} });
  assert.equal(page.els['burn-result'].hidden, true);
  assert.match(page.els['burn-status'].textContent, /non-negative hours/);
});
