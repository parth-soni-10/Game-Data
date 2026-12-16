// Syntax and local asset checks for the web scripts and pages.
// Run with: node --test tests/web-js.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { execFileSync } from 'node:child_process';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { fileURLToPath } from 'node:url';

function repoUrl(relative) {
  return new URL(`../${relative}`, import.meta.url);
}

function jsFiles(folder) {
  return readdirSync(repoUrl(folder))
    .filter((name) => name.endsWith('.js'))
    .map((name) => `${folder}/${name}`);
}

test('every web script parses as JavaScript', () => {
  const scripts = [
    ...jsFiles('web/js'),
    'web/sw.js',
    ...jsFiles('web/functions/api'),
  ];
  assert.ok(scripts.length >= 8, 'web scripts were not found');
  for (const script of scripts) {
    const path = fileURLToPath(repoUrl(script));
    try {
      execFileSync(process.execPath, ['--check', path], { stdio: 'pipe' });
    } catch (error) {
      assert.fail(`${script} does not parse: ${error.stderr?.toString() || error.message}`);
    }
  }
});

test('every local file linked by a web page or stylesheet exists', () => {
  const pages = ['web/index.html', 'web/login.html', 'web/dashboard.html', 'web/privacy.html'];
  for (const page of pages) {
    const html = readFileSync(repoUrl(page), 'utf8');
    const refs = [...html.matchAll(/\b(?:src|href)="(\/[^"#?]*)(?:[?#][^"]*)?"/g)].map(
      (match) => match[1],
    );
    assert.ok(refs.length > 0, `${page} links no local files`);
    for (const ref of refs) {
      const file = ref === '/' ? 'web/index.html' : `web${ref}`;
      assert.ok(existsSync(repoUrl(file)), `${page} links missing file ${ref}`);
    }
  }
  const css = readFileSync(repoUrl('web/css/site.css'), 'utf8');
  for (const match of css.matchAll(/url\(['"]?(\/[^'")]+)['"]?\)/g)) {
    const file = `web${match[1]}`;
    assert.ok(existsSync(repoUrl(file)), `site.css links missing file ${match[1]}`);
  }
});

test('dashboard error and empty states are live regions', () => {
  const html = readFileSync(repoUrl('web/dashboard.html'), 'utf8');
  assert.match(html, /<div class="state" id="state-error" role="alert" hidden>/);
  assert.match(html, /<div class="state" id="state-empty" role="status" hidden>/);
});
