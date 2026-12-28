// Tests for the beat-it per-game cards, top 10 grid card and optional public
// library data. Uses a small in-memory Supabase stand-in.
import test, { beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import { onRequest as profileRequest } from '../web/functions/api/profile.js';
import { onRequest as cardRequest, renderBeatCard, renderTopGridCard, resetCardLimits } from '../web/functions/api/card.js';

const ENV = { SUPABASE_URL: 'https://supabase.test', SUPABASE_SERVICE_KEY: 'test-key' };
const realFetch = globalThis.fetch;
const PID = 'aaaaaaaa-0000-0000-0000-000000000001';
let db;
let calls;
let gameDetailsMissing;
let sharedReviewsMissing;

function jsonResponse(data, status = 200) {
  return new Response(JSON.stringify(data), {
    status,
    headers: { 'content-type': 'application/json' },
  });
}

function filterRows(table, params) {
  let rows = [...(db[table] || [])];
  for (const [key, value] of params.entries()) {
    if (['select', 'order', 'limit', 'offset', 'on_conflict'].includes(key)) continue;
    if (value.startsWith('eq.')) {
      const target = decodeURIComponent(value.slice(3));
      rows = rows.filter((row) => String(row[key]) === target);
    } else if (value.startsWith('gt.')) {
      const target = Number(value.slice(3));
      rows = rows.filter((row) => Number(row[key]) > target);
    }
  }
  return rows;
}

async function fakeFetch(url, init = {}) {
  const target = new URL(url);
  const method = (init.method || 'GET').toUpperCase();
  calls.push({ method, path: target.pathname, query: target.search });
  if (target.pathname === '/rest/v1/rpc/public_player_profile') {
    const body = init.body ? JSON.parse(init.body) : {};
    const row = db.rpc[body.p_name];
    return jsonResponse(row ? [row] : []);
  }
  const prefix = '/rest/v1/';
  if (!target.pathname.startsWith(prefix)) return jsonResponse({ message: 'bad path' }, 404);
  const table = target.pathname.slice(prefix.length);
  if (table === 'game_details' && gameDetailsMissing) {
    return jsonResponse({ message: 'relation gamehours.game_details does not exist' }, 404);
  }
  if (table === 'shared_reviews' && sharedReviewsMissing) {
    return jsonResponse({ message: 'relation gamehours.shared_reviews does not exist' }, 404);
  }
  if (!Object.prototype.hasOwnProperty.call(db, table)) {
    return jsonResponse({ message: `relation gamehours.${table} does not exist` }, 404);
  }
  if (method === 'GET') {
    const rows = filterRows(table, target.searchParams);
    const limit = Number(target.searchParams.get('limit'));
    const offset = Number(target.searchParams.get('offset') || 0);
    return jsonResponse(rows.slice(offset, Number.isFinite(limit) && limit > 0 ? offset + limit : undefined));
  }
  return jsonResponse({ message: 'unsupported' }, 405);
}

function resetDb() {
  const games = [];
  const sessions = [];
  const details = [];
  for (let i = 1; i <= 12; i += 1) {
    const id = `game-${i}`;
    games.push({ id, name: i === 12 ? 'Long Game Twelve' : `Game ${i}`, profile_id: PID });
    sessions.push({ id: `s-${i}`, game_id: id, profile_id: PID, seconds: (13 - i) * 600 });
  }
  games[0].name = 'Hades II';
  games[1].name = 'Celeste';
  games[2].name = 'Hollow Knight';
  games[3].name = '<script>alert(1)</script>';
  games[4].name = 'Old Finish';
  for (const row of [
    { game_id: 'game-1', status: 'finished', finished_on: '2026-12-20', half_stars: 9, verdict: 'Great bosses' },
    { game_id: 'game-2', status: 'completed', finished_on: '2026-12-25', half_stars: 10, verdict: 'Perfect' },
    { game_id: 'game-3', status: 'playing', finished_on: null, half_stars: 8, verdict: 'Still going' },
    { game_id: 'game-4', status: 'finished', finished_on: '2026-12-01', half_stars: 0, verdict: '<b>raw</b>' },
    { game_id: 'game-5', status: '', finished_on: '2026-11-01', half_stars: 7, verdict: 'Older' },
    { game_id: 'game-6', status: 'dropped', finished_on: '2026-12-28', half_stars: 5, verdict: 'Dropped' },
  ]) details.push({ ...row, profile_id: PID });
  db = {
    rpc: {
      Parth_7: {
        display_name: 'Parth_7',
        total_seconds: 46800,
        session_count: 12,
        top_games: [{ name: 'Hades II', seconds: 7200 }],
        recent_activity: [{ game: 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 600 }],
        play_days: [{ date: '2026-12-20', seconds: 600 }],
      },
    },
    profiles: [{ id: PID, username: 'parth_7', username_key: 'parth_7', leaderboard_opt_in: true }],
    profile_privacy: [],
    games,
    sessions,
    game_details: details,
    shared_reviews: [
      { profile_id: PID, game_key: 'hades ii', game_name: 'Hades II', half_stars: 9, verdict: 'Great bosses', notes: 'Hidden <b>twist</b>', spoiler: true, updated_at: '2026-12-27T10:00:00Z' },
      { profile_id: PID, game_key: 'celeste', game_name: 'Celeste', half_stars: 10, verdict: 'Perfect', notes: 'No spoilers', spoiler: false, updated_at: '2026-12-28T10:00:00Z' },
    ],
  };
}

function profileGet(query) {
  return profileRequest({
    request: new Request('https://gamehours.pages.dev/api/profile' + query),
    env: ENV,
  });
}
function cardGet(query, method = 'GET') {
  return cardRequest({
    request: new Request('https://gamehours.pages.dev/api/card' + query, { method }),
    env: ENV,
  });
}

beforeEach(() => {
  resetDb();
  calls = [];
  gameDetailsMissing = false;
  sharedReviewsMissing = false;
  resetCardLimits();
  globalThis.fetch = fakeFetch;
});
afterEach(() => { globalThis.fetch = realFetch; });

test('the optional public library adds up to ten real top games and finished games only', async () => {
  const res = await profileGet('?name=Parth_7&include=library');
  assert.equal(res.status, 200);
  const data = await res.json();
  assert.equal(data.ok, true);
  assert.equal(data.public, true);
  const profile = data.profile;
  assert.equal(profile.topGames.length, 10, 'top 10 grid gets ten real games when ten exist');
  assert.deepEqual(profile.topGames[0], { name: 'Hades II', seconds: 7200 });
  assert.equal(profile.topGames[9].name, 'Game 10');
  assert.equal(profile.finishedGames.length, 4);
  assert.deepEqual(profile.finishedGames[0], {
    name: 'Celeste', seconds: 6600, status: 'completed', finishedOn: '2026-12-25', halfStars: 10, verdict: 'Perfect',
  });
  assert.deepEqual(profile.finishedGames.map((g) => g.name), ['Celeste', 'Hades II', '<script>alert(1)</script>', 'Old Finish']);
  assert.equal(profile.finishedGames.some((g) => g.name === 'Hollow Knight'), false, 'playing games are not finished');
  assert.equal(profile.finishedGames.some((g) => g.name === 'Game 6'), false, 'dropped games stay out of beat-it cards');
  assert.equal(profile.reviews.length, 2);
  const hadesReview = profile.reviews.find((r) => r.game === 'Hades II');
  assert.deepEqual(hadesReview, {
    game: 'Hades II',
    gameKey: 'hades ii',
    halfStars: 9,
    verdict: 'Great bosses',
    notes: 'Hidden <b>twist</b>',
    spoiler: true,
    updatedAt: '2026-12-27T10:00:00.000Z',
  });
  assert.equal(profile.reviews.find((r) => r.game === 'Celeste').spoiler, false);
  const text = JSON.stringify(data);
  assert.doesNotMatch(text, /key_hash|profile_id|leak/i);
  assert.ok(calls.some((call) => call.path.endsWith('/games')));
  assert.ok(calls.some((call) => call.path.endsWith('/game_details')));
  assert.ok(calls.some((call) => call.path.endsWith('/shared_reviews')));
});

test('without include=library the profile endpoint keeps its original calls and fields', async () => {
  const res = await profileGet('?name=Parth_7');
  const data = await res.json();
  assert.equal(calls.length, 1, 'only the public profile RPC runs');
  assert.equal(data.profile.topGames.length, 1);
  assert.equal('finishedGames' in data.profile, false);
});

test('library visibility off empties every public library list and hides finished cards', async () => {
  db.profile_privacy = [{ profile_id: PID, show_hours: true, show_library: false, show_wrapped: true }];
  const res = await profileGet('?name=Parth_7&include=library');
  const data = await res.json();
  assert.deepEqual(data.profile.topGames, []);
  assert.deepEqual(data.profile.recentActivity, []);
  assert.deepEqual(data.profile.finishedGames, []);
  assert.deepEqual(data.profile.reviews, []);
  const card = await cardGet('?name=Parth_7&kind=beat&game=Hades%20II');
  assert.equal(card.status, 200);
  assert.equal(card.headers.get('cache-control'), 'no-store');
  const svg = await card.text();
  assert.match(svg, /No finished game/);
  assert.doesNotMatch(svg, /Hades|Great bosses|4\.5 \/ 5/);
  const grid = await cardGet('?name=Parth_7&kind=top10');
  const gridSvg = await grid.text();
  assert.match(gridSvg, /No top games yet/);
  assert.doesNotMatch(gridSvg, /Hades|Celeste|Game 1/);
});

test('a missing game_details table still gives a top 10 grid but no invented finished games', async () => {
  gameDetailsMissing = true;
  const res = await profileGet('?name=Parth_7&include=library');
  const data = await res.json();
  assert.equal(data.profile.topGames.length, 10);
  assert.deepEqual(data.profile.finishedGames, []);
  assert.equal(data.profile.reviews.length, 2, 'shared reviews still load without game_details');
  const card = await cardGet('?name=Parth_7&kind=top10');
  assert.equal(card.status, 200);
  assert.match(await card.text(), /GAME HOURS · TOP 10/);
});

test('a missing shared reviews table still gives the rest of the public library', async () => {
  sharedReviewsMissing = true;
  const res = await profileGet('?name=Parth_7&include=library');
  const data = await res.json();
  assert.equal(data.profile.topGames.length, 10);
  assert.equal(data.profile.finishedGames.length, 4);
  assert.deepEqual(data.profile.reviews, []);
  const card = await cardGet('?name=Parth_7&kind=beat&game=Hades%20II');
  assert.equal(card.status, 200);
});

test('a beat-it card uses one real finished game with date, play time, rating, verdict and profile link', async () => {
  const res = await cardGet('?name=Parth_7&kind=beat&game=Hades%20II');
  assert.equal(res.status, 200);
  assert.match(res.headers.get('content-type'), /^image\/svg\+xml/);
  assert.equal(res.headers.get('cache-control'), 'public, max-age=300');
  const svg = await res.text();
  assert.match(svg, /^<svg xmlns="http:\/\/www\.w3\.org\/2000\/svg" width="600" height="240"/);
  assert.match(svg, /GAME HOURS · BEATEN · BEAT-IT CARD/);
  assert.match(svg, /Hades II/);
  assert.match(svg, /2h/);
  assert.match(svg, /20 Dec 2026/);
  assert.match(svg, /4\.5 \/ 5/);
  assert.match(svg, /Great bosses/);
  assert.match(svg, /href="https:\/\/gamehours\.pages\.dev\/profile\?name=Parth_7"/);
  assert.equal((await cardGet('?name=Parth_7&kind=beat&game=Hades%20II', 'HEAD')).status, 200);

  const completed = await (await cardGet('?name=Parth_7&kind=beat&game=Celeste')).text();
  assert.match(completed, /GAME HOURS · COMPLETED · BEAT-IT CARD/);
  assert.match(completed, /25 Dec 2026/);
  assert.match(completed, /5\.0 \/ 5/);
});

test('beat-it cards escape game text, reject missing games or bad input and stay neutral for private players', async () => {
  const escaped = await (await cardGet('?name=Parth_7&kind=beat&game=' + encodeURIComponent('<script>alert(1)</script>'))).text();
  assert.doesNotMatch(escaped, /<script>|<b>raw/);
  assert.match(escaped, /&lt;script&gt;alert\(1\)&lt;\/script&gt;/);
  assert.match(escaped, /&lt;b&gt;raw&lt;\/b&gt;/);
  assert.equal((await cardGet('?name=Parth_7&kind=beat&game=Hollow%20Knight')).headers.get('cache-control'), 'no-store');
  assert.match(await (await cardGet('?name=Parth_7&kind=beat&game=Hollow%20Knight')).text(), /No finished game/);
  assert.equal((await cardGet('?name=Parth_7&kind=beat')).status, 400);
  assert.equal((await cardGet('?name=Parth_7&kind=beat&game=' + 'x'.repeat(201))).status, 400);
  const privateRes = await cardGet('?name=Private_One&kind=beat&game=Hades%20II');
  assert.equal(privateRes.status, 200);
  assert.equal(privateRes.headers.get('cache-control'), 'no-store');
  assert.match(await privateRes.text(), /Private profile or player not found/);
  assert.match(renderBeatCard(null, 'Hades II'), /Private profile or player not found/);
});

test('the top 10 grid card lays out up to ten real games and is honest when fewer exist', async () => {
  const res = await cardGet('?name=Parth_7&kind=top10');
  assert.equal(res.status, 200);
  assert.equal(res.headers.get('cache-control'), 'public, max-age=300');
  const svg = await res.text();
  assert.match(svg, /width="600" height="430" viewBox="0 0 600 430"/);
  assert.match(svg, /GAME HOURS · TOP 10/);
  assert.match(svg, /Hades II/);
  assert.match(svg, /Game 10/);
  assert.match(svg, /10 games by play time/);
  assert.doesNotMatch(svg, /Game 11|Game 12|Long Game Twelve/);
  assert.equal((svg.match(/class="tile"/g) || []).length, 10, 'exactly ten grid tiles');
  assert.doesNotMatch(svg, /key_hash|profile_id|leak/i);

  const three = {
    displayName: 'Parth_7',
    topGames: [{ name: 'A & B', seconds: 3600 }, { name: '<C>', seconds: 1800 }, { name: 'D', seconds: 60 }],
  };
  const small = renderTopGridCard(three);
  assert.match(small, /height="256" viewBox="0 0 600 256"/);
  assert.match(small, /A &amp; B/);
  assert.match(small, /&lt;C&gt;/);
  assert.match(small, /3 games by play time/);
  assert.match(renderTopGridCard({ displayName: 'Parth_7', topGames: [] }), /No top games yet/);
  assert.match(renderTopGridCard(null), /Private profile or player not found/);
  const privateRes = await cardGet('?name=Private_One&kind=top10');
  assert.equal(privateRes.headers.get('cache-control'), 'no-store');
  assert.match(await privateRes.text(), /Private profile or player not found/);
});
