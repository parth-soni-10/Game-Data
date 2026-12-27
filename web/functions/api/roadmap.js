// Public GET/POST /api/roadmap
//
// GET  returns { ok: true, available: true|false, counts: { <item>: <votes> } }
// POST body { "item": "<roadmap id>" } returns { ok: true, item, votes }.
//
// Votes are anonymous integer totals only. No account, key, email or address is
// stored. The rate limiter is in memory and expires by itself. The item list
// lives in web/data/roadmap.json. Tables and the atomic counter come from
// web/supabase/roadmap.sql; when that migration is missing the page shows an
// honest unavailable note instead of invented counts.

import roadmap from '../../data/roadmap.json' with { type: 'json' };
import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const SCHEMA = 'gamehours';
const UPSTREAM_TIMEOUT_MS = 8000;
const roadmapLimiter = createRateLimiter(30);
const ITEM_IDS = new Set(roadmap.items.map((item) => item.id));

export function resetRoadmapLimits() {
  roadmapLimiter.reset();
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

function cleanCount(value) {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? Math.min(Math.floor(n), 1000000000) : 0;
}

async function readCounts(env) {
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) return null;
  try {
    const res = await rest(env, 'roadmap_votes?select=item,votes');
    if (!res.ok) return null;
    const rows = await res.json();
    if (!Array.isArray(rows)) return null;
    const counts = {};
    for (const row of rows) {
      const id = String((row && row.item) || '');
      if (ITEM_IDS.has(id)) counts[id] = cleanCount(row.votes);
    }
    return counts;
  } catch (_) {
    return null;
  }
}

async function castVote(env, item) {
  const res = await rest(env, 'rpc/roadmap_vote', {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ p_item: item }),
  });
  if (!res.ok) return null;
  const value = await res.json();
  const votes = Array.isArray(value) ? value[0] : value;
  if (votes && typeof votes === 'object') return cleanCount(votes.roadmap_vote ?? votes.votes);
  return cleanCount(votes);
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method === 'GET' || request.method === 'HEAD') {
    const counts = await readCounts(env);
    if (counts === null) return json({ ok: true, available: false, counts: {} });
    return json({ ok: true, available: true, counts });
  }
  if (request.method !== 'POST') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'GET, POST' });
  }
  const limit = roadmapLimiter.take(clientAddress(request));
  if (!limit.allowed) {
    return json({ error: 'rate_limited', retryAfter: limit.retryAfter }, 429, {
      'retry-after': String(limit.retryAfter),
    });
  }
  let body;
  try {
    body = await request.json();
  } catch (_) {
    return json({ error: 'bad_request' }, 400);
  }
  const item = typeof (body && body.item) === 'string' ? body.item.trim() : '';
  if (!item || item.length > 64 || !ITEM_IDS.has(item)) return json({ error: 'unknown_item' }, 400);
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }
  try {
    const votes = await castVote(env, item);
    if (votes === null) return json({ error: 'unavailable' }, 503);
    return json({ ok: true, item, votes });
  } catch (_) {
    return json({ error: 'unavailable' }, 503);
  }
}
