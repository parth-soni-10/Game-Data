// GET /api/release
//
// Latest public release for the home page, read from GitHub Releases on the
// server so the browser never calls GitHub and hits an API rate limit.
// The public releases Atom feed is used instead of the REST API because the
// REST API shares a small unauthenticated hourly limit across the edge
// network. The answer is cached in memory for 10 minutes and also carries a
// short public cache lifetime. If GitHub fails or returns a bad shape, the
// last good answer is served as stale. When all three sources fail, the
// endpoint raises a loud alarm: it logs the full error, POSTs to the optional
// RELEASE_ALARM_WEBHOOK Pages secret when set, and marks the response with
// x-release-alarm. With no cached answer it answers 502 with
// { error: 'unavailable', alarm: true } and the page keeps its baked fallback.
//
// Response: { ok: true, tag_name, published_at, body }

const FEED = 'https://github.com/parth-soni-10/Game-Data/releases.atom';
const LATEST_PAGE = 'https://github.com/parth-soni-10/Game-Data/releases/latest';
const RELEASE_PROXY = 'https://ungh.cc/repos/parth-soni-10/Game-Data/releases';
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


function cleanRelease(raw) {
  if (!raw || typeof raw !== 'object') return null;
  const tag = typeof raw.tag_name === 'string' ? raw.tag_name.trim() : '';
  const published = typeof raw.published_at === 'string' ? raw.published_at.trim() : '';
  if (!tag || !published || Number.isNaN(new Date(published).getTime())) return null;
  const body = typeof raw.body === 'string' ? raw.body.slice(0, BODY_MAX) : '';
  return { ok: true, tag_name: tag.slice(0, 100), published_at: published, body };
}

// The latest release page redirects to /releases/tag/<tag> and carries the
// release date in its first datetime attribute. Used only when the feed fails.
export function parseReleasePage(html, finalUrl) {
  const text = String(html || '');
  const href = String(finalUrl || '');
  const tagMatch = href.match(/\/releases\/tag\/([^/?#"]+)$/i);
  const date = text.match(/datetime=["']([^"']+)["']/i);
  const tag = tagMatch ? decodeXml(tagMatch[1]).trim() : '';
  const published = date ? decodeXml(date[1]).trim() : '';
  if (!tag || !published || Number.isNaN(new Date(published).getTime())) return null;
  const sig = text.match(/Code signature:\s*(signed|unsigned)/i);
  const body = sig ? `Code signature: ${sig[1].toLowerCase()}` : '';
  return { ok: true, tag_name: tag.slice(0, 100), published_at: published, body };
}

async function readAtom() {
  const res = await fetch(FEED, {
    method: 'GET',
    headers: {
      accept: 'application/atom+xml, application/xml;q=0.9, text/xml;q=0.8',
      'user-agent': 'gamehours-site',
    },
    signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
  });
  if (!res.ok) throw new Error(`feed ${res.status}`);
  const data = parseReleaseFeed(await res.text());
  if (!data) throw new Error('feed shape');
  return data;
}

async function readPage() {
  const res = await fetch(LATEST_PAGE, {
    method: 'GET',
    headers: {
      accept: 'text/html,application/xhtml+xml',
      'user-agent': 'Mozilla/5.0 (compatible; gamehours-site)',
    },
    redirect: 'follow',
    signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
  });
  if (!res.ok) throw new Error(`page ${res.status}`);
  const data = parseReleasePage(await res.text(), res.url || LATEST_PAGE);
  if (!data) throw new Error('page shape');
  return data;
}

// GitHub rate-limits direct requests from many edge addresses. The public
// ungh.cc GitHub reader is the last server-side try before reporting failure.
// Read the release list instead of /releases/latest: ungh served the old
// /latest answer (.227) for hours after newer releases, while the list stayed
// fresh. Pick the newest published release so a stale list order cannot win.
async function readProxy() {
  const res = await fetch(`${RELEASE_PROXY}?cb=${Date.now()}`, {
    method: 'GET',
    headers: { accept: 'application/json', 'user-agent': 'gamehours-site' },
    signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
  });
  if (!res.ok) throw new Error(`proxy ${res.status}`);
  const payload = await res.json();
  const list = payload && Array.isArray(payload.releases) ? payload.releases : [];
  const releases = list
    .filter((release) => release && !release.draft && !release.prerelease)
    .map((release) => cleanRelease({
      tag_name: release.tag,
      published_at: release.publishedAt,
      body: release.markdown,
    }))
    .filter(Boolean)
    .sort((a, b) => new Date(b.published_at).getTime() - new Date(a.published_at).getTime());
  if (!releases.length) throw new Error('proxy shape');
  return releases[0];
}

async function readRelease() {
  const errors = [];
  try {
    return await readAtom();
  } catch (error) {
    errors.push(`feed: ${error && error.message}`);
  }
  try {
    return await readPage();
  } catch (error) {
    errors.push(`page: ${error && error.message}`);
  }
  try {
    return await readProxy();
  } catch (error) {
    errors.push(`proxy: ${error && error.message}`);
  }
  throw new Error(errors.join('; '));
}

function errorTag(error, max = 160) {
  return String((error && error.message) || 'failed').replace(/[^a-z0-9 .:;_-]/gi, ' ').slice(0, max);
}

// Loud failure path: always write a clear server error, and call the alarm
// webhook when RELEASE_ALARM_WEBHOOK (or RELEASE_ALARM_URL) is configured.
async function raiseAlarm(context, error, hadCache) {
  const message = errorTag(error, 500);
  console.error(
    `[api/release] ALARM: all three release sources failed${hadCache ? ' (serving stale cached value)' : ''}: ${message}`,
  );
  const env = (context && context.env) || {};
  const webhook = String(env.RELEASE_ALARM_WEBHOOK || env.RELEASE_ALARM_URL || '').trim();
  if (!webhook) return 'logged';
  try {
    const res = await fetch(webhook, {
      method: 'POST',
      headers: { 'content-type': 'application/json', 'user-agent': 'gamehours-release-alarm' },
      body: JSON.stringify({
        event: 'release_sources_failed',
        service: 'gamehours',
        message,
        hadCache: Boolean(hadCache),
        at: new Date().toISOString(),
      }),
      signal: AbortSignal.timeout(5000),
    });
    if (!res.ok) {
      console.error(`[api/release] alarm webhook failed: HTTP ${res.status}`);
      return 'failed';
    }
    return 'sent';
  } catch (alarmError) {
    console.error(`[api/release] alarm webhook failed: ${errorTag(alarmError, 200)}`);
    return 'failed';
  }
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
  } catch (error) {
    const alarm = await raiseAlarm(context, error, Boolean(cached));
    if (cached) {
      return json(cached.data, 200, {
        'cache-control': CACHE_CONTROL,
        'x-release-cache': 'stale',
        'x-release-alarm': alarm,
      });
    }
    return json({ error: 'unavailable', alarm: true }, 502, {
      'x-release-error': errorTag(error),
      'x-release-alarm': alarm,
    });
  }
}
