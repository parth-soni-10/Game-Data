// Try-the-dashboard demo page, guard mode and sample-data API checks.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';
import { SITEMAP_PAGES } from '../scripts/stamp-sitemap.mjs';

const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const html = read('web/demo.html');
const demoSource = read('web/js/dashboard-demo.js');
const guardSource = read('web/js/dashboard-guard.js');

function runDemo() {
  const backing = new Map([['gamehours.key', 'real-user-key'], ['other', 'kept']]);
  const proto = {
    getItem(key) { return backing.has(key) ? backing.get(key) : null; },
    setItem(key, value) { backing.set(key, String(value)); },
    removeItem(key) { backing.delete(key); },
  };
  function Storage() {}
  Storage.prototype = proto;
  const nativeCalls = [];
  const window = {
    location: { href: 'https://gamehours.pages.dev/dashboard?demo=1' },
    Storage,
    fetch(input, init) {
      nativeCalls.push({ input, init });
      return Promise.resolve(new Response('native', { status: 200 }));
    },
  };
  const sandbox = {
    window,
    Response,
    URL,
    Date,
    Promise,
    Error,
    console,
  };
  vm.runInNewContext(demoSource, sandbox, { filename: 'dashboard-demo.js' });
  return { window, proto, backing, nativeCalls };
}

test('the public demo page embeds the real dashboard in demo mode and is discoverable', () => {
  assert.match(html, /<title>Try the Game Hours dashboard demo with sample data<\/title>/);
  assert.match(html, /<meta name="description" content="[^"]{130,160}">/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours\.pages\.dev\/demo">/);
  assert.match(html, /<h1>Try the dashboard<\/h1>/);
  assert.match(html, /Demo mode · sample data only/);
  assert.match(html, /No uploads, no account and no real play time are used in this frame\./);
  assert.match(html, /<iframe class="demo-frame" id="demo-frame" src="\/dashboard\?demo=1" title="Game Hours dashboard demo with sample data">/);
  assert.match(html, /href="\/login"/);
  assert.match(html, /href="\/help\/web-dashboard"/);
  assert.match(html, /<link rel="stylesheet" href="\/css\/hashed\/pages\.[0-9a-f]{12}\.css">/);
  const pagesCss = read('web/css/pages.css');
  assert.match(pagesCss, /@media \(max-width: 48rem\)/);
  assert.match(pagesCss, /height: 760px/);
  assert.ok(SITEMAP_PAGES.some((entry) => entry.loc === 'https://gamehours.pages.dev/demo' && entry.file === 'web/demo.html'));
  assert.match(read('web/sitemap.xml'), /<loc>https:\/\/gamehours\.pages\.dev\/demo<\/loc>/);
  assert.match(read('web/llms.txt'), /https:\/\/gamehours\.pages\.dev\/demo/);
  assert.match(read('web/help/web-dashboard.html'), /href="\/demo"/);
  assert.match(read('DESIGN.md'), /web\/demo\.html/);
});

test('demo mode keeps the real key untouched and answers the dashboard APIs with fixed sample data', async () => {
  const { window, proto, backing, nativeCalls } = runDemo();
  assert.equal(window.__GAMEHOURS_DEMO__, true);
  assert.equal(proto.getItem.call(null, 'gamehours.key'), 'demo-sample-data');
  assert.equal(proto.getItem.call(null, 'other'), 'kept');
  backing.set('other', 'changed');
  assert.equal(backing.get('other'), 'changed');
  proto.removeItem.call(null, 'gamehours.key');
  proto.setItem.call(null, 'gamehours.key', 'overwrite');
  assert.equal(backing.get('gamehours.key'), 'real-user-key', 'real stored key is never changed or removed');

  const get = async (path, init) => (await window.fetch(path, init)).json();
  const summary = await get('/api/summary', { method: 'POST', body: JSON.stringify({ key: 'demo-sample-data' }) });
  assert.equal(summary.profile.name, 'Demo Player');
  assert.equal(summary.games.length, 4);
  assert.equal(summary.totalSeconds, 61500);
  assert.equal(summary.weekSeconds, 9000);
  assert.equal(summary.recap.year.label, '2026');
  assert.equal(summary.games[0].name, 'Hades II');
  assert.equal(summary.games[0].verdict, 'Great bosses');
  assert.equal(summary.devices.length, 2);
  assert.equal(summary.heatmap.length, 7);
  assert.equal(summary.truncated, false);

  const account = await get('/api/account', { method: 'POST', body: JSON.stringify({ key: 'demo-sample-data' }) });
  assert.equal(account.ok, true);
  assert.equal(account.account.displayName, 'Demo_Player');
  assert.equal(account.account.leaderboardOptIn, true);
  const board = await get('/api/leaderboard');
  assert.equal(board.ok, true);
  assert.equal(board.games[0].name, 'Hades II');
  assert.equal(board.players.some((player) => player.username === 'Demo_Player'), true);
  const privacy = await get('/api/social', { method: 'POST', body: JSON.stringify({ action: 'privacy_get' }) });
  assert.deepEqual(privacy.privacy, { hours: true, library: true, wrapped: true, achievements: true });
  const reviews = await get('/api/review', { method: 'POST', body: JSON.stringify({ action: 'list' }) });
  assert.equal(reviews.available, true);
  assert.equal(reviews.reviews[0].game, 'Hades II');
  assert.equal(reviews.reviews[0].spoiler, true);
  const manual = await get('/api/manual-session', { method: 'POST', body: JSON.stringify({ action: 'get' }) });
  assert.deepEqual(manual, { ok: true, enabled: false, sessions: [] });
  const friends = await get('/api/friends', { method: 'POST', body: JSON.stringify({ action: 'list' }) });
  assert.equal(friends.ok, true);
  assert.equal(friends.account.public, true);
  const absolute = await get('https://gamehours.pages.dev/api/summary');
  assert.equal(absolute.profile.name, 'Demo Player');
  assert.equal(nativeCalls.length, 0, 'no /api request reaches the real server');

  const saved = await get('/api/review', {
    method: 'POST',
    body: JSON.stringify({ action: 'save', review: { game: 'Celeste', halfStars: 10, verdict: 'Perfect', notes: 'Sample', spoiler: false } }),
  });
  assert.equal(saved.ok, true);
  assert.equal(saved.review.game, 'Celeste');
  const afterSave = await get('/api/review', { method: 'POST', body: JSON.stringify({ action: 'list' }) });
  assert.equal(afterSave.reviews.length, 2);

  const native = await window.fetch('/not-api', { method: 'GET' });
  assert.equal(await native.text(), 'native');
  assert.equal(nativeCalls.length, 1);
});

test('security headers allow the demo page to frame the dashboard on the same origin only', () => {
  const headers = read('web/_headers');
  const root = headers.slice(headers.indexOf('/*\n'), headers.indexOf('\n\n', headers.indexOf('/*\n')));
  assert.match(root, /frame-ancestors 'self'/, 'CSP allows same-origin framing for the demo iframe');
  assert.match(root, /X-Frame-Options: SAMEORIGIN/, 'X-Frame-Options allows same-origin framing');
  assert.doesNotMatch(root, /frame-ancestors 'none'|X-Frame-Options: DENY/, 'external framing stays blocked');
});

test('the dashboard guard loads the demo script only for demo=1 before the real dashboard', () => {
  assert.ok(guardSource.includes('const demo = /(?:^\\?|&)demo=1(?:&|$)/.test(search);'));
  assert.ok(guardSource.includes("...(demo ? [['/js/dashboard-demo.js', false]] : []),"));
  assert.ok(guardSource.includes('if (!demo && !key)'));
  assert.ok(guardSource.includes('window.__GAMEHOURS_DEMO__ = true'));
});
