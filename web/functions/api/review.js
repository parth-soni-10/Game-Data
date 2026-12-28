// POST /api/review
// body: { "key": "<key>" | "keyHash": "<64 hex>",
//         "action": "list" | "save" | "delete",
//         "review": { "game", "halfStars", "verdict", "notes", "spoiler" } }
//
// Shared game notes and reviews written from the signed-in web dashboard.
// Every action is scoped to the profile found by the key hash; the raw key is
// never stored, logged or returned. A review belongs to one game per profile
// and can mark its notes as a spoiler so the public profile blurs them until
// the reader reveals them. The public profile only reads rows for opted-in
// public profiles and hides them when library visibility is off.
//
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY. Needs web/supabase/reviews.sql.

import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const SCHEMA = 'gamehours';
const MAX_GAME = 200;
const MAX_VERDICT = 120;
const MAX_NOTES = 2000;
const KEY_HASH_RE = /^[0-9a-f]{64}$/;
const reviewLimiter = createRateLimiter(90);

export function resetReviewLimits() {
  reviewLimiter.reset();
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

function rest(env, path, init = {}) {
  const base = String(env.SUPABASE_URL || '').replace(/\/+$/, '');
  return fetch(`${base}/rest/v1/${path}`, {
    ...init,
    signal: init.signal || AbortSignal.timeout(8000),
    headers: {
      apikey: env.SUPABASE_SERVICE_KEY,
      authorization: `Bearer ${env.SUPABASE_SERVICE_KEY}`,
      accept: 'application/json',
      'accept-profile': SCHEMA,
      'content-profile': SCHEMA,
      ...(init.headers || {}),
    },
  });
}

export function normalizeGameKey(value) {
  return String(value || '').normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
}

function normalizeKey(value) {
  return normalizeGameKey(value);
}

async function hashKey(key) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key));
  let hex = '';
  for (const byte of new Uint8Array(digest)) hex += byte.toString(16).padStart(2, '0');
  return hex;
}

function cleanText(value, max, multiline = false) {
  if (typeof value !== 'string') return '';
  let out = '';
  for (const ch of value) {
    const code = ch.codePointAt(0);
    if (code === 13) continue;
    if (code < 32 || code === 127) {
      if (multiline && code === 10) out += ch;
      continue;
    }
    out += ch;
  }
  return out.trim().slice(0, max);
}

function cleanGameName(value) {
  return cleanText(value, MAX_GAME).replace(/\s+/g, ' ');
}

function cleanHalfStars(value) {
  const n = Number(value);
  return Number.isFinite(n) ? Math.max(0, Math.min(10, Math.round(n))) : 0;
}

export function validateReviewInput(input) {
  if (!input || typeof input !== 'object' || Array.isArray(input)) return null;
  const game = cleanGameName(input.game);
  if (!game) return null;
  const rawStars = input.halfStars === undefined ? 0 : Number(input.halfStars);
  if (!Number.isFinite(rawStars) || rawStars < 0 || rawStars > 10) return null;
  const halfStars = Math.round(rawStars);
  const verdict = cleanText(input.verdict, MAX_VERDICT).replace(/\s+/g, ' ');
  const notes = cleanText(input.notes, MAX_NOTES, true);
  if (input.spoiler !== undefined && typeof input.spoiler !== 'boolean') return null;
  const spoiler = input.spoiler === true;
  if (halfStars <= 0 && !verdict && !notes) return null;
  return { game, gameKey: normalizeGameKey(game), halfStars, verdict, notes, spoiler };
}

export function cleanReviewRow(row) {
  if (!row || typeof row !== 'object') return null;
  const game = cleanGameName(row.game_name ?? row.gameName ?? row.game);
  const gameKey = normalizeGameKey(row.game_key ?? row.gameKey ?? game);
  const halfStars = cleanHalfStars(row.half_stars ?? row.halfStars);
  const verdict = cleanText(row.verdict, MAX_VERDICT).replace(/\s+/g, ' ');
  const notes = cleanText(row.notes, MAX_NOTES, true);
  if (!game || !gameKey || (halfStars <= 0 && !verdict && !notes)) return null;
  const rawDate = String(row.updated_at ?? row.updatedAt ?? '').trim();
  const parsed = Date.parse(rawDate);
  const updatedAt = Number.isFinite(parsed) ? new Date(parsed).toISOString() : '';
  return {
    game,
    gameKey,
    halfStars,
    verdict,
    notes,
    spoiler: row.spoiler === true,
    updatedAt,
  };
}

async function findProfile(env, keyHash) {
  const res = await rest(env, `profiles?select=id&key_hash=eq.${encodeURIComponent(keyHash)}&limit=1`);
  if (!res.ok) throw new Error(`supabase ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new Error('supabase shape');
  return rows[0] || null;
}

async function listReviews(env, profileId) {
  const res = await rest(
    env,
    `shared_reviews?select=game_key,game_name,half_stars,verdict,notes,spoiler,updated_at&profile_id=eq.${encodeURIComponent(profileId)}&order=updated_at.desc&limit=100`,
  );
  if (!res.ok) return null;
  const rows = await res.json();
  if (!Array.isArray(rows)) return null;
  return rows.map(cleanReviewRow).filter(Boolean);
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'POST') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'POST' });
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }
  const limit = reviewLimiter.take(clientAddress(request));
  if (!limit.allowed) {
    return json({ error: 'rate_limited' }, 429, { 'retry-after': String(limit.retryAfter) });
  }
  let body;
  try {
    body = await request.json();
  } catch {
    return json({ error: 'bad_request' }, 400);
  }
  if (!body || typeof body !== 'object' || Array.isArray(body)) {
    return json({ error: 'bad_request' }, 400);
  }
  let keyHash = '';
  if (typeof body.key === 'string' && body.key.trim()) {
    const key = body.key.normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
    if (!key || key.length > 200) return json({ error: 'invalid_key' }, 401);
    keyHash = await hashKey(key);
  } else if (typeof body.keyHash === 'string') {
    keyHash = body.keyHash.trim().toLowerCase();
  }
  if (!KEY_HASH_RE.test(keyHash)) return json({ error: 'invalid_key' }, 401);

  const action = typeof body.action === 'string' ? body.action.trim().toLowerCase() : '';
  if (!['list', 'save', 'delete'].includes(action)) return json({ error: 'bad_request' }, 400);

  let profile;
  try {
    profile = await findProfile(env, keyHash);
  } catch {
    return json({ error: 'unavailable' }, 502);
  }
  if (!profile || !profile.id) return json({ error: 'invalid_key' }, 401);
  const pid = encodeURIComponent(String(profile.id));

  if (action === 'list') {
    try {
      const reviews = await listReviews(env, String(profile.id));
      if (reviews === null) {
        return json({
          ok: true,
          available: false,
          reviews: [],
          note: 'Shared reviews need web/supabase/reviews.sql on this server.',
        });
      }
      return json({ ok: true, available: true, reviews });
    } catch {
      return json({ error: 'unavailable' }, 502);
    }
  }

  if (action === 'save') {
    const clean = validateReviewInput(body.review);
    if (!clean) return json({ error: 'bad_request' }, 400);
    const row = {
      profile_id: String(profile.id),
      game_key: clean.gameKey,
      game_name: clean.game,
      half_stars: clean.halfStars,
      verdict: clean.verdict,
      notes: clean.notes,
      spoiler: clean.spoiler,
      updated_at: new Date().toISOString(),
    };
    try {
      const res = await rest(env, 'shared_reviews?on_conflict=profile_id,game_key', {
        method: 'POST',
        headers: {
          'content-type': 'application/json',
          prefer: 'resolution=merge-duplicates,return=representation',
        },
        body: JSON.stringify(row),
      });
      if (!res.ok) throw new Error(`supabase ${res.status}`);
      let saved = row;
      try {
        const rows = await res.json();
        if (Array.isArray(rows) && rows[0]) saved = rows[0];
      } catch {
        // A no-content reply still means the write ran.
      }
      return json({ ok: true, review: cleanReviewRow(saved) });
    } catch {
      return json({
        ok: false,
        error: 'unavailable',
        note: 'Shared reviews need web/supabase/reviews.sql on this server.',
      }, 502);
    }
  }

  const rawGame = cleanGameName(body.game ?? (body.review && body.review.game));
  if (!rawGame) return json({ error: 'bad_request' }, 400);
  const gameKey = normalizeGameKey(rawGame);
  try {
    const res = await rest(
      env,
      `shared_reviews?profile_id=eq.${pid}&game_key=eq.${encodeURIComponent(gameKey)}`,
      { method: 'DELETE', headers: { prefer: 'return=representation' } },
    );
    if (!res.ok) throw new Error(`supabase ${res.status}`);
    let rows = [];
    try {
      const parsed = await res.json();
      if (Array.isArray(parsed)) rows = parsed;
    } catch {
      // A no-content reply still means the delete ran.
    }
    return json({ ok: true, deleted: rows.length });
  } catch {
    return json({
      ok: false,
      error: 'unavailable',
      note: 'Shared reviews need web/supabase/reviews.sql on this server.',
    }, 502);
  }
}
