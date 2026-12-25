// GET /api/release
//
// Latest public release for the home page, read from GitHub Releases on the
// server so the browser never calls GitHub and hits an API rate limit.
// The public releases Atom feed is used instead of the REST API because the
// REST API shares a small unauthenticated hourly limit across the edge
// network. The answer is cached in memory for 10 minutes and also carries a
// short public cache lifetime. If GitHub fails or returns a bad shape, the
// last good answer is served as stale; when there is no good answer yet, this
// endpoint answers 502 with { error: 'unavailable' } and the page shows a
// plain unavailable line without a console error.
//
// Response: { ok: true, tag_name, published_at, body }

const UPSTREAM = 'https://github.com/parth-soni-10/Game-Data/releases.atom';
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

function decodeXml(value) {
  return String(value || '')
    .replace(/&#x([0-9a-f]+);/gi, (_, hex) => String.fromCodePoint(parseInt(hex, 16)))
    .replace(/&#(\d+);/g, (_, num) => String.fromCodePoint(parseInt(num, 10)))
    .replace(/&lt;/g, '<')
    .replace(/&gt;/g, '>')
    .replace(/&quot;/g, '"')
    .replace(/&apos;/g, "'")
    .replace(/&amp;/g, '&');
}

// The Atom feed has one <entry> per release, newest first. The tag is in the
// alternate link, the date is in <updated> and the release notes are HTML
// inside <content>.
export function parseReleaseFeed(xml) {
  const text = String(xml || '');
  const entry = text.match(/<entry\b[^>]*>([\s\S]*?)<\/entry>/i);
  if (!entry) return null;
  const bodyXml = entry[1];
  const link = bodyXml.match(/<link\b[^>]*rel=["']alternate["'][^>]*href=["']([^"']+)["']/i);
  const href = link ? link[1] : '';
  const tagMatch = href.match(/\/releases\/tag\/([^/?#"]+)$/i);
  const updated = bodyXml.match(/<updated>([^<]+)<\/updated>/i);
  const content = bodyXml.match(/<content\b[^>]*>([\s\S]*?)<\/content>/i);
  const tag = tagMatch ? decodeXml(tagMatch[1]).trim() : '';
  const published = updated ? decodeXml(updated[1]).trim() : '';
  if (!tag || !published || Number.isNaN(new Date(published).getTime())) return null;
  const body = content ? decodeXml(content[1]).slice(0, BODY_MAX) : '';
  return { ok: true, tag_name: tag.slice(0, 100), published_at: published, body };
}

async function readRelease() {
  const res = await fetch(UPSTREAM, {
    method: 'GET',
    headers: {
      accept: 'application/atom+xml, application/xml;q=0.9, text/xml;q=0.8',
      'user-agent': 'gamehours-site',
    },
    signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
  });
  if (!res.ok) throw new Error(`github ${res.status}`);
  const data = parseReleaseFeed(await res.text());
  if (!data) throw new Error('github shape');
  return data;
}

export async function onRequest(context) {
  const { request } = context;
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'GET' });
  }
  const now = Date.now();
  if (cached && now - cached.at < CACHE_MS) {
    return json(cached.data, 200, { 'cache-control': CACHE_CONTROL, 'x-release-cache': 'fresh' });
  }
  try {
    const data = await readRelease();
    cached = { at: now, data };
    return json(data, 200, { 'cache-control': CACHE_CONTROL });
  } catch {
    if (cached) {
      return json(cached.data, 200, { 'cache-control': CACHE_CONTROL, 'x-release-cache': 'stale' });
    }
    return json({ error: 'unavailable' }, 502);
  }
}
