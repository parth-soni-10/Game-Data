// Tests for the site activity count strip on the public pages and its script.
// Run with: node --test tests/stats-page.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const source = readFileSync(new URL('../web/js/stats.js', import.meta.url), 'utf8');
const index = readFileSync(new URL('../web/index.html', import.meta.url), 'utf8');
const leaderboard = readFileSync(new URL('../web/leaderboard.html', import.meta.url), 'utf8');

function makeEl() {
  return { hidden: false, textContent: '' };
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
    assert.match(html, /<script src="\/js\/stats\.js" defer><\/script>/);
    assert.match(html, /<dl class="site-stats" id="site-stats" aria-label="Game Hours activity" hidden>/);
    assert.match(html, /<dt>Players active this week<\/dt>/);
    assert.match(html, /<dd><strong id="stat-active"><\/strong> <span class="site-stats__period">last 7 days<\/span><\/dd>/);
    assert.match(html, /<dt>Total accounts<\/dt>/);
    assert.match(html, /<dd><strong id="stat-total"><\/strong><\/dd>/);
  }
  assert.doesNotMatch(source, /innerHTML/);
  assert.doesNotMatch(source, /username|displayName|profile/i);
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
    assert.equal(failed.els['stat-active'].textContent, '');
    assert.equal(failed.els['stat-total'].textContent, '');
  }
});
