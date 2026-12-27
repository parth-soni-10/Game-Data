// POST /api/social   body: { "key": "<key>" | "keyHash": "<64 hex>",
//                            "action": "privacy_get" | "privacy_set",
//                            "privacy": {...} }
//
// Per-section privacy settings for public profiles. Each public profile's
// privacy flags (hours, library, wrapped, achievements) hide the matching
// sections before a response is built. The table is created by
// web/supabase/social.sql; when it is missing the endpoint degrades to an
// honest default answer instead of failing the page.
//
// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY. Needs web/supabase/social.sql.

// Uses SUPABASE_URL and SUPABASE_SERVICE_KEY. Needs web/supabase/social.sql.

import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const SCHEMA = 'gamehours';
const UPSTREAM_TIMEOUT_MS = 8000;
const NAME_MAX = 60;
const socialLimiter = createRateLimiter(90);

export function resetSocialLimits() {
  socialLimiter.reset();
}

const PRIVACY_KEYS = ['hours', 'library', 'wrapped', 'achievements'];
const PRIVACY_COLUMNS = {
  hours: 'show_hours',
  library: 'show_library',
  wrapped: 'show_wrapped',
  achievements: 'show_achievements',
};
export const DEFAULT_PRIVACY = Object.freeze({
  hours: true,
  library: true,
  wrapped: true,
  achievements: true,
});
const KEY_HASH_RE = /^[0-9a-f]{64}$/;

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
    signal: init.signal || AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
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

function normalizeKey(value) {
  return value.normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
}

async function hashKey(key) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key));
  let hex = '';
  for (const byte of new Uint8Array(digest)) hex += byte.toString(16).padStart(2, '0');
  return hex;
}

export function fallbackDisplayName(profileId) {
  const hex = String(profileId || '').replace(/-/g, '').toLowerCase();
  return `Player-${hex.slice(0, 6)}`;
}

export function validatePrivacy(input) {
  if (!input || typeof input !== 'object' || Array.isArray(input)) return null;
  const out = { ...DEFAULT_PRIVACY };
  for (const key of PRIVACY_KEYS) {
    if (input[key] === undefined) continue;
    if (typeof input[key] !== 'boolean') return null;
    out[key] = input[key];
  }
  return out;
}

function privacyFromRow(row) {
  if (!row || typeof row !== 'object') return { ...DEFAULT_PRIVACY };
  const out = {};
  for (const key of PRIVACY_KEYS) {
    const value = row[PRIVACY_COLUMNS[key]];
    out[key] = value === undefined || value === null ? true : value === true;
  }
  return out;
}

// Read privacy flags for one profile. A missing table or row means the safe
// defaults (everything visible) so existing profiles keep working.
async function privacyFor(env, profileId) {
  try {
    const res = await rest(
      env,
      `profile_privacy?select=show_hours,show_library,show_wrapped,show_achievements&profile_id=eq.${encodeURIComponent(profileId)}&limit=1`,
    );
    if (!res.ok) return { ...DEFAULT_PRIVACY };
    const rows = await res.json();
    return privacyFromRow(Array.isArray(rows) ? rows[0] : null);
  } catch (_) {
    return { ...DEFAULT_PRIVACY };
  }
}

async function savePrivacy(env, profileId, privacy) {
  const res = await rest(env, 'profile_privacy?on_conflict=profile_id', {
    method: 'POST',
    headers: {
      'content-type': 'application/json',
      prefer: 'resolution=merge-duplicates,return=minimal',
    },
    body: JSON.stringify({
      profile_id: profileId,
      show_hours: privacy.hours,
      show_library: privacy.library,
      show_wrapped: privacy.wrapped,
      show_achievements: privacy.achievements,
      updated_at: new Date().toISOString(),
    }),
  });
  if (!res.ok) throw new Error(`supabase ${res.status}`);
}

function seconds(value) {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? Math.round(n) : 0;
}

function cleanGames(value) {
  if (!Array.isArray(value)) return [];
  return value
    .slice(0, 5)
    .map((row) => ({ name: String((row && row.name) || '').slice(0, 200), seconds: seconds(row && row.seconds) }))
    .filter((row) => row.name && row.seconds > 0);
}

function cleanRecent(value) {
  if (!Array.isArray(value)) return [];
  const out = [];
  for (const row of value.slice(0, 5)) {
    const game = String((row && row.game) || '').slice(0, 200);
    const startedAt = typeof (row && row.startedAt) === 'string' ? row.startedAt : '';
    const secs = seconds(row && row.seconds);
    if (!game || !startedAt || secs <= 0) continue;
    out.push({ game, startedAt, seconds: secs });
  }
  return out;
}

function cleanDays(value) {
  if (!Array.isArray(value)) return [];
  const out = [];
  for (const row of value.slice(0, 371)) {
    const date = typeof (row && row.date) === 'string' ? row.date.trim() : '';
    const secs = seconds(row && row.seconds);
    if (!/^\d{4}-\d{2}-\d{2}$/.test(date) || secs <= 0) continue;
    out.push({ date, seconds: secs });
  }
  return out;
}

// Apply one profile's privacy flags to an already-cleaned public profile row.
// Sections turned off are emptied before the data can reach another player.
export function filterByPrivacy(row, privacy) {
  if (!row || typeof row !== 'object') return null;
  const flags = privacy || DEFAULT_PRIVACY;
  const out = {
    displayName: String(row.display_name || row.displayName || '').trim().slice(0, NAME_MAX),
    totalSeconds: seconds(row.total_seconds ?? row.totalSeconds),
    sessionCount: Math.max(0, Math.trunc(Number(row.session_count ?? row.sessionCount) || 0)),
    topGames: cleanGames(row.top_games ?? row.topGames),
    recentActivity: cleanRecent(row.recent_activity ?? row.recentActivity),
    playDays: cleanDays(row.play_days ?? row.playDays),
  };
  if (!out.displayName) return null;
  if (!flags.hours) {
    out.totalSeconds = 0;
    out.sessionCount = 0;
    out.playDays = [];
  }
  if (!flags.wrapped) out.playDays = [];
  if (!flags.library) {
    out.topGames = [];
    out.recentActivity = [];
  }
  // The public profile API does not expose achievements; the flag is kept so
  // clients and tests can confirm it is respected where achievements appear.
  return out;
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'POST') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'POST' });
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }
  const limit = socialLimiter.take(clientAddress(request));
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
    const key = normalizeKey(body.key);
    if (!key || key.length > 200) return json({ error: 'invalid_key' }, 401);
    keyHash = await hashKey(key);
  } else if (typeof body.keyHash === 'string') {
    keyHash = body.keyHash.trim().toLowerCase();
  }
  if (!KEY_HASH_RE.test(keyHash)) return json({ error: 'invalid_key' }, 401);

  const action = typeof body.action === 'string' ? body.action.trim().toLowerCase() : '';
  const actions = [
    'privacy_get', 'privacy_set',
  ];
  if (!actions.includes(action)) return json({ error: 'bad_request' }, 400);

  try {
    const profileRes = await rest(
      env,
      `profiles?select=id,username,leaderboard_opt_in,key_hash&key_hash=eq.${encodeURIComponent(keyHash)}&limit=1`,
    );
    if (!profileRes.ok) return json({ error: 'unavailable' }, 502);
    const profiles = await profileRes.json();
    const profile = Array.isArray(profiles) ? profiles[0] || null : null;
    if (!profile) return json({ error: 'invalid_key' }, 401);

    if (action === 'privacy_get') {
      return json({ ok: true, privacy: await privacyFor(env, String(profile.id)) });
    }
    if (action === 'privacy_set') {
      const privacy = validatePrivacy(body.privacy);
      if (!privacy) return json({ error: 'bad_request' }, 400);
      try {
        await savePrivacy(env, String(profile.id), privacy);
      } catch {
        return json({
          ok: false,
          error: 'unavailable',
          note: 'Privacy settings need web/supabase/social.sql on this server.',
        }, 502);
      }
      return json({ ok: true, privacy });
    }
  } catch {
    return json({ error: 'unavailable' }, 502);
  }
}
