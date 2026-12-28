// Tests for the website CSS and JS minifier and its hashed output.
// Run with: node --test tests/minify-assets.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { cpSync, existsSync, mkdtempSync, readFileSync, readdirSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { minifyAssets, minifyCss, minifyJs, minifiedSources } from '../scripts/minify-assets.mjs';
import { computeAssetState } from '../scripts/stamp-assets.mjs';

const rooth = fileURLToPath(new URL('..', import.meta.url));
const webDir = join(rooth, 'web');
const read = (rel) => readFileSync(join(webDir, rel), 'utf8');

test('the minify helpers shrink real CSS and JS and keep their imports and asset links', () => {
  const css = read('css/site.css');
  const cssMin = minifyCss(css);
  assert.ok(cssMin.length < css.length, `CSS did not shrink: ${cssMin.length} >= ${css.length}`);
  assert.doesNotMatch(cssMin, /\n\s*\n/);

  const js = read('js/dashboard.js');
  const jsMin = minifyJs(js);
  assert.ok(jsMin.length < js.length, `JS did not shrink: ${jsMin.length} >= ${js.length}`);
  assert.match(jsMin, /from\s*["']\.\/week-export\.js["']/);
  assert.match(jsMin, /import\s*\(\s*["']\.\/insights\.js["']\s*\)/);

  const insights = minifyJs(read('js/insights.js'));
  assert.match(insights, /\/css\/extras\.css/);
});

test('every source CSS and JS file minifies smaller', () => {
  const { css, js, before, after } = minifiedSources(webDir);
  assert.equal(css.length, 5, 'five CSS files');
  assert.equal(js.length, 23, 'twenty-three JS files');
  for (const file of [...css, ...js]) {
    assert.ok(file.bytes < file.sourceBytes, `${file.name} did not shrink`);
  }
  assert.ok(after < before, `total did not shrink: ${after} >= ${before}`);
});

test('minifyAssets writes intermediates to the output folder without touching the sources', () => {
  const dir = mkdtempSync(join(tmpdir(), 'gamehours-minify-'));
  try {
    const tempWeb = join(dir, 'web');
    cpSync(webDir, tempWeb, { recursive: true });
    const outDir = join(dir, '.min');
    const sourceBefore = readFileSync(join(tempWeb, 'css', 'site.css'), 'utf8');
    const result = minifyAssets({ webDir: tempWeb, outDir });
    assert.equal(result.css, 5);
    assert.equal(result.js, 23);
    assert.ok(result.after < result.before);
    assert.equal(readFileSync(join(tempWeb, 'css', 'site.css'), 'utf8'), sourceBefore, 'source CSS stays unminified');
    assert.ok(existsSync(join(outDir, 'css', 'site.css')));
    assert.ok(existsSync(join(outDir, 'js', 'dashboard.js')));
    assert.equal(readFileSync(join(outDir, 'css', 'site.css'), 'utf8'), minifyCss(sourceBefore));
    assert.equal(readFileSync(join(outDir, 'js', 'dashboard.js'), 'utf8'), minifyJs(readFileSync(join(tempWeb, 'js', 'dashboard.js'), 'utf8')));
    assert.deepEqual(readdirSync(join(outDir, 'css')).sort(), readdirSync(join(webDir, 'css')).filter((n) => n.endsWith('.css')).sort());
    assert.deepEqual(readdirSync(join(outDir, 'js')).sort(), readdirSync(join(webDir, 'js')).filter((n) => n.endsWith('.js')).sort());
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('the hashed files are the minified outputs and are smaller than their sources', () => {
  const state = computeAssetState(webDir);
  for (const name of readdirSync(join(webDir, 'css')).filter((entry) => entry.endsWith('.css')).sort()) {
    const asset = state.mapping.get(`/css/${name}`);
    assert.equal(asset.content, minifyCss(read(`css/${name}`)), `${name} hashed content is minified`);
    assert.equal(read(asset.rel), asset.content);
  }
  for (const name of readdirSync(join(webDir, 'js')).filter((entry) => entry.endsWith('.js')).sort()) {
    const asset = state.mapping.get(`/js/${name}`);
    const sourceBytes = Buffer.byteLength(read(`js/${name}`), 'utf8');
    assert.ok(Buffer.byteLength(asset.content, 'utf8') < sourceBytes, `${name} hashed content is smaller than its source`);
    assert.equal(read(asset.rel), asset.content);
  }
});

test('package.json declares the committed minifier dependency and script', () => {
  const pkg = JSON.parse(readFileSync(join(rooth, 'package.json'), 'utf8'));
  assert.ok(pkg.devDependencies?.esbuild, 'esbuild is a devDependency');
  assert.equal(pkg.scripts?.minify, 'node scripts/minify-assets.mjs');
  assert.ok(existsSync(join(rooth, 'package-lock.json')), 'package-lock.json is committed');
});
