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
  'head-to-head.html',
  'roadmap.html',
  'open-source.html',
  'steam-backlog-calculator.html',
  'burn-rate-calculator.html',
  '404.html',
  'help/why-is-my-playtime-wrong.html',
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
  assert.equal(result.css, 4, 'four CSS files are hashed');
  assert.equal(result.js, 23, 'twenty-three JS files are hashed');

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
    const styles = [...html.matchAll(/<link[^>]*rel="stylesheet"[^>]*href="([^"]+)"/g)].map((match) => match[1]);
    assert.ok(scripts.length > 0 || styles.length > 0, `${page} has a CSS or JS reference`);
    for (const url of [...scripts, ...styles]) {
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

test('the service worker shell uses hashed CSS and JS and dynamic extras uses the hashed file', () => {
  const sw = read('sw.js');
  const shell = sw.match(/const SHELL = \[([\s\S]*?)\];/);
  assert.ok(shell, 'SHELL missing from sw.js');
  const paths = [...shell[1].matchAll(/'([^']+)'/g)].map((match) => match[1]);
  const assetPaths = paths.filter((path) => /^\/(?:css|js)\//.test(path));
  assert.equal(assetPaths.length, 27, 'SHELL has all four CSS and twenty-three JS files');
  for (const path of assetPaths) {
    assert.match(path, /^\/(?:css|js)\/hashed\/[A-Za-z0-9_-]+\.[0-9a-f]{12}\.(?:css|js)$/, `SHELL path ${path}`);
    assert.ok(existsSync(join(webDir, path)), `SHELL path exists ${path}`);
  }
  assert.doesNotMatch(sw, /'\/(?:css|js)\/(?!hashed\/)[^']+\.(?:css|js)'/);

  const state = computeAssetState(webDir);
  const insights = state.mapping.get('/js/insights.js').content;
  assert.match(insights, /\/css\/hashed\/extras\.[0-9a-f]{12}\.css/);
  assert.doesNotMatch(insights, /\/css\/extras\.css/);
});

test('hashed CSS and JS get a one-year immutable cache while HTML and sw.js revalidate', () => {
  const headers = read('_headers');
  for (const path of ['/css/hashed/*', '/js/hashed/*']) {
    const rule = block(headers, path);
    assert.match(rule, /Cache-Control:\s*public,\s*max-age=31536000,\s*immutable/, `${path} is immutable for one year`);
  }
  const htmlRule = block(headers, '/*.html');
  assert.match(htmlRule, /Cache-Control:\s*public,\s*max-age=0,\s*must-revalidate/, 'HTML revalidates');
  assert.match(block(headers, '/sw.js'), /Cache-Control:\s*no-cache/, 'sw.js is never cached');
  assert.doesNotMatch(headers, /(?:^|\n)\/\*\n\s+Cache-Control:\s*public,\s*max-age=31536000/, 'no global immutable rule');
  assert.doesNotMatch(headers, /(?:^|\n)\/(?:css|js)\/\*\n\s+Cache-Control:\s*public,\s*max-age=31536000/, 'unhashed CSS and JS stay revalidating');
});
