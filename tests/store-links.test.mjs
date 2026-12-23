// Tests for real game store links and the tile/row click overlays.
// Run with: node --test tests/store-links.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { gameStoreUrl, safeStoreUrl } from '../web/js/store-links.js';
import { buildSummary } from '../web/functions/api/summary.js';
import { gameStoreInfo } from '../web/functions/lib/recap.js';

test('a real Steam app id gives the Steam store page in a new tab', () => {
  assert.equal(gameStoreUrl({ steamAppId: 227300 }), 'https://store.steampowered.com/app/227300/');
  assert.equal(gameStoreUrl({ posterUrl: 'https://cdn.cloudflare.steamstatic.com/steam/apps/1245620/library_600x900.jpg' }), 'https://store.steampowered.com/app/1245620/');
  assert.equal(gameStoreUrl({ iconUrl: 'https://cdn.akamai.steamstatic.com/steam/apps/730/capsule_231x87.jpg' }), 'https://store.steampowered.com/app/730/');
});

test('a real other store URL is kept, while a guessed or unsafe value stays plain', () => {
  assert.equal(gameStoreUrl({ storeUrl: 'https://store.epicgames.com/en-US/p/hades-ii' }), 'https://store.epicgames.com/en-US/p/hades-ii');
  assert.equal(gameStoreUrl({ storeUrl: 'javascript:alert(1)' }), '');
  assert.equal(gameStoreUrl({ storeUrl: 'http://example.com/game' }), '');
  assert.equal(gameStoreUrl({ steamAppId: 'not-a-number' }), '');
  assert.equal(gameStoreUrl({ name: 'Hades II', igdbId: 12345, source: 'Steam' }), '', 'an IGDB id or a name is never guessed into a link');
  assert.equal(gameStoreUrl({}), '');
  assert.equal(gameStoreUrl(null), '');
  assert.equal(safeStoreUrl('https://store.steampowered.com/app/42/'), 'https://store.steampowered.com/app/42/');
});

test('the summary server sends real storeUrl and steamAppId from game data only', () => {
  const profile = { name: 'Parth', daily_goal_minutes: 0 };
  const games = [
    { id: 'g1', name: 'Euro Truck', source: 'Steam', poster_url: 'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_600x900.jpg' },
    { id: 'g2', name: 'Epic Game', source: 'Epic', store_url: 'https://store.epicgames.com/en-US/p/game' },
    { id: 'g3', name: 'Local Game', source: 'Other' },
  ];
  const sessions = [
    { id: 's1', game_id: 'g1', started_at: '2026-12-20T10:00:00Z', ended_at: '2026-12-20T11:00:00Z', seconds: 3600 },
    { id: 's2', game_id: 'g2', started_at: '2026-12-20T11:00:00Z', ended_at: '2026-12-20T12:00:00Z', seconds: 3600 },
    { id: 's3', game_id: 'g3', started_at: '2026-12-20T12:00:00Z', ended_at: '2026-12-20T13:00:00Z', seconds: 3600 },
  ];
  const summary = buildSummary(profile, games, sessions, 0, Date.parse('2026-12-20T14:00:00Z'));
  const byName = Object.fromEntries(summary.games.map((g) => [g.name, g]));
  assert.equal(byName['Euro Truck'].steamAppId, 227300);
  assert.equal(byName['Euro Truck'].storeUrl, 'https://store.steampowered.com/app/227300/');
  assert.equal(byName['Epic Game'].storeUrl, 'https://store.epicgames.com/en-US/p/game');
  assert.equal(byName['Local Game'].storeUrl, '');
  assert.equal(byName['Local Game'].steamAppId, null);
  const year = summary.recap.year;
  const recapGames = Object.fromEntries(year.games.map((g) => [g.name, g]));
  assert.equal(recapGames['Euro Truck'].storeUrl, 'https://store.steampowered.com/app/227300/');
  assert.equal(recapGames['Local Game'].storeUrl, '');
  assert.deepEqual(gameStoreInfo({ name: 'Unknown' }, '', ''), { steamAppId: null, storeUrl: '' });
});

test('the dashboard wraps poster tiles and game rows in real new-tab links only when a link exists', () => {
  const js = readFileSync(new URL('../web/js/dashboard.js', import.meta.url), 'utf8');
  const css = readFileSync(new URL('../web/css/recap.css', import.meta.url), 'utf8');
  assert.match(js, /function storeLink\(className, game, name\) \{/);
  assert.match(js, /const url = gameStoreUrl\(game\);\s*if \(!url\) return null;/);
  assert.match(js, /link\.target = '_blank';/);
  assert.match(js, /link\.rel = 'noopener noreferrer';/);
  assert.match(js, /link\.setAttribute\('aria-label', `Open \$\{name\} store page in a new tab`\);/);
  assert.match(js, /const tileLink = storeLink\('poster-tile__link', game, name\);\s*if \(tileLink\) li\.appendChild\(tileLink\);/);
  assert.match(js, /const rowLink = storeLink\('game__link', game, name\);\s*if \(rowLink\) li\.appendChild\(rowLink\);/);
  assert.match(css, /\.poster-tile__link \{/);
  assert.match(css, /\.game__link \{/);
});
