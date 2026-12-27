// Regression checks for cross-document View Transitions on the dashboard.
// The dashboard redirects to /login when the key is missing or stale; opting
// into a cross-document transition makes Chromium and Firefox throw instead.
// Run with: node --test tests/view-transition.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, readdirSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const web = fileURLToPath(new URL('../web', import.meta.url));
const read = (rel) => readFileSync(join(web, rel), 'utf8');

test('the dashboard stylesheet opts out of cross-document View Transitions', () => {
  const css = read('css/recap.css');
  assert.match(css, /@view-transition\s*\{\s*navigation:\s*none;\s*\}/, 'recap.css must set navigation: none');
  const hashed = readdirSync(join(web, 'css', 'hashed')).filter((name) => /^recap\.[0-9a-f]{12}\.css$/.test(name));
  assert.equal(hashed.length, 1);
  const minified = read(`css/hashed/${hashed[0]}`);
  assert.match(minified, /@view-transition\s*\{\s*navigation:\s*none;?\s*\}/, 'the hashed recap CSS keeps the opt-out');
});

test('the login page opts out of cross-document View Transitions after the shared sheet', () => {
  const html = read('login.html');
  const sheet = html.indexOf('<link rel="stylesheet" href="/css/hashed/site.');
  const optOut = html.indexOf('<style>@view-transition { navigation: none; }</style>');
  assert.ok(sheet !== -1, 'login loads site.css');
  assert.ok(optOut > sheet, 'the opt-out style comes after site.css so it wins the cascade');
});
