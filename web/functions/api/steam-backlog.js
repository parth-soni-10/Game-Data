// GET /api/steam-backlog?profile=<vanity, SteamID64 or profile URL>
//
// Reads a public Steam profile's owned games through Steam's official Web API
// (server-side STEAM_API_KEY, no visitor account or sign-in) and looks up real
// main-story times on HowLongToBeat for up to twelve unplayed games. No
// playtime or length is invented. Private profiles, hidden game details, a
// missing server key, an unknown profile or an unreachable source return an
// honest unavailable answer with no game stats.
//
// Uses no database and stores nothing. Rate limiting is an in-memory bucket.

import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const limiter = createRateLimiter(20);
const STEAM_API = 'https://api.steampowered.com';
const HLTB_INIT = 'https://howlongtobeat.com/api/search/site/init';
const HLTB_SEARCH = 'https://howlongtobeat.com/api/search/site';
const MAX_LENGTH_LOOKUPS = 12;
const UPSTREAM_TIMEOUT_MS = 12000;
const USER_AGENT = 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) GameHours/2';

export function resetSteamBacklogLimits() {
  limiter.reset();
}

function json(data, status = 200, extra = {}) {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      'content-type': 'application/json; charset=utf-8',
      'cache-control': 'no-store',
      'x-content-type-options': 'nosniff',
      ...extra,
    },
  });
}

function cleanName(value) {
  return String(value || '').trim().slice(0, 120);
}

export function normalizeProfileInput(raw) {
  const text = String(raw || '').trim();
  if (!text || text.length > 300) return null;
  if (/^https?:\/\//i.test(text)) {
    let url;
    try {
      url = new URL(text);
    } catch (_) {
      return null;
    }
    const host = url.hostname.toLowerCase();
    if (host !== 'steamcommunity.com' && host !== 'www.steamcommunity.com') return null;
    const match = /^\/(id|profiles)\/([^/]+)\/?$/.exec(url.pathname);
    if (!match) return null;
    let value;
    try {
      value = decodeURIComponent(match[2]).trim();
    } catch (_) {
      return null;
    }
    if (match[1] === 'profiles') {
      return /^\d{17}$/.test(value) ? { kind: 'id', value } : null;
    }
    return /^[A-Za-z0-9_-]{2,64}$/.test(value) ? { kind: 'vanity', value } : null;
  }
  if (/^\d{17}$/.test(text)) return { kind: 'id', value: text };
  if (/^[A-Za-z0-9_-]{2,64}$/.test(text)) return { kind: 'vanity', value: text };
  return null;
}

export function steamResolveVanityUrl(apiKey, vanity) {
  const params = new URLSearchParams({
    key: apiKey,
    vanityurl: vanity,
    format: 'json',
  });
  return `${STEAM_API}/ISteamUser/ResolveVanityURL/v1/?${params}`;
}

export function steamPlayerSummaryUrl(apiKey, steamId) {
  const params = new URLSearchParams({
    key: apiKey,
    steamids: steamId,
    format: 'json',
  });
  return `${STEAM_API}/ISteamUser/GetPlayerSummaries/v2/?${params}`;
}

export function steamOwnedGamesUrl(apiKey, steamId) {
  const params = new URLSearchParams({
    key: apiKey,
    steamid: steamId,
    include_appinfo: '1',
    include_played_free_games: '1',
    format: 'json',
  });
  return `${STEAM_API}/IPlayerService/GetOwnedGames/v1/?${params}`;
}

export function parseResolveVanityResponse(body) {
  let data;
  try {
    data = typeof body === 'string' ? JSON.parse(body) : body;
  } catch (_) {
    return { ok: false, notFound: false };
  }
  const response = data && typeof data === 'object' ? data.response : null;
  if (!response || typeof response !== 'object') return { ok: false, notFound: false };
  const success = Number(response.success);
  const steamId = String(response.steamid || '').trim();
  if (success === 1 && /^\d{17}$/.test(steamId)) return { ok: true, notFound: false, steamId };
  if (success === 42) return { ok: false, notFound: true };
  return { ok: false, notFound: false };
}

export function parsePlayerSummary(body) {
  let data;
  try {
    data = typeof body === 'string' ? JSON.parse(body) : body;
  } catch (_) {
    return null;
  }
  const response = data && typeof data === 'object' ? data.response : null;
  const players = response && Array.isArray(response.players) ? response.players : [];
  const player = players.find((row) => row && typeof row === 'object');
  if (!player) return null;
  return {
    name: cleanName(player.personaname),
    visibility: Number(player.communityvisibilitystate) || 0,
  };
}

export function parseOwnedGames(body) {
  let data;
  try {
    data = typeof body === 'string' ? JSON.parse(body) : body;
  } catch (_) {
    return null;
  }
  const response = data && typeof data === 'object' ? data.response : null;
  if (!response || typeof response !== 'object') return null;
  if (!Array.isArray(response.games)) {
    if (Number(response.game_count) === 0) return { ok: true, games: [] };
    if (Object.keys(response).length === 0) return { ok: false, hidden: true };
    return null;
  }
  const games = [];
  const seen = new Set();
  for (const row of response.games) {
    if (!row || typeof row !== 'object') continue;
    const appid = String(row.appid ?? '').trim();
    const name = cleanName(row.name);
    if (!/^\d+$/.test(appid) || !name || seen.has(appid)) continue;
    seen.add(appid);
    const minutes = Number(row.playtime_forever);
    const hours = Number.isFinite(minutes) && minutes > 0 ? Math.round((minutes / 60) * 100) / 100 : 0;
    games.push({ appid, name, hours });
  }
  return { ok: true, games };
}

function normalizedName(text) {
  return String(text || '').toLowerCase().replace(/[^a-z0-9]+/g, ' ').trim();
}

function positiveSeconds(value) {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? Math.round(n) : 0;
}

export function parseHltbSearch(body, query) {
  let data;
  try {
    data = typeof body === 'string' ? JSON.parse(body) : body;
  } catch (_) {
    return null;
  }
  const rows = data && Array.isArray(data.data) ? data.data : [];
  if (rows.length === 0) return null;
  const wanted = normalizedName(query);
  const picked = rows.find((row) => normalizedName(row && row.game_name) === wanted) || rows[0];
  if (!picked) return null;
  const mainSeconds = positiveSeconds(picked.comp_main);
  if (mainSeconds <= 0) return null;
  const name = cleanName(picked.game_name);
  if (!name) return null;
  return {
    name,
    mainSeconds,
    extraSeconds: positiveSeconds(picked.comp_plus) || null,
    completionistSeconds: positiveSeconds(picked.comp_100) || null,
  };
}

function hltbBody(query) {
  const terms = String(query || '').split(/\s+/).filter(Boolean);
  return {
    searchType: 'games',
    searchTerms: terms,
    searchPage: 1,
    size: 5,
    searchOptions: {
      games: {
        userId: 0,
        platform: '',
        sortCategory: 'popular',
        rangeCategory: 'main',
        rangeTime: { min: 0, max: 0 },
        gameplay: { perspective: '', flow: '', genre: '' },
        year: { mode: 'include', values: [] },
        modifier: '',
      },
      users: { sortCategory: 'postcount' },
      lists: { sortCategory: 'follows' },
      filter: '',
      sort: 0,
      randomizer: 0,
    },
    useCache: true,
  };
}

async function fetchSteamJson(fetchImpl, url) {
  let res;
  try {
    res = await fetchImpl(url, {
      headers: { accept: 'application/json', 'user-agent': USER_AGENT },
      signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    });
  } catch (_) {
    return null;
  }
  if (!res || !res.ok) return null;
  return res.json().catch(() => null);
}

async function fetchHltbToken(fetchImpl) {
  try {
    const res = await fetchImpl(HLTB_INIT + '?t=' + Date.now(), {
      headers: {
        accept: 'application/json',
        referer: 'https://howlongtobeat.com/',
        'user-agent': USER_AGENT,
      },
      signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    });
    if (!res || !res.ok) return '';
    const data = await res.json().catch(() => null);
    return data && typeof data.token === 'string' ? data.token : '';
  } catch (_) {
    return '';
  }
}

async function fetchHltbLength(fetchImpl, token, title) {
  if (!token) return null;
  try {
    const res = await fetchImpl(HLTB_SEARCH, {
      method: 'POST',
      headers: {
        'content-type': 'application/json',
        accept: 'application/json',
        origin: 'https://howlongtobeat.com',
        referer: 'https://howlongtobeat.com/',
        'x-auth-token': token,
        'user-agent': USER_AGENT,
      },
      body: JSON.stringify(hltbBody(title)),
      signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    });
    if (!res || !res.ok) return null;
    const body = await res.json().catch(() => null);
    return parseHltbSearch(body, title);
  } catch (_) {
    return null;
  }
}

export function buildBacklog(games, lengthsByAppid) {
  const library = Array.isArray(games) ? games : [];
  const totalGames = library.length;
  const playedGames = library.filter((game) => game.hours > 0).length;
  const unplayed = library
    .filter((game) => !(game.hours > 0))
    .sort((a, b) => a.name.localeCompare(b.name) || a.appid.localeCompare(b.appid));
  const checked = unplayed.slice(0, MAX_LENGTH_LOOKUPS);
  const shortest = [];
  let knownLengthGames = 0;
  let totalSeconds = 0;
  for (const game of checked) {
    const length = lengthsByAppid && lengthsByAppid.get(game.appid);
    if (!length || !(length.mainSeconds > 0)) continue;
    knownLengthGames += 1;
    totalSeconds += length.mainSeconds;
    shortest.push({
      appid: game.appid,
      name: game.name,
      mainSeconds: length.mainSeconds,
      mainHours: Math.round((length.mainSeconds / 3600) * 10) / 10,
    });
  }
  shortest.sort((a, b) => a.mainSeconds - b.mainSeconds || a.name.localeCompare(b.name));
  return {
    totalGames,
    playedGames,
    unplayedGames: unplayed.length,
    checkedGames: checked.length,
    knownLengthGames,
    unknownLengthGames: checked.length - knownLengthGames,
    hoursLeft: Math.round((totalSeconds / 3600) * 10) / 10,
    shortest: shortest.slice(0, 5),
    lengthLookupLimited: unplayed.length > MAX_LENGTH_LOOKUPS,
    maxLengthLookups: MAX_LENGTH_LOOKUPS,
  };
}

export async function onRequest(context) {
  const { request, env } = context;
  const method = String(request && request.method ? request.method : 'GET').toUpperCase();
  if (method !== 'GET' && method !== 'HEAD') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'GET, HEAD' });
  }
  const limit = limiter.take(clientAddress(request));
  if (!limit.allowed) {
    return json({ error: 'rate_limited', retryAfter: limit.retryAfter }, 429, {
      'retry-after': String(limit.retryAfter),
    });
  }
  let raw = '';
  try {
    raw = String(new URL(request.url).searchParams.get('profile') || '').trim();
  } catch (_) {
    raw = '';
  }
  const profile = normalizeProfileInput(raw);
  if (!profile) return json({ error: 'invalid_profile' }, 400);

  const apiKey = String((env && env.STEAM_API_KEY) || '').trim();
  if (!apiKey) return json({ ok: true, available: false, reason: 'steam_api_key_missing' });

  const fetchImpl = globalThis.fetch;
  let steamId = '';
  if (profile.kind === 'id') {
    steamId = profile.value;
  } else {
    const resolvedBody = await fetchSteamJson(fetchImpl, steamResolveVanityUrl(apiKey, profile.value));
    if (resolvedBody === null) return json({ error: 'steam_unavailable' }, 502);
    const resolved = parseResolveVanityResponse(resolvedBody);
    if (resolved.notFound) return json({ ok: true, available: false, reason: 'not_found' });
    if (!resolved.ok) return json({ error: 'steam_unavailable' }, 502);
    steamId = resolved.steamId;
  }

  const summaryBody = await fetchSteamJson(fetchImpl, steamPlayerSummaryUrl(apiKey, steamId));
  if (summaryBody === null) return json({ error: 'steam_unavailable' }, 502);
  const summary = parsePlayerSummary(summaryBody);
  if (!summary) return json({ ok: true, available: false, reason: 'not_found' });
  if (summary.visibility !== 3) {
    return json({ ok: true, available: false, reason: 'private_profile' });
  }

  const ownedBody = await fetchSteamJson(fetchImpl, steamOwnedGamesUrl(apiKey, steamId));
  if (ownedBody === null) return json({ error: 'steam_unavailable' }, 502);
  const owned = parseOwnedGames(ownedBody);
  if (!owned) return json({ error: 'steam_unavailable' }, 502);
  if (!owned.ok) return json({ ok: true, available: false, reason: 'game_details_private' });

  const lengthsByAppid = new Map();
  const unplayed = owned.games
    .filter((game) => !(game.hours > 0))
    .sort((a, b) => a.name.localeCompare(b.name) || a.appid.localeCompare(b.appid))
    .slice(0, MAX_LENGTH_LOOKUPS);
  let lengthsAvailable = true;
  if (unplayed.length > 0) {
    const token = await fetchHltbToken(fetchImpl);
    if (!token) {
      lengthsAvailable = false;
    } else {
      for (let index = 0; index < unplayed.length; index += 4) {
        const batch = unplayed.slice(index, index + 4);
        const found = await Promise.all(
          batch.map((game) => fetchHltbLength(fetchImpl, token, game.name)),
        );
        for (let i = 0; i < batch.length; i += 1) {
          if (found[i]) lengthsByAppid.set(batch[i].appid, found[i]);
        }
      }
    }
  }

  const backlog = buildBacklog(owned.games, lengthsByAppid);
  const body = JSON.stringify({
    ok: true,
    available: true,
    profile: {
      name: summary.name || profile.value,
      steamId,
      kind: profile.kind,
    },
    librarySource: 'Steam Web API',
    lengthSource: lengthsAvailable ? 'HowLongToBeat' : 'HowLongToBeat (not available right now)',
    lengthsAvailable,
    ...backlog,
  });
  if (method === 'HEAD') {
    return new Response(null, {
      status: 200,
      headers: {
        'content-type': 'application/json; charset=utf-8',
        'cache-control': 'no-store',
        'x-content-type-options': 'nosniff',
      },
    });
  }
  return new Response(body, {
    status: 200,
    headers: {
      'content-type': 'application/json; charset=utf-8',
      'cache-control': 'no-store',
      'x-content-type-options': 'nosniff',
    },
  });
}
