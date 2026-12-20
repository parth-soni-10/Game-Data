// Tests for the server-side poster search endpoint (IGDB and key-free Steam).
import test, { beforeEach } from 'node:test';
import assert from 'node:assert/strict';
import {
  cleanGameName,
  coverQueryNames,
  findCover,
  handlePosterRequest,
  parseIgdbResults,
  parseSteamResults,
  resetPosterCache,
  resetPosterLimits,
  resetTokenCache,
} from '../web/functions/api/posters.js';

beforeEach(() => {
  resetPosterLimits();
  resetPosterCache();
  resetTokenCache();
});

const ENV = {
  SUPABASE_URL: 'https://supabase.test',
  SUPABASE_SERVICE_KEY: 'service-secret',
  TWITCH_CLIENT_ID: 'client-id-test',
  TWITCH_CLIENT_SECRET: 'client-secret-test',
};
const STEAM_ENV = {
  SUPABASE_URL: 'https://supabase.test',
  SUPABASE_SERVICE_KEY: 'service-secret',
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
    if (String(url).includes('store.steampowered.com/api/storesearch')) {
      if (options.steamError) throw new Error('steam_offline');
      if (options.steamStatus) return new Response('error', { status: options.steamStatus });
      const term = new URL(url).searchParams.get('term');
      const items = typeof options.steamItems === 'function' ? options.steamItems(term) : (options.steamItems || []);
      return new Response(JSON.stringify({ items }), {
        status: 200,
        headers: { 'content-type': 'application/json' },
      });
    }
    if (String(url).startsWith('https://cdn.cloudflare.steamstatic.com/steam/apps/')) {
      const missing = options.missingHero && String(url).endsWith('/library_hero.jpg');
      return new Response('', { status: missing ? 404 : 200 });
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
  assert.equal(cleanGameName('D:\\Renamed Folder\\EldenRing.exe'), 'Elden Ring');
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

test('the same query is answered from a short server cache', async () => {
  resetPosterCache();
  resetTokenCache();
  const calls = [];
  const rows = [{ id: 1029, name: 'Hollow Knight', cover: { image_id: 'co1r5q' } }];
  const fetchImpl = fakeFetch(calls, { igdbRows: rows });
  const first = await handlePosterRequest(request({ keyHash: KEY_HASH, name: 'Hollow_Knight' }), ENV, fetchImpl);
  assert.equal(first.status, 200);
  const igdbBefore = calls.filter((call) => call.url.includes('api.igdb.com')).length;
  const second = await handlePosterRequest(request({ keyHash: KEY_HASH, name: 'Hollow Knight' }), ENV, fetchImpl);
  assert.equal(second.status, 200);
  const body = await second.json();
  assert.equal(body.results.length, 1);
  assert.equal(body.cached, true);
  assert.equal(calls.filter((call) => call.url.includes('api.igdb.com')).length, igdbBefore);
});

test('poster searches are rate limited per IP and per key', async () => {
  const calls = [];
  const fetchImpl = fakeFetch(calls, { igdbRows: [] });
  const send = (address) => handlePosterRequest(
    new Request('https://gamehours.pages.dev/api/posters', {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'cf-connecting-ip': address },
      body: JSON.stringify({ keyHash: KEY_HASH, name: `Game ${Math.random()}` }),
    }),
    ENV,
    fetchImpl,
  );
  for (let i = 0; i < 30; i += 1) {
    const res = await send('203.0.113.9');
    assert.equal(res.status, 200, `search ${i + 1}`);
  }
  const blocked = await send('203.0.113.9');
  assert.equal(blocked.status, 429);
  assert.equal((await blocked.json()).error, 'rate_limited');
  assert.ok(Number(blocked.headers.get('retry-after')) >= 1);
  const otherIp = await send('203.0.113.10');
  assert.equal(otherIp.status, 200, 'another IP is not blocked');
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

  const noSupabase = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'Hades' }),
    { ...STEAM_ENV, SUPABASE_SERVICE_KEY: '' },
    fakeFetch(calls),
  );
  assert.equal(noSupabase.status, 503);
  assert.equal((await noSupabase.json()).error, 'unavailable');

  const badJson = await handlePosterRequest(
    new Request('https://gamehours.pages.dev/api/posters', { method: 'POST', body: 'nope' }),
    ENV,
    fakeFetch(calls),
  );
  assert.equal(badJson.status, 400);
});

test('Steam rows become poster and hero art matches without keys', () => {
  const results = parseSteamResults([
    {
      type: 'app',
      id: 1245620,
      name: 'ELDEN RING',
      platforms: { windows: true, mac: false, linux: false },
    },
    { type: 'app', id: 1029, name: 'Hollow Knight', platforms: { mac: true, linux: true } },
    { type: 'app', name: 'Bad row' },
    { id: 5 },
  ]);
  assert.equal(results.length, 2);
  assert.equal(results[0].igdbId, 1245620);
  assert.equal(results[0].name, 'ELDEN RING');
  assert.equal(results[0].year, null);
  assert.deepEqual(results[0].platforms, ['PC']);
  assert.equal(
    results[0].posterUrl,
    'https://cdn.cloudflare.steamstatic.com/steam/apps/1245620/library_600x900.jpg',
  );
  assert.equal(
    results[0].artworkUrl,
    'https://cdn.cloudflare.steamstatic.com/steam/apps/1245620/library_hero.jpg',
  );
  assert.deepEqual(results[1].platforms, ['macOS', 'Linux']);
});

test('without Twitch keys a valid profile gets Steam results and no secrets', async () => {
  resetTokenCache();
  const calls = [];
  const res = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'Elden_Ring_v1.1[CODEX].exe' }),
    STEAM_ENV,
    fakeFetch(calls, {
      steamItems: [
        {
          type: 'app',
          id: 1245620,
          name: 'ELDEN RING',
          platforms: { windows: true, mac: false, linux: false },
        },
        { type: 'app', id: 2622380, name: 'ELDEN RING NIGHTREIGN', platforms: { windows: true } },
      ],
    }),
  );
  assert.equal(res.status, 200);
  const text = await res.text();
  const body = JSON.parse(text);
  assert.equal(body.query, 'Elden Ring');
  assert.equal(body.results.length, 2);
  assert.equal(body.results[0].igdbId, 1245620);
  assert.equal(body.results[0].name, 'ELDEN RING');
  assert.equal(body.results[0].year, null);
  assert.deepEqual(body.results[0].platforms, ['PC']);
  assert.equal(
    body.results[0].posterUrl,
    'https://cdn.cloudflare.steamstatic.com/steam/apps/1245620/library_600x900.jpg',
  );
  assert.equal(
    body.results[0].artworkUrl,
    'https://cdn.cloudflare.steamstatic.com/steam/apps/1245620/library_hero.jpg',
  );
  const search = calls.find((call) => call.url.includes('store.steampowered.com/api/storesearch'));
  assert.ok(search, 'server calls the Steam store search');
  const url = new URL(search.url);
  assert.equal(url.searchParams.get('term'), 'Elden Ring');
  assert.equal(url.searchParams.get('cc'), 'us');
  assert.equal(url.searchParams.get('l'), 'en');
  assert.equal(calls.some((call) => call.url.includes('id.twitch.tv')), false);
  assert.equal(calls.some((call) => call.url.includes('api.igdb.com')), false);
  assert.ok(!text.includes('client-secret-test'));
});

test('Steam art falls back to header.jpg when hero art is missing', async () => {
  resetTokenCache();
  const calls = [];
  const res = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'Hollow Knight' }),
    STEAM_ENV,
    fakeFetch(calls, {
      missingHero: true,
      steamItems: [
        { type: 'app', id: 367520, name: 'Hollow Knight', platforms: { windows: true } },
      ],
    }),
  );
  assert.equal(res.status, 200);
  const body = await res.json();
  assert.equal(body.results.length, 1);
  assert.equal(
    body.results[0].posterUrl,
    'https://cdn.cloudflare.steamstatic.com/steam/apps/367520/library_600x900.jpg',
  );
  assert.equal(
    body.results[0].artworkUrl,
    'https://cdn.cloudflare.steamstatic.com/steam/apps/367520/header.jpg',
  );
  const hero = calls.find((call) => call.url.endsWith('/library_hero.jpg'));
  assert.ok(hero, 'server checks the hero art');
  assert.equal(hero.init.method, 'HEAD');
});

test('Steam failure or no matches returns an empty list, not an error', async () => {
  resetTokenCache();
  for (const options of [
    { steamError: true },
    { steamStatus: 503 },
    { steamItems: [] },
  ]) {
    const calls = [];
    const res = await handlePosterRequest(
      request({ keyHash: KEY_HASH, name: 'No Such Game' }),
      STEAM_ENV,
      fakeFetch(calls, options),
    );
    assert.equal(res.status, 200);
    const body = await res.json();
    assert.equal(body.query, 'No Such Game');
    assert.deepEqual(body.results, []);
  }

  const unknown = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'Hades' }),
    STEAM_ENV,
    fakeFetch([], { unknownProfile: true }),
  );
  assert.equal(unknown.status, 401);
  assert.equal((await unknown.json()).error, 'invalid_key');
});

test('a trailing Latest is dropped for the cover lookup so the real Steam app is found', () => {
  assert.deepEqual(coverQueryNames('Euro Truck Simulator 2 Latest'), ['Euro Truck Simulator 2 Latest', 'Euro Truck Simulator 2']);
  assert.deepEqual(
    coverQueryNames('Elden Ring Deluxe Edition'),
    ['Elden Ring Deluxe Edition', 'Elden Ring Deluxe', 'Elden Ring'],
  );
  assert.deepEqual(coverQueryNames('Hollow Knight'), ['Hollow Knight']);
  assert.deepEqual(coverQueryNames(''), []);
});

test('poster search falls back to the base title and reports the matched query', async () => {
  resetPosterCache();
  const calls = [];
  const items = (term) => {
    if (term === 'Euro Truck Simulator 2 Latest') return [];
    if (term === 'Euro Truck Simulator 2') {
      return [{ type: 'app', id: 227300, name: 'Euro Truck Simulator 2', platforms: { windows: true } }];
    }
    return [];
  };
  const res = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'Euro Truck Simulator 2 Latest' }),
    STEAM_ENV,
    fakeFetch(calls, { steamItems: items }),
  );
  assert.equal(res.status, 200);
  const body = await res.json();
  assert.equal(body.query, 'Euro Truck Simulator 2 Latest');
  assert.equal(body.matchedQuery, 'Euro Truck Simulator 2');
  assert.equal(body.results.length, 1);
  assert.equal(body.results[0].igdbId, 227300);
  const terms = calls
    .filter((call) => call.url.includes('store.steampowered.com/api/storesearch'))
    .map((call) => new URL(call.url).searchParams.get('term'));
  assert.deepEqual(terms, ['Euro Truck Simulator 2 Latest', 'Euro Truck Simulator 2']);

  const again = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'Euro Truck Simulator 2 Latest' }),
    STEAM_ENV,
    fakeFetch(calls, { steamItems: items }),
  );
  const cached = await again.json();
  assert.equal(cached.cached, true);
  assert.equal(cached.matchedQuery, 'Euro Truck Simulator 2');
  assert.equal(calls.filter((call) => call.url.includes('store.steampowered.com')).length, 2);
});

test('findCover returns a real cover only for an exact title match', async () => {
  resetPosterCache();
  const calls = [];
  const fetchImpl = fakeFetch(calls, {
    steamItems: (term) => {
      if (term === 'Euro Truck Simulator 2 Latest') return [];
      if (term === 'Euro Truck Simulator 2') {
        return [{ type: 'app', id: 227300, name: 'Euro Truck Simulator 2', platforms: { windows: true } }];
      }
      if (term === 'Hades') {
        return [{ type: 'app', id: 1, name: 'Hades II', platforms: { windows: true } }];
      }
      if (term === 'Cyberpunk 2077') {
        return [{ type: 'app', id: 1091500, name: 'Cyberpunk 2077', platforms: { windows: true } }];
      }
      return [];
    },
  });
  const cover = await findCover('Euro Truck Simulator 2 Latest', STEAM_ENV, fetchImpl);
  assert.ok(cover);
  assert.equal(cover.name, 'Euro Truck Simulator 2');
  assert.equal(cover.matchedQuery, 'Euro Truck Simulator 2');
  assert.equal(cover.provider, 'steam');
  assert.equal(cover.posterUrl, 'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_600x900.jpg');
  assert.equal(cover.artworkUrl, 'https://cdn.cloudflare.steamstatic.com/steam/apps/227300/library_hero.jpg');

  resetPosterCache();
  const noMatch = await findCover('Hades', STEAM_ENV, fetchImpl);
  assert.equal(noMatch, null, 'a sequel with a different title is not used');

  resetPosterCache();
  const edition = await findCover('Cyberpunk 2077 Deluxe Edition', STEAM_ENV, fetchImpl);
  assert.ok(edition);
  assert.equal(edition.name, 'Cyberpunk 2077');
  assert.equal(edition.matchedQuery, 'Cyberpunk 2077');
  assert.equal(edition.posterUrl, 'https://cdn.cloudflare.steamstatic.com/steam/apps/1091500/library_600x900.jpg');

  resetPosterCache();
  const missing = await findCover('No Such Game', STEAM_ENV, fakeFetch([], { steamItems: [] }));
  assert.equal(missing, null);
});

test('renamed folders, edition suffixes and punctuation match the same cover as the app', async () => {
  resetPosterCache();
  const renameCalls = [];
  const renamed = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'D:\\Renamed Folder\\EldenRing.exe' }),
    STEAM_ENV,
    fakeFetch(renameCalls, {
      steamItems: (term) => (term === 'Elden Ring'
        ? [{ type: 'app', id: 1245620, name: 'ELDEN RING', platforms: { windows: true } }]
        : []),
    }),
  );
  const renamedBody = await renamed.json();
  assert.equal(renamedBody.query, 'Elden Ring');
  assert.equal(renamedBody.cover.name, 'ELDEN RING');
  assert.equal(
    renamedBody.cover.posterUrl,
    'https://cdn.cloudflare.steamstatic.com/steam/apps/1245620/library_600x900.jpg',
  );

  resetPosterCache();
  const editionCalls = [];
  const edition = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'Cyberpunk 2077 Deluxe Edition' }),
    STEAM_ENV,
    fakeFetch(editionCalls, {
      steamItems: (term) => (term === 'Cyberpunk 2077'
        ? [{ type: 'app', id: 1091500, name: 'Cyberpunk 2077', platforms: { windows: true } }]
        : []),
    }),
  );
  const editionBody = await edition.json();
  assert.equal(editionBody.matchedQuery, 'Cyberpunk 2077');
  assert.equal(editionBody.cover.igdbId, 1091500);
  const editionTerms = editionCalls
    .filter((call) => call.url.includes('store.steampowered.com/api/storesearch'))
    .map((call) => new URL(call.url).searchParams.get('term'));
  assert.deepEqual(editionTerms, [
    'Cyberpunk 2077 Deluxe Edition',
    'Cyberpunk 2077 Deluxe',
    'Cyberpunk 2077',
  ]);

  resetPosterCache();
  const punctuationCalls = [];
  const punctuation = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'The Witcher 3: Wild Hunt — Complete Edition™' }),
    STEAM_ENV,
    fakeFetch(punctuationCalls, {
      steamItems: (term) => (term === 'The Witcher 3: Wild Hunt'
        ? [{ type: 'app', id: 292030, name: 'The Witcher 3: Wild Hunt', platforms: { windows: true } }]
        : []),
    }),
  );
  const punctuationBody = await punctuation.json();
  assert.equal(punctuationBody.matchedQuery, 'The Witcher 3: Wild Hunt');
  assert.equal(punctuationBody.cover.igdbId, 292030);

  resetPosterCache();
  const none = await handlePosterRequest(
    request({ keyHash: KEY_HASH, name: 'No Such Game' }),
    STEAM_ENV,
    fakeFetch([], { steamItems: [] }),
  );
  const noneBody = await none.json();
  assert.deepEqual(noneBody.results, []);
  assert.equal(noneBody.cover, null);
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
