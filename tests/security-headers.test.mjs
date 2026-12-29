// Regression checks for the Pages security headers and inline style hashes.
// Run with: node --test tests/security-headers.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import { readFileSync, readdirSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';
import { yearReportData, yearReportHtml } from '../web/js/year-report.js';

const web = fileURLToPath(new URL('../web/', import.meta.url));
const read = (rel) => readFileSync(join(web, rel), 'utf8');
const sha256 = (text) => createHash('sha256').update(text, 'utf8').digest('base64');

function rootHeaders() {
  const headers = read('_headers');
  const start = headers.indexOf('/*\n');
  assert.notEqual(start, -1, 'missing root header block');
  const end = headers.indexOf('\n\n', start);
  return headers.slice(start, end === -1 ? undefined : end);
}

function cspDirective(csp, name) {
  return csp.match(new RegExp(`${name}([^;]+)`))?.[1] ?? '';
}

function htmlPages(dir = web, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) htmlPages(full, out);
    else if (entry.name.endsWith('.html')) out.push(relative(web, full).split(sep).join('/'));
  }
  return out;
}

function yearReportStyle() {
  const data = yearReportData({
    recap: { anchor: '2026-01-01', year: { year: 2026, label: '2026', hasSessions: true, totalSeconds: 3600, games: [], buckets: [] } },
  });
  const html = yearReportHtml(data);
  return html.match(/<style>([\s\S]*?)<\/style>/)[1];
}

test('the Pages headers send COEP, COOP, CORP and Vary on every response', () => {
  const block = rootHeaders();
  assert.match(block, /^  Cross-Origin-Embedder-Policy: credentialless$/m);
  assert.match(block, /^  Cross-Origin-Opener-Policy: same-origin$/m);
  assert.match(block, /^  Cross-Origin-Resource-Policy: same-origin$/m);
  assert.match(block, /^  Vary: Accept-Encoding$/m);
});

test('style-src keeps self plus exact inline hashes and no unsafe-inline', () => {
  const block = rootHeaders();
  const csp = block.split('\n').find((line) => line.includes('Content-Security-Policy:'));
  assert.ok(csp, 'CSP header missing');
  const styleSrc = cspDirective(csp, 'style-src');
  assert.match(styleSrc, /'self'/, 'style-src allows the site stylesheets');
  assert.doesNotMatch(styleSrc, /unsafe-inline|unsafe-eval|\*/, 'style-src must stay strict');
  const hashes = [...styleSrc.matchAll(/'sha256-([^']+)'/g)].map((match) => match[1]);

  const expected = new Map();
  for (const page of ['index.html', 'login.html', 'leaderboard.html', 'dashboard.html']) {
    const html = read(page);
    for (const match of html.matchAll(/<style[^>]*>([\s\S]*?)<\/style>/g)) {
      expected.set(sha256(match[1]), `${page} inline style`);
    }
  }
  expected.set(sha256(yearReportStyle()), 'year report inline style');

  assert.equal(hashes.length, expected.size, 'style-src carries one hash per inline style block');
  for (const [hash, label] of expected) {
    assert.ok(hashes.includes(hash), `style-src is missing the real hash for ${label}`);
  }
});

test('only the critical-CSS pages, login view-transition and dashboard template keep inline style blocks', () => {
  const allowed = new Set(['index.html', 'login.html', 'leaderboard.html', 'dashboard.html']);
  for (const page of htmlPages()) {
    const html = read(page);
    assert.doesNotMatch(html, /\sstyle=/, `${page} has an inline style attribute`);
    if (!allowed.has(page)) assert.doesNotMatch(html, /<style\b/i, `${page} has an inline style block`);
  }
  for (const match of read('index.html').matchAll(/<style[^>]*>/g)) {
    assert.match(match[0], /data-critical-css="home"/);
  }
  for (const match of read('leaderboard.html').matchAll(/<style[^>]*>/g)) {
    assert.match(match[0], /data-critical-css="leaderboard"/);
  }
  const loginTags = [...read('login.html').matchAll(/<style[^>]*>/g)].map((match) => match[0]);
  assert.deepEqual(loginTags, ['<style data-critical-css="login">', '<style>']);
  const dashboardTags = [...read('dashboard.html').matchAll(/<style[^>]*>/g)].map((match) => match[0]);
  assert.deepEqual(dashboardTags, ['<style>']);
});
