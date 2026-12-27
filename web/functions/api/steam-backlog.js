// GET /api/steam-backlog?profile=<vanity, SteamID64 or profile URL>
//
// Reads a public Steam profile game list (public games XML; no Steam account or
// API key is used) and looks up real main-story times on HowLongToBeat for the
// first unplayed games. No playtime or length is invented. A private profile,
// a Steam sign-in page, a missing profile or an unreachable source returns an
// honest unavailable answer with no game stats.
//
// Uses no database and stores nothing. Rate limiting is an in-memory bucket.

import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const limiter = createRateLimiter(20);
const STEAM_BASE = 'https://steamcommunity.com';
const HLTB_INIT = 'https://howlongtobeat.com/api/search/site/init';
const HLTB_SEARCH = 'https://howlongtobeat.com/api/search/site';
const MAX_LENGTH_LOOKUPS = 12;
const UPSTREAM_TIMEOUT_MS = 12000;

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
    const value = decodeURIComponent(match[2]).trim();
    if (match[1] === 'profiles') {
      return /^\d{17}$/.test(value) ? { kind: 'id', value } : null;
    }
    return /^[A-Za-z0-9_-]{2,64}$/.test(value) ? { kind: 'vanity', value } : null;
  }
  if (/^\d{17}$/.test(text)) return { kind: 'id', value: text };
  if (/^[A-Za-z0-9_-]{2,64}$/.test(text)) return { kind: 'vanity', value: text };
  return null;
}

export function steamGamesUrl(profile) {
  const path = profile.kind === 'id' ? 'profiles' : 'id';
  return STEAM_BASE + '/' + path + '/' + encodeURIComponent(profile.value) + '/games?tab=all&xml=1';
}

function decodeXml(text) {
  return String(text || '')
    .replace(/<!\[CDATA\[([\s\S]*?)\]\]>/g, '$1')
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, '&')
    .trim();
}

function tagValue(block, tag) {
  const match = new RegExp('<' + tag + '>([\\s\\S]*?)<' + '/' + tag + '>', 'i').exec(block);
  return match ? decodeXml(match[1]) : '';
}

export function parseSteamGamesXml(xml) {
  const text = String(xml || '');
  if (!text.trim()) return { ok: false, reason: 'steam_unavailable' };
  const lower = text.toLowerCase();
  if (lower.includes('<html') || lower.includes('steam community :: sign in') || lower.includes('sign in to steam')) {
    return { ok: false, reason: 'private_or_unavailable' };
  }
  if (lower.includes('<error>') || !lower.includes('<gameslist')) {
    return { ok: false, reason: 'private_or_unavailable' };
  }
  const games = [];
  for (const match of text.matchAll(/<game>([\s\S]*?)<\/game>/gi)) {
    const block = match[1];
    const appid = tagValue(block, 'appID');
    const name = tagValue(block, 'name');
    if (!appid || !name) continue;
    const rawHours = tagValue(block, 'hoursOnRecord').replace(/,/g, '');
    const hours = Number(rawHours);
    games.push({
      appid,
      name: cleanName(name),
      hours: Number.isFinite(hours) && hours > 0 ? Math.round(hours * 100) / 100 : 0,
    });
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
  return { name, mainSeconds, extraSeconds: positiveSeconds(picked.comp_plus) || null, completionistSeconds: positiveSeconds(picked.comp_100) || null };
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

async function fetchHltbToken(fetchImpl) {
  const res = await fetchImpl(HLTB_INIT + '?t=' + Date.now(), {
    headers: { accept: 'application/json', referer: 'https://howlongtobeat.com/', 'user-agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) GameHours/2' },
    signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
  });
  if (!res.ok) return '';
  const data = await res.json().catch(() => null);
  return data && typeof data.token === 'string' ? data.token : '';
}

async function fetchHltbLength(fetchImpl, token, title) {
  if (!token) return null;
  const res = await fetchImpl(HLTB_SEARCH, {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      accept: 'application/json',
      origin: 'https://howlongtobeat.com',
      referer: 'https://howlongtobeat.com/',
      'x-auth-token': token,
      'user-agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) GameHours/2',
    },
    body: JSON.stringify(hltbBody(title)),
    signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
  });
  if (!res.ok) return null;
  const body = await res.json().catch(() => null);
  return parseHltbSearch(body, title);
}

export function buildBacklog(games, lengthsByAppid) {
  const totalGames = games.length;
  const playedGames = games.filter((game) => game.hours > 0).length;
  const unplayed = games.filter((game) => !(game.hours > 0));
  const shortest = [];
  let knownLengthGames = 0;
  let totalSeconds = 0;
  for (const game of unplayed) {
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
    checkedGames: Math.min(unplayed.length, MAX_LENGTH_LOOKUPS),
    knownLengthGames,
    unknownLengthGames: Math.max(0, Math.min(unplayed.length, MAX_LENGTH_LOOKUPS) - knownLengthGames),
    hoursLeft: Math.round((totalSeconds / 3600) * 10) / 10,
    shortest: shortest.slice(0, 5),
    lengthLookupLimited: unplayed.length > MAX_LENGTH_LOOKUPS,
    maxLengthLookups: MAX_LENGTH_LOOKUPS,
  };
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'GET' });
  }
  const limit = limiter.take(clientAddress(request));
  if (!limit.allowed) {
    return json({ error: 'rate_limited', retryAfter: limit.retryAfter }, 429, { 'retry-after': String(limit.retryAfter) });
  }
  let raw = '';
  try {
    raw = String(new URL(request.url).searchParams.get('profile') || '').trim();
  } catch (_) {
    raw = '';
  }
  const profile = normalizeProfileInput(raw);
  if (!profile) return json({ error: 'invalid_profile' }, 400);
  let xmlRes;
  try {
    xmlRes = await fetch(steamGamesUrl(profile), {
      headers: {
        accept: 'text/xml,application/xml,text/html;q=0.8',
        'accept-language': 'en-US,en;q=0.8',
        'user-agent': 'Mozilla/5.0 (Windows NT 10.0; Win64; x64) GameHours/2',
      },
      signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    });
  } catch (_) {
    return json({ error: 'steam_unavailable' }, 502);
  }
  if (!xmlRes.ok) {
    return json({ ok: true, available: false, reason: 'steam_unavailable' });
  }
  let xml = '';
  try {
    xml = await xmlRes.text();
  } catch (_) {
    return json({ error: 'steam_unavailable' }, 502);
  }
  const parsed = parseSteamGamesXml(xml);
  if (!parsed.ok) {
    return json({ ok: true, available: false, reason: parsed.reason });
  }
  const lengthsByAppid = new Map();
  const unplayed = parsed.games.filter((game) => !(game.hours > 0)).slice(0, MAX_LENGTH_LOOKUPS);
  let lengthsAvailable = true;
  if (unplayed.length > 0) {
    const token = await fetchHltbToken(fetch).catch(() => '');
    if (!token) {
      lengthsAvailable = false;
    } else {
      for (let index = 0; index < unplayed.length; index += 4) {
        const batch = unplayed.slice(index, index + 4);
        const found = await Promise.all(batch.map((game) => fetchHltbLength(fetch, token, game.name).catch(() => null)));
        for (let i = 0; i < batch.length; i += 1) {
          if (found[i]) lengthsByAppid.set(batch[i].appid, found[i]);
        }
      }
    }
  }
  const backlog = buildBacklog(parsed.games, lengthsByAppid);
  return json({
    ok: true,
    available: true,
    profile: { name: profile.value, kind: profile.kind },
    librarySource: 'Steam public profile',
    lengthSource: lengthsAvailable ? 'HowLongToBeat' : 'HowLongToBeat (not available right now)',
    lengthsAvailable,
    ...backlog,
  });
}
