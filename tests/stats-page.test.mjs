// Tests for the site activity count strip on the public pages and its script.
// Run with: node --test tests/stats-page.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const source = readFileSync(new URL('../web/js/stats.js', import.meta.url), 'utf8');
const index = readFileSync(new URL('../web/index.html', import.meta.url), 'utf8');
const leaderboard = readFileSync(new URL('../web/leaderboard.html', import.meta.url), 'utf8');
const siteCss = readFileSync(new URL('../web/css/site.css', import.meta.url), 'utf8');
const recapCss = readFileSync(new URL('../web/css/recap.css', import.meta.url), 'utf8');

function makeEl() {
  const attrs = {};
  return {
    hidden: false,
    textContent: '',
    setAttribute(name, value) { attrs[name] = String(value); },
    getAttribute(name) { return name in attrs ? attrs[name] : null; },
  };
}

function runStats(fetchImpl) {
  const els = {
    'site-stats': makeEl(),
    'stat-active': makeEl(),
    'stat-total': makeEl(),
  };
  els['site-stats'].hidden = true;
  const document = {
    getElementById(id) { return els[id] || null; },
  };
  vm.runInNewContext(source, {
    document,
    fetch: fetchImpl,
    AbortController,
    setTimeout,
    clearTimeout,
    console,
  }, { filename: 'stats.js' });
  const settle = async () => {
    await new Promise((resolve) => setTimeout(resolve, 0));
    await new Promise((resolve) => setTimeout(resolve, 0));
  };
  return { els, settle };
}

test('both public pages carry the hidden counts strip with the period and total accounts', () => {
  for (const html of [index, leaderboard]) {
    assert.match(html, /<script src="\/js\/hashed\/stats\.[0-9a-f]{12}\.js" defer><\/script>/);
    assert.match(html, /<dl class="site-stats" id="site-stats" aria-label="Game Hours activity" hidden>/);
    assert.doesNotMatch(html, /site-stats__icon/, 'the counts need no decorative icons');
    assert.match(html, /<span>Players active<\/span>/);
    assert.match(html, /<dd><strong id="stat-active"><\/strong><span class="site-stats__period">last 7 days<\/span><\/dd>/);
    assert.match(html, /<span>Total accounts<\/span>/);
    assert.match(html, /<dd><strong id="stat-total"><\/strong><span class="site-stats__period">all time<\/span><\/dd>/);
    assert.equal((html.match(/class="site-stats__item"/g) || []).length, 2, 'one stat per count');
    const stats = html.match(/<dl class="site-stats"[\s\S]*?<\/dl>/)[0];
    assert.doesNotMatch(stats, /sparkline|trend|\+\d+%/i, 'no invented trend or sparkline data');
  }
  assert.doesNotMatch(source, /innerHTML/);
  assert.doesNotMatch(source, /username|displayName|profile/i);
});

test('the KPI pair is two flat ruled stats that work in both themes, at 390 and with reduced motion', () => {
  const block = siteCss.match(/\.site-stats \{([^}]*)\}/);
  assert.ok(block, 'missing .site-stats rule');
  assert.match(block[1], /display:\s*grid/);
  assert.match(block[1], /grid-template-columns:\s*repeat\(2,\s*minmax\(0,\s*1fr\)\)/);
  const item = siteCss.match(/\.site-stats__item \{([^}]*)\}/);
  assert.ok(item, 'missing .site-stats__item rule');
  assert.match(item[1], /padding:\s*var\(--space-3\) 0 0/);
  assert.match(item[1], /border:\s*0/);
  assert.match(item[1], /border-top:\s*1px solid var\(--line-strong\)/);
  assert.match(item[1], /border-radius:\s*0/);
  assert.match(item[1], /background:\s*transparent/);
  assert.doesNotMatch(item[1], /gradient|box-shadow|var\(--panel\)/);
  assert.match(siteCss, /\.site-stats strong \{[^}]*color:\s*var\(--ink\)/);
  assert.match(siteCss, /\.site-stats__period \{[^}]*color:\s*var\(--muted\)/);
  assert.match(siteCss, /@media \(max-width: 22rem\) \{\s*\.site-stats \{\s*grid-template-columns:\s*minmax\(0,\s*1fr\)/);
  assert.match(siteCss, /@media \(prefers-reduced-motion: reduce\) \{\s*\.site-stats \{\s*animation:\s*none/);
  assert.doesNotMatch(siteCss, /\.site-stats[^{]*\{[^}]*(spark|trend)/i);
  const leaderboardItem = recapCss.match(/\.leaderboard-public \.site-stats__item \{([^}]*)\}/);
  assert.ok(leaderboardItem, 'missing leaderboard stat rule');
  assert.match(leaderboardItem[1], /border-top-color:\s*var\(--recap-line-strong\)/);
  assert.doesNotMatch(leaderboardItem[1], /gradient|box-shadow|recap-shadow-stats/);
  assert.doesNotMatch(recapCss, /\.leaderboard-public \.site-stats__icon/);
  assert.match(recapCss, /\.leaderboard-public \.site-stats dd,\s*\.leaderboard-public \.site-stats strong \{[^}]*var\(--recap-text\)/s);
});

test('the strip fills the two counts from /api/stats and stays hidden on failure', async () => {
  const requests = [];
  const page = runStats(async (url, init) => {
    requests.push({ url, init });
    return { ok: true, status: 200, json: async () => ({ ok: true, activeThisWeek: 19, totalAccounts: 23 }) };
  });
  await page.settle();
  assert.equal(requests.length, 1);
  assert.equal(requests[0].url, '/api/stats');
  assert.equal(requests[0].init.method, 'GET');
  assert.equal(requests[0].init.headers.accept, 'application/json');
  assert.equal(page.els['stat-active'].textContent, '19');
  assert.equal(page.els['stat-total'].textContent, '23');
  assert.equal(page.els['site-stats'].hidden, false);

  for (const reply of [
    async () => ({ ok: false, status: 502, json: async () => ({ error: 'unavailable' }) }),
    async () => ({ ok: true, status: 200, json: async () => ({ ok: true, activeThisWeek: 'x', totalAccounts: 23 }) }),
    async () => ({ ok: true, status: 200, json: async () => ({ ok: false, activeThisWeek: 19, totalAccounts: 23 }) }),
    async () => { throw new Error('offline'); },
  ]) {
    const failed = runStats(reply);
    await failed.settle();
    assert.equal(failed.els['site-stats'].hidden, true, 'a failed count shows nothing');
    assert.equal(failed.els['site-stats'].getAttribute('data-settled'), '', 'a failed strip collapses instead of holding blank space');
    assert.equal(failed.els['stat-active'].textContent, '');
    assert.equal(failed.els['stat-total'].textContent, '');
  }
});
