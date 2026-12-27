// POST /api/posters   body: { "keyHash": "<64 hex>", "name": "Game name or folder name" }
//
// Searches IGDB on the server and returns poster and hero-art matches. The
// Twitch Client ID and Client Secret live only in Cloudflare Pages environment
// variables. They never go to the browser, the desktop app, logs or JSON.
// When the Twitch keys are not set, it uses Steam's public store search and
// Steam CDN art, which needs no key and no account.
//
// The caller must own an existing Game Hours profile. Only the key hash is
// sent, the same hash the laptop upload already uses.

const SCHEMA = 'gamehours';
const TWITCH_TOKEN_URL = 'https://id.twitch.tv/oauth2/token';
const IGDB_GAMES_URL = 'https://api.igdb.com/v4/games';
const STEAM_SEARCH_URL = 'https://store.steampowered.com/api/storesearch/';
const STEAM_CDN = 'https://cdn.cloudflare.steamstatic.com/steam/apps';
const MAX_QUERY = 120;
const POSTER_WINDOW_MS = 60 * 1000;
const MAX_POSTER_REQUESTS_PER_IP = 30;
const MAX_POSTER_REQUESTS_PER_KEY = 60;
const POSTER_CACHE_MS = 5 * 60 * 1000;
const MAX_POSTER_CACHE = 200;
const UPSTREAM_TIMEOUT_MS = 8000;
const posterLimits = new Map();
const posterCache = new Map();

// Same words the desktop app drops from a title before matching cover art.
const NOISE = new Set([
  'repack', 'repacks', 'fitgirl', 'dodi', 'codex', 'plaza', 'skidrow',
  'empress', 'razor1911', 'reloaded', 'prophet', 'cpy', 'goldberg', 'steamemu',
  'onlinefix', 'crack', 'cracked', 'elamigos', 'tenoke', 'masquerade', 'hoodlum',
  'rune', 'goggames', 'multi', 'uncut',
]);
const EDITION = new Set([
  'definitive', 'deluxe', 'ultimate', 'complete', 'gold', 'premium', 'standard',
  'enhanced', 'remastered', 'goty', 'game', 'of', 'the', 'year', 'collection',
  'bundle', 'directors', 'cut', 'special', 'edition', 'latest', 'proper', 'rip',
]);
const POSTER_MATCH_VERSION = 'v2';

// A server-side token cache. Cloudflare may reuse one isolate for several
// requests, so the app token is not fetched for every search.
let tokenCache = { value: '', expiresAt: 0, clientId: '' };

// Tests call this between cases; each isolate keeps its own counters.
export function resetPosterLimits() {
  posterLimits.clear();
}

export function resetPosterCache() {
  posterCache.clear();
}

function clientAddress(request) {
  const headers = request && request.headers;
  if (!headers || typeof headers.get !== 'function') return 'unknown';
  const raw = headers.get('cf-connecting-ip') || headers.get('x-forwarded-for') || '';
  return String(raw).split(',')[0].trim().slice(0, 80) || 'unknown';
}

function takeRateLimit(key, max, windowMs) {
  const now = Date.now();
  const cutoff = now - windowMs;
  const hits = (posterLimits.get(key) || []).filter((time) => time > cutoff);
  if (hits.length >= max) {
    const retryAfter = Math.max(1, Math.ceil((hits[0] + windowMs - now) / 1000));
    posterLimits.set(key, hits);
    return { allowed: false, retryAfter };
  }
  hits.push(now);
  posterLimits.set(key, hits);
  if (posterLimits.size > 500) {
    for (const [bucket, times] of posterLimits) {
      if (!times.some((time) => time > cutoff)) posterLimits.delete(bucket);
    }
  }
  return { allowed: true, retryAfter: 0 };
}

function cachedResults(cacheKey) {
  const hit = posterCache.get(cacheKey);
  if (!hit) return null;
  if (hit.expiresAt <= Date.now()) {
    posterCache.delete(cacheKey);
    return null;
  }
  return { results: hit.results, matchedQuery: hit.matchedQuery || '' };
}

function storeResults(cacheKey, results, matchedQuery = '') {
  if (posterCache.size >= MAX_POSTER_CACHE && !posterCache.has(cacheKey)) {
    const now = Date.now();
    for (const [key, entry] of posterCache) {
      if (entry.expiresAt <= now) posterCache.delete(key);
    }
    if (posterCache.size >= MAX_POSTER_CACHE) {
      const oldest = posterCache.keys().next().value;
      if (oldest !== undefined) posterCache.delete(oldest);
    }
  }
  posterCache.set(cacheKey, {
    results,
    matchedQuery: matchedQuery || '',
    expiresAt: Date.now() + POSTER_CACHE_MS,
  });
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

function rest(env, path, init = {}, fetchImpl = fetch) {
  const base = String(env.SUPABASE_URL || '').replace(/\/+$/, '');
  return fetchImpl(`${base}/rest/v1/${path}`, {
    ...init,
    signal: init.signal || AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    headers: {
      apikey: env.SUPABASE_SERVICE_KEY,
      authorization: `Bearer ${env.SUPABASE_SERVICE_KEY}`,
      accept: 'application/json',
      'accept-profile': SCHEMA,
      ...(init.headers || {}),
    },
  });
}

// Turn folder names, .exe names and repack folder names into a game title.
// Numbers that belong to a title stay ("FIFA 23", "Left 4 Dead 2").
export function cleanGameName(raw) {
  let text = String(raw || '').trim();
  if (!text) return '';
  const parts = text.split(/[\\/]/).filter(Boolean);
  text = parts.pop() || '';
  text = text.replace(/\.(exe|lnk|url|app)$/i, '');
  // Use the folder name when the exe is just the same title without spaces.
  // C:\Games\Elden Ring\eldenring.exe becomes "Elden Ring".
  const parent = parts.pop() || '';
  const compact = (value) => value.replace(/[^a-z0-9]/gi, '').toLowerCase();
  if (parent && compact(text) && compact(text) === compact(parent)) text = parent;
  text = text.replace(/[\[\(\{【][^\]\)\}】]*[\]\)\}】]/g, ' ');
  text = text.replace(/[™®©]/g, ' ');
  // Underscores separate words. Dots stay for now so "v1.2" is removed whole.
  text = text.replace(/_+/g, ' ');
  text = text.replace(/\b(?:v\d+(?:\.\d+)*|\d+(?:\.\d+){1,3}[a-z]?|build\s*\d+|update\s*\d+)\b/gi, ' ');
  text = text.replace(/\.+/g, ' ');
  text = text.replace(/\b(?:fitgirl|dodi|repacks?|codex|plaza|skidrow|empress|razor1911|reloaded|prophet|cpy|goldberg|steamemu|onlinefix|elamigos|tenoke|masquerade|hoodlum|rune|goggames|uncut|cracked|crack|pre[- ]?installed|multi\d*|windows|win64|pc|rip)\b/gi, ' ');
  text = text.replace(/([a-z0-9])([A-Z])/g, '$1 $2');
  text = text.replace(/[-–—]+/g, ' ');
  text = text.replace(/\s+/g, ' ').trim();
  return text.slice(0, MAX_QUERY);
}

function cleanSearchForIgdb(text) {
  // The body is Apicalypse. Quotes and separators cannot leave the search.
  return String(text || '').replace(/["\\;\r\n\t*]/g, ' ').replace(/\s+/g, ' ').trim().slice(0, MAX_QUERY);
}

function imageUrl(imageId, size) {
  const id = String(imageId || '').trim();
  if (!/^[a-z0-9]+$/i.test(id)) return '';
  return `https://images.igdb.com/igdb/image/upload/${size}/${id}.jpg`;
}

export async function getToken(env, fetchImpl = fetch, nowMs = Date.now()) {
  const clientId = String(env.TWITCH_CLIENT_ID || '').trim();
  const clientSecret = String(env.TWITCH_CLIENT_SECRET || '').trim();
  if (!clientId || !clientSecret) throw new Error('missing_credentials');
  if (tokenCache.value && tokenCache.clientId === clientId && tokenCache.expiresAt > nowMs + 60000) {
    return tokenCache.value;
  }
  const url = new URL(TWITCH_TOKEN_URL);
  url.searchParams.set('client_id', clientId);
  url.searchParams.set('client_secret', clientSecret);
  url.searchParams.set('grant_type', 'client_credentials');
  const res = await fetchImpl(url.toString(), {
    method: 'POST',
    signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
  });
  if (!res.ok) throw new Error('token_unavailable');
  const data = await res.json();
  const token = typeof data.access_token === 'string' ? data.access_token : '';
  const expires = Number(data.expires_in);
  if (!token) throw new Error('token_unavailable');
  tokenCache = {
    value: token,
    clientId,
    expiresAt: nowMs + (Number.isFinite(expires) && expires > 0 ? expires * 1000 : 3600000),
  };
  return token;
}

export function resetTokenCache() {
  tokenCache = { value: '', expiresAt: 0, clientId: '' };
}

export function parseIgdbResults(rows) {
  if (!Array.isArray(rows)) return [];
  const out = [];
  for (const row of rows) {
    if (!row || typeof row !== 'object') continue;
    const name = String(row.name || '').trim();
    const igdbId = Number(row.id);
    if (!name || !Number.isFinite(igdbId)) continue;
    const posterUrl = imageUrl(row.cover && row.cover.image_id, 't_cover_big_2x');
    const artworks = Array.isArray(row.artworks) ? row.artworks : [];
    let artworkUrl = '';
    for (const art of artworks) {
      const url = imageUrl(art && art.image_id, 't_1080p');
      if (url) { artworkUrl = url; break; }
    }
    const platforms = (Array.isArray(row.platforms) ? row.platforms : [])
      .map((p) => String((p && (p.abbreviation || p.name)) || '').trim())
      .filter(Boolean)
      .slice(0, 4);
    const released = Number(row.first_release_date);
    const year = Number.isFinite(released) && released > 0 ? new Date(released * 1000).getUTCFullYear() : null;
    const summary = typeof row.summary === 'string' ? row.summary.trim().slice(0, 2000) : '';
    const rawRating = Number(row.rating);
    const rating = Number.isFinite(rawRating) && rawRating >= 0 && rawRating <= 100
      ? Math.round(rawRating * 10) / 10
      : null;
    const genres = (Array.isArray(row.genres) ? row.genres : [])
      .map((genre) => String((genre && genre.name) || '').trim())
      .filter(Boolean)
      .slice(0, 8);
    out.push({
      igdbId,
      name,
      year,
      platforms,
      posterUrl,
      artworkUrl,
      summary,
      rating,
      genres,
      firstReleaseDate: Number.isFinite(released) && released > 0 ? Math.round(released) : null,
    });
  }
  return out;
}

export async function searchIgdb(env, rawName, fetchImpl = fetch, nowMs = Date.now()) {
  const query = cleanSearchForIgdb(cleanGameName(rawName) || rawName);
  if (!query) return [];
  const token = await getToken(env, fetchImpl, nowMs);
  const body = [
    `search "${query}";`,
    'fields name,summary,rating,genres.name,first_release_date,cover.image_id,artworks.image_id,platforms.abbreviation,platforms.name;',
    'limit 8;',
  ].join('\n');
  const res = await fetchImpl(IGDB_GAMES_URL, {
    method: 'POST',
    signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    headers: {
      'Client-ID': String(env.TWITCH_CLIENT_ID || '').trim(),
      Authorization: `Bearer ${token}`,
      Accept: 'application/json',
      'Content-Type': 'text/plain',
    },
    body,
  });
  if (!res.ok) throw new Error('igdb_unavailable');
  return parseIgdbResults(await res.json());
}

export function parseSteamResults(items) {
  if (!Array.isArray(items)) return [];
  const out = [];
  for (const item of items) {
    if (!item || typeof item !== 'object') continue;
    const name = String(item.name || '').trim();
    const steamId = Number(item.id);
    if (!name || !Number.isFinite(steamId) || steamId <= 0) continue;
    const platforms = [];
    const raw = item.platforms || {};
    if (raw.windows) platforms.push('PC');
    if (raw.mac) platforms.push('macOS');
    if (raw.linux) platforms.push('Linux');
    out.push({
      igdbId: steamId,
      name,
      year: null,
      platforms,
      posterUrl: `${STEAM_CDN}/${steamId}/library_600x900.jpg`,
      artworkUrl: `${STEAM_CDN}/${steamId}/library_hero.jpg`,
      summary: '',
      rating: null,
      genres: [],
      firstReleaseDate: null,
    });
  }
  return out;
}

async function steamArtworkUrl(steamId, fetchImpl = fetch) {
  const hero = `${STEAM_CDN}/${steamId}/library_hero.jpg`;
  try {
    const res = await fetchImpl(hero, {
      method: 'HEAD',
      signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    });
    if (res && res.ok) return hero;
  } catch (_) {
    // Fall back to the smaller header art below.
  }
  return `${STEAM_CDN}/${steamId}/header.jpg`;
}

export async function searchSteam(rawName, fetchImpl = fetch) {
  const query = cleanGameName(rawName);
  if (!query) return [];
  const url = new URL(STEAM_SEARCH_URL);
  url.searchParams.set('term', query);
  url.searchParams.set('cc', 'us');
  url.searchParams.set('l', 'en');
  let rows;
  try {
    const res = await fetchImpl(url.toString(), {
      headers: { accept: 'application/json' },
      signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    });
    if (!res.ok) return [];
    const data = await res.json();
    rows = parseSteamResults(data && data.items);
  } catch (_) {
    return [];
  }
  if (rows.length === 0) return [];
  const artworks = await Promise.all(rows.map((row) => steamArtworkUrl(row.igdbId, fetchImpl)));
  rows.forEach((row, index) => {
    row.artworkUrl = artworks[index];
  });
  return rows;
}

function hasTwitchKeys(env) {
  return Boolean(
    String(env.TWITCH_CLIENT_ID || '').trim() && String(env.TWITCH_CLIENT_SECRET || '').trim(),
  );
}

function isVersionWord(word) {
  const body = word.startsWith('v') ? word.slice(1) : word;
  return /[0-9]/.test(body) && /^[0-9._-]+$/.test(body) && body.includes('.');
}

// The same normalisation as src/covers.rs: lowercase, drop punctuation,
// repack markers and version strings, and drop a leading "the".
function normalizeTitle(value) {
  const text = String(value || '').replace(/\bv?\d+(?:[._]\d+)+\b|\bv\d+\b/gi, ' ');
  const words = [];
  let current = '';
  for (const ch of text) {
    if (ch === '™' || ch === '®' || ch === '©' || ch === "'" || ch === '’') continue;
    if (/[\p{L}\p{N}+#]/u.test(ch)) {
      current += ch.toLowerCase();
    } else if (current) {
      words.push(current);
      current = '';
    }
  }
  if (current) words.push(current);
  const cleaned = words
    .filter((word) => !NOISE.has(word) && !isVersionWord(word))
    .join(' ');
  return cleaned.startsWith('the ') ? cleaned.slice(4) : cleaned;
}

// Remove trailing edition words so "Elden Ring Deluxe Edition" and
// "Elden Ring" compare equal. This mirrors strip_edition in src/covers.rs.
function stripEdition(normalized) {
  const words = normalized.split(' ').filter(Boolean);
  while (words.length > 0 && EDITION.has(words[words.length - 1])) words.pop();
  return words.join(' ');
}

// Search names in order: the cleaned title first, then shorter forms when a
// folder name ends in an edition, version or repack word such as "Latest".
export function coverQueryNames(rawName) {
  const cleaned = cleanGameName(rawName);
  if (!cleaned) return [];
  const out = [cleaned];
  let base = cleaned;
  for (let step = 0; step < 8; step += 1) {
    let next = base
      .replace(/\s+(?:latest(?:\s+(?:version|edition))?|new\s+version|final\s+version|full\s+version|latest\s+update)$/i, '')
      .trim();
    if (next === base) {
      const words = base.split(/\s+/);
      if (words.length > 1 && EDITION.has(words[words.length - 1].toLowerCase())) {
        next = words.slice(0, -1).join(' ').trim();
      }
    }
    if (!next || next === base) break;
    if (!out.some((name) => name.toLowerCase() === next.toLowerCase())) out.push(next);
    base = next;
  }
  return out;
}

function safeCoverUrl(value) {
  return typeof value === 'string' && /^https:\/\//i.test(value.trim()) ? value.trim() : '';
}

// Pick the same title after edition, version, punctuation and case are
// removed. A sequel or DLC near-miss gets no cover. When several rows tie,
// the first row wins, like pick_match in src/covers.rs.
function pickCoverMatch(rows, query) {
  const wanted = normalizeTitle(query);
  if (!wanted || !Array.isArray(rows)) return null;
  const short = stripEdition(wanted);
  let best = null;
  let bestScore = 0;
  for (const row of rows) {
    if (!row || typeof row !== 'object' || !safeCoverUrl(row.posterUrl)) continue;
    const candidate = normalizeTitle(row.name);
    if (!candidate) continue;
    let score = 0;
    if (candidate === wanted) score = 2;
    else if (short && stripEdition(candidate) === short) score = 1;
    if (score > bestScore) {
      best = row;
      bestScore = score;
    }
  }
  if (!best) return null;
  const posterUrl = safeCoverUrl(best.posterUrl);
  const artworkUrl = safeCoverUrl(best.artworkUrl) || posterUrl;
  const igdbId = Number(best.igdbId);
  return {
    name: String(best.name || ''),
    posterUrl,
    artworkUrl,
    igdbId: Number.isFinite(igdbId) && igdbId > 0 ? igdbId : null,
  };
}

async function searchProviderCovers(env, provider, rawName, fetchImpl = fetch) {
  const cleaned = cleanGameName(rawName);
  if (!cleaned) return { query: '', matchedQuery: '', results: [], cover: null, cached: false };
  const cacheKey = `${provider}\u001f${POSTER_MATCH_VERSION}\u001f${cleaned.toLowerCase()}`;
  const cached = cachedResults(cacheKey);
  if (cached) {
    return {
      query: cleaned,
      matchedQuery: cached.matchedQuery || cleaned,
      results: cached.results,
      cover: pickCoverMatch(cached.results, cached.matchedQuery || cleaned),
      cached: true,
    };
  }
  let fallback = null;
  let chosen = null;
  for (const queryName of coverQueryNames(cleaned)) {
    const rows = provider === 'igdb'
      ? await searchIgdb(env, queryName, fetchImpl)
      : await searchSteam(queryName, fetchImpl);
    if (!rows.length) continue;
    const cover = pickCoverMatch(rows, queryName);
    if (cover) {
      chosen = { results: rows, matchedQuery: queryName, cover };
      break;
    }
    if (!fallback) fallback = { results: rows, matchedQuery: queryName, cover: null };
  }
  const picked = chosen || fallback || { results: [], matchedQuery: cleaned, cover: null };
  storeResults(cacheKey, picked.results, picked.matchedQuery);
  return {
    query: cleaned,
    matchedQuery: picked.matchedQuery,
    results: picked.results,
    cover: picked.cover,
    cached: false,
  };
}

// Server-side cover lookup used by the summary at fetch time. IGDB is tried
// first when Twitch keys are set, then Steam. A missing match returns null so
// the dashboard can show its plain placeholder.
export async function findCover(rawName, env, fetchImpl = fetch) {
  const providers = hasTwitchKeys(env) ? ['igdb', 'steam'] : ['steam'];
  for (const provider of providers) {
    try {
      const found = await searchProviderCovers(env, provider, rawName, fetchImpl);
      if (found.cover) {
        return {
          ...found.cover,
          matchedQuery: found.matchedQuery,
          provider,
        };
      }
    } catch (_) {
      // Try the next provider; a cover failure never breaks the dashboard.
    }
  }
  return null;
}

async function profileExists(env, keyHash, fetchImpl = fetch) {
  const res = await rest(env, `profiles?select=id&key_hash=eq.${encodeURIComponent(keyHash)}&limit=1`, {}, fetchImpl);
  if (!res.ok) throw new Error('db_unavailable');
  const rows = await res.json();
  return Array.isArray(rows) && rows.length > 0;
}

export async function handlePosterRequest(request, env, fetchImpl = fetch) {
  if (request.method !== 'POST') return json({ error: 'method_not_allowed' }, 405, { allow: 'POST' });
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) return json({ error: 'unavailable' }, 503);

  let body;
  try {
    body = await request.json();
  } catch (_) {
    return json({ error: 'bad_request' }, 400);
  }
  const keyHash = typeof body.keyHash === 'string' ? body.keyHash.trim().toLowerCase() : '';
  if (!/^[0-9a-f]{64}$/.test(keyHash)) return json({ error: 'invalid_key' }, 401);
  const rawName = typeof body.name === 'string' ? body.name : '';
  const cleaned = cleanGameName(rawName);
  if (!cleaned) return json({ error: 'name_required' }, 400);

  for (const [key, max] of [
    [`ip:${clientAddress(request)}`, MAX_POSTER_REQUESTS_PER_IP],
    [`key:${keyHash}`, MAX_POSTER_REQUESTS_PER_KEY],
  ]) {
    const limit = takeRateLimit(key, max, POSTER_WINDOW_MS);
    if (!limit.allowed) {
      return json({ error: 'rate_limited' }, 429, {
        'retry-after': String(limit.retryAfter),
      });
    }
  }

  try {
    if (!(await profileExists(env, keyHash, fetchImpl))) return json({ error: 'invalid_key' }, 401);
    const provider = hasTwitchKeys(env) ? 'igdb' : 'steam';
    const found = await searchProviderCovers(env, provider, rawName, fetchImpl);
    const payload = {
      query: found.query,
      matchedQuery: found.matchedQuery,
      provider,
      results: found.results,
      cover: found.cover || null,
    };
    if (found.cached) payload.cached = true;
    return json(payload);
  } catch (err) {
    if (String(err && err.message) === 'missing_credentials') {
      return json({ error: 'posters_not_configured' }, 503);
    }
    return json({ error: 'posters_unavailable' }, 502);
  }
}

export async function onRequest(context) {
  return handlePosterRequest(context.request, context.env);
}

export async function onRequestPost(context) {
  return handlePosterRequest(context.request, context.env);
}
