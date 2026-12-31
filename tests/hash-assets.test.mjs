// Regression checks for content-hashed CSS and JS references and their
// one-year immutable cache headers.
// Run with: node --test tests/hash-assets.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { computeAssetState, contentHash, stampAssets } from '../scripts/stamp-assets.mjs';

const webDir = fileURLToPath(new URL('../web/', import.meta.url)).replace(/[\\/]$/, '');
const read = (rel) => readFileSync(join(webDir, rel), 'utf8');
const pages = [
  'index.html',
  'login.html',
  'dashboard.html',
  'leaderboard.html',
  'privacy.html',
  'about.html',
  'contact.html',
  'changelog.html',
  'compare.html',
  'how-detection-works.html',
  'open-source.html',
  'steam-backlog-calculator.html',
  'burn-rate-calculator.html',
  '404.html',
  'help/why-is-my-playtime-wrong.html',
  'profile.html',
];

function block(headers, path) {
  const start = headers.indexOf(`${path}\n`);
  assert.notEqual(start, -1, `missing header block ${path}`);
  const next = headers.indexOf('\n\n', start);
  return headers.slice(start, next === -1 ? undefined : next);
}

test('the content-hash check passes and every hash matches the file bytes', () => {
  const result = stampAssets({ webDir, check: true });
  assert.equal(result.ok, true, `stale: ${result.stale.join(', ')}`);
  assert.equal(result.css, 6, 'six CSS files are hashed');
  assert.equal(result.js, 32, 'thirty-two JS files are hashed');

  const state = computeAssetState(webDir);
  for (const [source, asset] of state.mapping) {
    assert.match(asset.url, /^\/(?:css|js)\/hashed\/[A-Za-z0-9_-]+\.[0-9a-f]{12}\.(?:css|js)$/, source);
    const full = join(webDir, asset.rel);
    assert.ok(existsSync(full), `missing hashed file ${asset.rel}`);
    assert.equal(contentHash(read(asset.rel)), asset.hash, `${asset.rel} hash is its real content hash`);
    if (asset.kind === 'js') {
      for (const match of asset.content.matchAll(/\bfrom\s*['"]\.\/([^'"]+)['"]/g)) {
        assert.match(match[1], /\.[0-9a-f]{12}\.js$/, `${source} import is hashed`);
        assert.ok(existsSync(join(webDir, 'js', 'hashed', match[1])), `${source} import target exists`);
      }
    }
  }
});

test('every page that loads a script or stylesheet uses the hashed paths', () => {
  for (const page of pages) {
    const html = read(page);
    const scripts = [...html.matchAll(/<script[^>]*src="([^"]+)"/g)].map((match) => match[1]);
    const external = scripts.filter((url) => /^https:\/\//.test(url));
    assert.deepEqual(external, ['https://www.googletagmanager.com/gtag/js?id=G-8WM7BRH1TZ'], `${page} external scripts`);
    const localScripts = scripts.filter((url) => !/^https:\/\//.test(url));
    const styles = [...html.matchAll(/<link[^>]*rel="stylesheet"[^>]*href="([^"]+)"/g)].map((match) => match[1]);
    assert.ok(localScripts.length > 0 || styles.length > 0, `${page} has a CSS or JS reference`);
    for (const url of [...localScripts, ...styles]) {
      assert.match(url, /^\/(?:css|js)\/hashed\/[A-Za-z0-9_-]+\.[0-9a-f]{12}\.(?:css|js)$/, `${page} hashed reference ${url}`);
      assert.ok(existsSync(join(webDir, url)), `${page} missing ${url}`);
    }
    assert.doesNotMatch(
      html,
      /(?:src|href)="\/(?:css|js)\/(?!hashed\/)[^"]+\.(?:css|js)"/,
      `${page} still has an unhashed CSS or JS reference`,
    );
  }
});

test('hashed CSS and JS get a one-year immutable cache while HTML revalidates', () => {
  const headers = read('_headers');
  for (const path of ['/css/hashed/*', '/js/hashed/*']) {
    const rule = block(headers, path);
    assert.match(rule, /Cache-Control:\s*public,\s*max-age=31536000,\s*immutable/, `${path} is immutable for one year`);
  }
  const htmlRule = block(headers, '/*.html');
  assert.match(htmlRule, /Cache-Control:\s*public,\s*max-age=0,\s*must-revalidate/, 'HTML revalidates');
  assert.doesNotMatch(headers, /(?:^|\n)\/\*\n\s+Cache-Control:\s*public,\s*max-age=31536000/, 'no global immutable rule');
  assert.doesNotMatch(headers, /(?:^|\n)\/(?:css|js)\/\*\n\s+Cache-Control:\s*public,\s*max-age=31536000/, 'unhashed CSS and JS stay revalidating');
});
