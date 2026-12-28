// Tests for the embeddable SVG player card endpoint.
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { onRequest, renderPlayerCard, resetCardLimits, formatCardTime } from '../web/functions/api/card.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;
let row;
let fail;
function fakeFetch(url, init = {}) {
  const target = new URL(url);
  if (fail) return new Response('{}', { status: 500 });
  if (target.pathname === '/rest/v1/rpc/public_player_profile') {
    return new Response(JSON.stringify(row ? [row] : []), { status: 200, headers: { 'content-type': 'application/json' } });
  }
  return new Response('[]', { status: 200, headers: { 'content-type': 'application/json' } });
}
function get(query = '?name=Parth_7', method = 'GET') {
  return onRequest({ request: new Request('https://gamehours.pages.dev/api/card' + query, { method }), env: ENV });
}
beforeEach(() => {
  resetCardLimits();
  globalThis.fetch = fakeFetch;
  fail = false;
  row = {
    display_name: 'Parth_7', total_seconds: 9000, session_count: 12,
    top_games: [{ name: 'Hades II', seconds: 7200, key_hash: 'leak' }],
    recent_activity: [{ game: 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 600 }],
    play_days: [{ date: '2026-12-20', seconds: 600 }],
  };
});
afterEach(() => { globalThis.fetch = realFetch; });
test('a public player card is a real SVG with playtime, top game, theme styles and a profile link', async () => {
  const res = await get();
  assert.equal(res.status, 200);
  assert.match(res.headers.get('content-type'), /^image\/svg\+xml/);
  assert.equal(res.headers.get('x-content-type-options'), 'nosniff');
  const svg = await res.text();
  assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" width="600" height="240"/);
  assert.match(svg, /Parth_7/);
  assert.match(svg, /2h 30m/);
  assert.match(svg, /Hades II/);
  assert.match(svg, /@media \(prefers-color-scheme: dark\)/);
  assert.ok(svg.includes('.bg { fill: #f4f1e8; }'));
  assert.ok(svg.includes('.bg { fill: #12150e; }'));
  assert.match(svg, /href="https:\/\/gamehours\.pages\.dev\/profile\?name=Parth_7"/);
  assert.match(svg, /gamehours\.pages\.dev\/profile/);
  assert.doesNotMatch(svg, /key_hash|profile_id|leak/i);
  const head = await get('?name=Parth_7', 'HEAD');
  assert.equal(head.status, 200);
  assert.equal(await head.text(), '');
});
test('private or unknown players get a neutral card with no stats and no store cache', async () => {
  row = null;
  const res = await get('?name=Private_Player');
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'no-store');
  const svg = await res.text();
  assert.match(svg, /Private profile or player not found/);
  assert.doesNotMatch(svg, /TOTAL PLAY TIME|Hades|2h 30m|9000|leak/i);
});
test('names and game text are XML-escaped and cards format real durations', async () => {
  row.display_name = 'A<script>&"';
  row.top_games = [{ name: '<img src=x onerror=1>', seconds: 3600 }];
  const svg = await (await get('?name=Parth_7')).text();
  assert.doesNotMatch(svg, /<script>|<img/);
  assert.match(svg, /A&lt;script&gt;&amp;&quot;/);
  assert.match(svg, /&lt;img src=x onerror=1&gt;/);
  assert.match(svg, /&lt;img src=x onerror=1&gt; · 1h/);
  assert.equal(formatCardTime(0), '0m');
  assert.equal(formatCardTime(30), '<1m');
  assert.equal(formatCardTime(3600), '1h');
  assert.equal(formatCardTime(9000), '2h 30m');
  assert.match(renderPlayerCard(null), /Private profile or player not found/);
});
test('the card endpoint refuses writes, bad names, missing env and database errors', async () => {
  assert.equal((await get('?name=Parth_7', 'POST')).status, 405);
  assert.equal((await get('?name=')).status, 400);
  assert.equal((await get('?name=' + 'a'.repeat(61))).status, 400);
  const noEnv = await onRequest({ request: new Request('https://gamehours.pages.dev/api/card?name=Parth_7'), env: {} });
  assert.equal(noEnv.status, 503);
  fail = true;
  assert.equal((await get()).status, 502);
});
test('card requests are rate limited per client', async () => {
  for (let i = 0; i < 120; i += 1) assert.equal((await get()).status, 200, 'request ' + (i + 1));
  const blocked = await get();
  assert.equal(blocked.status, 429);
  assert.ok(Number(blocked.headers.get('retry-after')) >= 1);
});
