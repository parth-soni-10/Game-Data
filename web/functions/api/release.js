// GET /api/release
//
// Latest public release for the home page. Fetches GitHub Releases on the
// server so the browser never calls api.github.com and hits its rate limit.
// A good answer is kept in memory for 10 minutes and also carries a short
// public cache lifetime. If GitHub fails or returns a bad shape, the last good
// answer is served as stale; when there is no good answer yet, this endpoint
// answers 502 with { error: 'unavailable' } and the page shows a plain
// unavailable line without a console error.
//
// Response: { ok: true, tag_name, published_at, body }
//
// GITHUB_TOKEN is optional. When set, it raises the upstream rate limit.

const UPSTREAM = 'https://api.github.com/repos/parth-soni-10/Game-Data/releases/latest';
const UPSTREAM_TIMEOUT_MS = 8000;
const CACHE_MS = 10 * 60 * 1000;
const CACHE_CONTROL = 'public, max-age=600, stale-while-revalidate=900';
const BODY_MAX = 20000;

let cached = null;

export function resetReleaseCache() {
  cached = null;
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

function cleanRelease(raw) {
  if (!raw || typeof raw !== 'object') return null;
  const tag = typeof raw.tag_name === 'string' ? raw.tag_name.trim() : '';
  const published = typeof raw.published_at === 'string' ? raw.published_at.trim() : '';
  if (!tag || !published || Number.isNaN(new Date(published).getTime())) return null;
  const body = typeof raw.body === 'string' ? raw.body.slice(0, BODY_MAX) : '';
  return { ok: true, tag_name: tag.slice(0, 100), published_at: published, body };
}

async function readRelease(env) {
  const headers = {
    accept: 'application/vnd.github+json',
    'user-agent': 'gamehours-site',
  };
  if (env && env.GITHUB_TOKEN) headers.authorization = `Bearer ${env.GITHUB_TOKEN}`;
  const res = await fetch(UPSTREAM, {
    method: 'GET',
    headers,
    signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
  });
  if (!res.ok) throw new Error(`github ${res.status}`);
  const data = cleanRelease(await res.json());
  if (!data) throw new Error('github shape');
  return data;
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'GET' });
  }
  const now = Date.now();
  if (cached && now - cached.at < CACHE_MS) {
    return json(cached.data, 200, { 'cache-control': CACHE_CONTROL, 'x-release-cache': 'fresh' });
  }
  try {
    const data = await readRelease(env || {});
    cached = { at: now, data };
    return json(data, 200, { 'cache-control': CACHE_CONTROL });
  } catch {
    if (cached) {
      return json(cached.data, 200, { 'cache-control': CACHE_CONTROL, 'x-release-cache': 'stale' });
    }
    return json({ error: 'unavailable' }, 502);
  }
}
