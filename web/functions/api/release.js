// GET /api/release
//
// Latest public release for the home page, read from GitHub Releases on the
// server so the browser never calls GitHub and hits an API rate limit.
// The public releases Atom feed is used instead of the REST API because the
// REST API shares a small unauthenticated hourly limit across the edge
// network. The endpoint reads GitHub on every request and answers with
// Cache-Control: no-store, so a browser, a shared cache or an edge isolate
// cannot keep serving an older release after a new one is published. If the
// feed times out or fails, the deploy-baked /release.json (refreshed by the
// deploy workflow and after every successful Release workflow) is used before
// the third-party proxy, whose cached list can lag for hours. Each isolate
// keeps only its last good answer as a failure fallback; it is never served
// while a source is healthy. If all sources fail, the endpoint logs a loud
// alarm and POSTs to the optional RELEASE_ALARM_WEBHOOK Pages secret when set.
// With a last good answer it serves that stale value with no-store and
// x-release-alarm; otherwise it answers 502 with { error: 'unavailable',
// alarm: true } and the page keeps its baked fallback.
//
// Response: { ok: true, tag_name, published_at, body }

const FEED = 'https://github.com/parth-soni-10/Game-Data/releases.atom';
const LATEST_PAGE = 'https://github.com/parth-soni-10/Game-Data/releases/latest';
const RELEASE_PROXY = 'https://ungh.cc/repos/parth-soni-10/Game-Data/releases';
const FEED_TIMEOUT_MS = 2000;
const UPSTREAM_TIMEOUT_MS = 8000;
const BODY_MAX = 20000;

let lastGood = null;
const ALARM_COOLDOWN_MS = 5 * 60 * 1000;
let alarmState = null;

export function resetReleaseCache() {
  lastGood = null;
  alarmState = null;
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
    signal: AbortSignal.timeout(FEED_TIMEOUT_MS),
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

// The deploy writes web/release.json with the same release that is baked into
// the home page. The deploy workflow refreshes it from main and after every
// successful Release workflow, so this fallback is fast and never older than
// the deployed home page, unlike the third-party proxy list.
async function readBaked(request) {
  const url = new URL('/release.json', request.url);
  url.searchParams.set('cb', String(Date.now()));
  const res = await fetch(url, {
    method: 'GET',
    headers: { accept: 'application/json', 'user-agent': 'gamehours-site' },
    signal: AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
  });
  if (!res.ok) throw new Error(`baked ${res.status}`);
  const data = cleanRelease(await res.json());
  if (!data) throw new Error('baked shape');
  return data;
}

// GitHub rate-limits direct requests from many edge addresses, and the public
// ungh.cc GitHub reader can serve a stale list (observed at .239 after .248
// was published). It is the last server-side try before reporting failure.
// Read the release list instead of /releases/latest so a stale /latest answer
// cannot win, and keep the request cache-buster.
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

async function readRelease(request) {
  const errors = [];
  try {
    return await readAtom();
  } catch (error) {
    errors.push(`feed: ${error && error.message}`);
  }
  try {
    return await readBaked(request);
  } catch (error) {
    errors.push(`baked: ${error && error.message}`);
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
    `[api/release] ALARM: all release sources failed${hadCache ? ' (serving stale cached value)' : ''}: ${message}`,
  );
  const env = (context && context.env) || {};
  const webhook = String(env.RELEASE_ALARM_WEBHOOK || env.RELEASE_ALARM_URL || '').trim();
  if (!webhook) return 'logged';
  // Two failing requests at the same moment, or a retry within the cooldown,
  // send one alarm instead of a storm of the same alert.
  if (alarmState && Date.now() - alarmState.at < ALARM_COOLDOWN_MS) {
    return alarmState.promise;
  }
  const promise = (async () => {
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
  })();
  alarmState = { at: Date.now(), promise };
  return promise;
}

export async function onRequest(context) {
  const { request } = context;
  if (request.method !== 'GET' && request.method !== 'HEAD') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'GET' });
  }
  try {
    const data = await readRelease(request);
    lastGood = data;
    return json(data);
  } catch (error) {
    const alarm = await raiseAlarm(context, error, Boolean(lastGood));
    if (lastGood) {
      return json(lastGood, 200, {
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
