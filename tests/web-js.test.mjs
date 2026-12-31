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
  const pages = ['web/index.html', 'web/login.html', 'web/dashboard.html', 'web/leaderboard.html', 'web/privacy.html', 'web/about.html', 'web/help/why-is-my-playtime-wrong.html', 'web/help/what-leaves-my-pc.html', 'web/contact.html', 'web/changelog.html', 'web/releases.html', 'web/profile.html', 'web/status.html', 'web/demo.html', 'web/press.html', 'web/404.html', 'web/compare.html', 'web/open-source.html', 'web/how-detection-works.html', 'web/burn-rate-calculator.html', 'web/steam-backlog-calculator.html'];
  for (const page of pages) {
    const html = readFileSync(repoUrl(page), 'utf8');
    const refs = [...html.matchAll(/\b(?:src|href)="(\/[^"#?]*)(?:[?#][^"]*)?"/g)].map(
      (match) => match[1],
    );
    assert.ok(refs.length > 0, `${page} links no local files`);
    for (const ref of refs) {
      const clean = {
        '/': 'web/index.html',
        '/login': 'web/login.html',
        '/dashboard': 'web/dashboard.html',
        '/dashboard/recap': 'web/dashboard.html',
        '/dashboard/overview': 'web/dashboard.html',
        '/dashboard/rhythm': 'web/dashboard.html',
        '/dashboard/games': 'web/dashboard.html',
        '/dashboard/insights': 'web/dashboard.html',
        '/dashboard/leaderboard': 'web/dashboard.html',
        '/dashboard/friends': 'web/dashboard.html',
        '/dashboard/manage': 'web/dashboard.html',
        '/leaderboard': 'web/leaderboard.html',
        '/privacy': 'web/privacy.html',
        '/about': 'web/about.html',
        '/help/why-is-my-playtime-wrong': 'web/help/why-is-my-playtime-wrong.html',
        '/help': 'web/help.html',
        '/help/what-leaves-my-pc': 'web/help/what-leaves-my-pc.html',
        '/help/export': 'web/help/export.html',
        '/help/web-dashboard': 'web/help/web-dashboard.html',
        '/help/pairing': 'web/help/pairing.html',
        '/help/updates': 'web/help/updates.html',
        '/contact': 'web/contact.html',
        '/changelog': 'web/changelog.html',
        '/releases': 'web/releases.html',
        '/profile': 'web/profile.html',
        '/status': 'web/status.html',
        '/demo': 'web/demo.html',
        '/press': 'web/press.html',
        '/compare': 'web/compare.html',
        '/open-source': 'web/open-source.html',
        '/burn-rate-calculator': 'web/burn-rate-calculator.html',
        '/steam-backlog-calculator': 'web/steam-backlog-calculator.html',
        '/alternatives': 'web/alternatives.html',
        '/guides': 'web/guides.html',
        '/guides/how-to-track-playtime-on-windows': 'web/guides/how-to-track-playtime-on-windows.html',
        '/guides/steam-playtime-is-wrong': 'web/guides/steam-playtime-is-wrong.html',
        '/guides/game-hours-vs-steam-hours': 'web/guides/game-hours-vs-steam-hours.html',
        '/how-detection-works': 'web/how-detection-works.html',
        '/wrapped': 'web/wrapped.html',
      }[ref];
      const file = clean || `web${ref}`;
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
  assert.match(html, /<div class="state recap-state" id="state-error" role="alert" hidden>/);
  assert.match(html, /<div class="state recap-state" id="state-empty" role="status" aria-live="polite" hidden>/);
});

test('internal links use clean paths instead of .html redirects', () => {
  for (const page of ['web/index.html', 'web/login.html', 'web/dashboard.html', 'web/privacy.html']) {
    const html = readFileSync(repoUrl(page), 'utf8');
    assert.doesNotMatch(html, /(?:href|src)="\/[^"#?]*\.html(?:[?#"]|$)/, page);
  }
  for (const script of ['web/js/login.js', 'web/js/dashboard.js']) {
    const js = readFileSync(repoUrl(script), 'utf8');
    assert.doesNotMatch(js, /location\.(?:assign|replace)\(['"][^'"]*\.html['"]\)/, script);
  }
});

test('every page has a focusable main, list roles and the login status region', () => {
  for (const page of ['web/index.html', 'web/login.html', 'web/dashboard.html', 'web/privacy.html']) {
    const html = readFileSync(repoUrl(page), 'utf8');
    assert.match(html, /<main id="main"[^>]*tabindex="-1"/, page);
  }
  const dashboard = readFileSync(repoUrl('web/dashboard.html'), 'utf8');
  assert.match(dashboard, /<div class="recap-bars__chart" id="recap-bars" role="group">/);
  assert.match(dashboard, /<ul class="games__list" id="games" role="list">/);
  const login = readFileSync(repoUrl('web/login.html'), 'utf8');
  assert.match(login, /<p class="sr-only" id="login-status" role="status" aria-live="polite"><\/p>/);
});
