// Tests for the server-side IGDB poster search endpoint.
import test from 'node:test';
import assert from 'node:assert/strict';
import {
  cleanGameName,
  handlePosterRequest,
  parseIgdbResults,
  resetTokenCache,
} from '../web/functions/api/posters.js';

const ENV = {
  SUPABASE_URL: 'https://supabase.test',
  SUPABASE_SERVICE_KEY: 'service-secret',
  TWITCH_CLIENT_ID: 'client-id-test',
  TWITCH_CLIENT_SECRET: 'client-secret-test',
};
const KEY_HASH = 'a'.repeat(64);

function fakeFetch(calls, options = {}) {
  return async (url, init = {}) => {
    calls.push({ url: String(url), init, body: init.body ? String(init.body) : '' });
    if (String(url).includes('/rest/v1/profiles')) {
      return new Response(JSON.stringify(options.unknownProfile ? [] : [{ id: 'profile-1' }]), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      });
    }
    if (String(url).includes('id.twitch.tv/oauth2/token')) {
      return new Response(JSON.stringify({ access_token: 'app-token', expires_in: 3600 }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      });
    }
    if (String(url).includes('api.igdb.com/v4/games')) {
      return new Response(JSON.stringify(options.igdbRows || []), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      });
    }
    return new Response('not found', { status: 404 });
  };
}

function request(body, method = 'POST') {
  return new Request('https://gamehours.pages.dev/api/posters', {
    method,
    headers: { 'content-type': 'application/json' },
    body: method === 'GET' ? undefined : JSON.stringify(body),
  });
}

test('folder and exe names become clean game searches', () => {
  assert.equal(cleanGameName('Cyberpunk.2077.v1.63-FitGirl.RePack'), 'Cyberpunk 2077');
  assert.equal(cleanGameName('Hades_II_Update_7[CODEX]'), 'Hades II');
  assert.equal(cleanGameName('C:\\Games\\Elden Ring\\eldenring.exe'), 'Elden Ring');
  assert.equal(cleanGameName('FIFA 23'), 'FIFA 23');
  assert.equal(cleanGameName('Left 4 Dead 2'), 'Left 4 Dead 2');
  assert.equal(cleanGameName(''), '');
});

test('IGDB rows become poster and hero artwork matches', () => {
  const results = parseIgdbResults([
    {
      id: 1029,
      name: 'Hollow Knight',
      first_release_date: 1486684800,
      cover: { image_id: 'co1r5q' },
      artworks: [{ image_id: 'ar1abc' }, { image_id: 'ar2def' }],
      platforms: [{ abbreviation: 'PC' }, { name: 'Nintendo Switch' }],
    },
    { id: 5, name: 'No Cover Game' },
    { name: 'Bad row' },
  ]);
  assert.equal(results.length, 2);
  assert.equal(results[0].igdbId, 1029);
  assert.equal(results[0].name, 'Hollow Knight');
  assert.equal(results[0].year, 2017);
  assert.equal(results[0].posterUrl, 'https://images.igdb.com/igdb/image/upload/t_cover_big_2x/co1r5q.jpg');
  assert.equal(results[0].artworkUrl, 'https://images.igdb.com/igdb/image/upload/t_1080p/ar1abc.jpg');
  assert.deepEqual(results[0].platforms, ['PC', 'Nintendo Switch']);
  assert.equal(results[1].coverUrl, undefined);
});

test('a valid profile gets matches and never sees the Twitch secrets', async () => {
  resetTokenCache();
  const calls = [];
  const rows = [{
    id: 1029,
    name: 'Hollow Knight',
    cover: { image_id: 'co1r5q' },
    artworks: [{ image_id: 'ar1abc' }],
    platforms: [{ abbreviation: 'PC' }],
  }];
  const res = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'Hollow_Knight_v1.2[CODEX].exe' }),
    ENV,
    fakeFetch(calls, { igdbRows: rows }),
  );
  assert.equal(res.status, 200);
  const text = await res.text();
  const body = JSON.parse(text);
  assert.equal(body.query, 'Hollow Knight');
  assert.equal(body.results.length, 1);
  assert.equal(body.results[0].posterUrl.includes('images.igdb.com'), true);
  assert.ok(!text.includes(ENV.TWITCH_CLIENT_SECRET));
  assert.ok(!text.includes('app-token'));
  assert.ok(!text.includes('client-secret-test'));

  const token = calls.find((call) => call.url.includes('id.twitch.tv'));
  assert.ok(token, 'server asks Twitch for an app token');
  assert.ok(token.url.includes('client_id=client-id-test'));
  assert.ok(token.url.includes('client_secret=client-secret-test'));
  const igdb = calls.find((call) => call.url.includes('api.igdb.com'));
  assert.ok(igdb, 'server calls IGDB');
  assert.equal(igdb.init.headers['Client-ID'], 'client-id-test');
  assert.equal(igdb.init.headers.Authorization, 'Bearer app-token');
  assert.ok(igdb.body.includes('search "Hollow Knight";'));
  assert.ok(igdb.body.includes('cover.image_id'));
  assert.ok(igdb.body.includes('artworks.image_id'));
  assert.ok(igdb.body.includes('limit 8;'));
  assert.ok(!igdb.body.includes('CODEX'));
});

test('the server token is cached between searches', async () => {
  resetTokenCache();
  const calls = [];
  const fetchImpl = fakeFetch(calls, { igdbRows: [] });
  await handlePosterRequest(request({ keyHash: KEY_HASH, name: 'Hades' }), ENV, fetchImpl);
  await handlePosterRequest(request({ keyHash: KEY_HASH, name: 'Hades II' }), ENV, fetchImpl);
  assert.equal(calls.filter((call) => call.url.includes('id.twitch.tv')).length, 1);
  assert.equal(calls.filter((call) => call.url.includes('api.igdb.com')).length, 2);
});

test('bad requests, unknown profiles and missing setup are refused', async () => {
  resetTokenCache();
  const calls = [];
  const get = await handlePosterRequest(request({}, 'GET'), ENV, fakeFetch(calls));
  assert.equal(get.status, 405);
  assert.equal(get.headers.get('allow'), 'POST');

  const badHash = await handlePosterRequest(request({ keyHash: 'abc', name: 'Hades' }), ENV, fakeFetch(calls));
  assert.equal(badHash.status, 401);

  const noName = await handlePosterRequest(request({ keyHash: KEY_HASH, name: '   ' }), ENV, fakeFetch(calls));
  assert.equal(noName.status, 400);

  const unknown = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'Hades' }),
    ENV,
    fakeFetch(calls, { unknownProfile: true }),
  );
  assert.equal(unknown.status, 401);

  const notConfigured = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'Hades' }),
    { ...ENV, TWITCH_CLIENT_SECRET: '' },
    fakeFetch(calls),
  );
  assert.equal(notConfigured.status, 503);
  assert.equal((await notConfigured.json()).error, 'posters_not_configured');

  const badJson = await handlePosterRequest(
    new Request('https://gamehours.pages.dev/api/posters', { method: 'POST', body: 'nope' }),
    ENV,
    fakeFetch(calls),
  );
  assert.equal(badJson.status, 400);
});

test('quotes in a search cannot break the IGDB query', async () => {
  resetTokenCache();
  const calls = [];
  await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'Game"; limit 500; fields *;' }),
    ENV,
    fakeFetch(calls, { igdbRows: [] }),
  );
  const igdb = calls.find((call) => call.url.includes('api.igdb.com'));
  assert.ok(igdb);
  assert.ok(igdb.body.includes('search "Game limit 500 fields";') || igdb.body.includes('search "Game; limit'));
  assert.ok(!igdb.body.includes('limit 500;'));
});
