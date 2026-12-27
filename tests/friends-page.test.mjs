// Static wiring checks for the friends page, realtime CSP and privacy copy.
// Run with: node --test tests/friends-page.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');

test('the dashboard has a Friends page with add, accept and remove controls', () => {
  const html = read('web/dashboard.html');
  const js = read('web/js/dashboard.js');
  const friends = read('web/js/friends.js');
  assert.match(html, /href="\/dashboard\/friends" data-nav="friends"/);
  assert.match(html, /id="friends"[^>]*data-page-section="friends"/);
  assert.match(html, /id="friends-add-form"/);
  assert.match(html, /id="friends-username"/);
  assert.match(html, /id="friends-live"/);
  assert.match(html, /id="friends-incoming"/);
  assert.match(html, /id="friends-outgoing"/);
  assert.match(html, /id="friends-list"/);
  assert.match(html, /src="\/js\/hashed\/dashboard-guard\.[0-9a-f]{12}\.js"/);
  assert.match(read('web/js/dashboard-guard.js'), /\/js\/friends\.js/);
  assert.match(js, /PAGES = \[[^\]]*'friends'/);
  assert.match(friends, /action: 'accept'/);
  assert.match(friends, /action: 'remove'/);
  assert.match(friends, /action: 'add'/);
  assert.match(friends, /\/api\/friends/);
  assert.match(read('web/_redirects'), /\/dashboard\/friends \/dashboard 200/);
  assert.match(read('web/sw.js'), /'\/dashboard\/friends': '\/dashboard\.html'/);
  assert.ok(existsSync(new URL('../web/supabase/friends.sql', import.meta.url)));
});

test('the friends realtime channel is allowed by the CSP without weakening the analytics beacon rules', () => {
  const csp = read('web/_headers').split('\n').find((line) => line.includes('Content-Security-Policy'));
  assert.ok(csp);
  const connect = csp.match(/connect-src([^;]+)/);
  assert.ok(connect);
  assert.match(connect[1], /https:\/\/bdbmqbmhvqqjddweyvwh\.supabase\.co/);
  assert.match(connect[1], /wss:\/\/bdbmqbmhvqqjddweyvwh\.supabase\.co/);
  assert.match(connect[1], /https:\/\/cloudflareinsights\.com/);
  assert.match(csp, /script-src 'self' https:\/\/static\.cloudflareinsights\.com/);
  assert.match(read('web/js/friends.js'), /gamehours:friends/);
  assert.doesNotMatch(read('web/js/friends.js'), /SUPABASE_SERVICE|service_role/);
});

test('privacy explains friends live status and local-only screenshots', () => {
  const privacy = read('web/privacy.html');
  assert.match(privacy, /Friends and live status/);
  assert.match(privacy, /accepted friends while both profiles are public/);
  assert.match(privacy, /Screenshots stay on your PC/);
  assert.match(privacy, /Ctrl\+Alt\+S/);
  assert.match(privacy, /never uploaded/);
});
