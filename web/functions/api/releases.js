// GET /api/releases
//
// Every published GitHub release of parth-soni-10/Game-Data, newest first,
// with the real version, date, release-note body and asset digests. The page
// reads this endpoint on every load. It reads the deploy-baked /releases.json
// first so it does not depend on the shared unauthenticated GitHub API limit;
// when that file is missing or broken it falls back to the GitHub REST API.
// GITHUB_TOKEN is optional for that fallback. The web deploy refreshes the
// baked file after every site push and every successful Release workflow.
//
// Response: { ok: true, releases: [{ tag, name, url, published_at, body, prerelease, assets }] }
// Failure:  502 { ok: false, error: 'unavailable' }

const REPO = 'parth-soni-10/Game-Data';
const RELEASES_API = `https://api.github.com/repos/${REPO}/releases`;
const BAKED_RELEASES = '/releases.json';
const RELEASE_PAGE = `https://github.com/${REPO}/releases/tag/`;
const PER_PAGE = 100;
const MAX_PAGES = 20;

function text(value) {
  return typeof value === 'string' ? value : '';
}

function responseHeaders(extra = {}) {
  return {
    'Content-Type': 'application/json; charset=utf-8',
    'Cache-Control': 'no-store',
    'X-Content-Type-Options': 'nosniff',
    ...extra,
  };
}

function json(data, status = 200, extra = {}) {
  return new Response(JSON.stringify(data), {
    status,
    headers: responseHeaders(extra),
  });
}

function cleanAssets(value) {
  if (!Array.isArray(value)) return [];
  const base = `https://github.com/${REPO}/releases/download/`;
  const out = [];
  for (const raw of value.slice(0, 40)) {
    if (!raw || typeof raw !== 'object') continue;
    const name = text(raw.name).trim();
    const url = text(raw.browser_download_url || raw.url).trim();
    if (!name || name.length > 160 || !url.startsWith(base) || /\s/.test(url)) continue;
    const size = Number(raw.size);
    const digest = text(raw.digest).trim().toLowerCase();
    const bakedSha = text(raw.sha256).trim().toLowerCase();
    const sha = /^sha256:[0-9a-f]{64}$/.test(digest)
      ? digest.slice(7)
      : (/^[0-9a-f]{64}$/.test(bakedSha) ? bakedSha : '');
    out.push({
      name,
      size: Number.isFinite(size) && size >= 0 ? Math.round(size) : 0,
      url,
      sha256: sha,
    });
  }
  return out;
}

export function cleanRelease(raw) {
  if (!raw || typeof raw !== 'object' || raw.draft === true) return null;
  const tag = text(raw.tag_name).trim() || text(raw.tag).trim();
  if (!tag || tag.length > 120) return null;
  const when = text(raw.published_at || raw.created_at);
  const time = Date.parse(when);
  if (!Number.isFinite(time)) return null;
  const rawUrl = text(raw.html_url).trim() || text(raw.url).trim();
  const url = rawUrl.startsWith(RELEASE_PAGE) && !/\s/.test(rawUrl)
    ? rawUrl
    : `${RELEASE_PAGE}${encodeURIComponent(tag)}`;
  return {
    tag,
    name: text(raw.name).trim() || tag,
    url,
    published_at: new Date(time).toISOString(),
    body: text(raw.body),
    prerelease: raw.prerelease === true,
    assets: cleanAssets(raw.assets),
  };
}

export function sortReleases(releases) {
  const seen = new Set();
  const unique = [];
  for (const release of releases) {
    if (!release || typeof release.tag !== 'string' || seen.has(release.tag)) continue;
    seen.add(release.tag);
    unique.push(release);
  }
  return unique.sort((a, b) => {
    const byDate = Date.parse(b.published_at) - Date.parse(a.published_at);
    if (byDate !== 0) return byDate;
    return b.tag.localeCompare(a.tag);
  });
}

export async function fetchGitHubReleases({
  fetchImpl = globalThis.fetch,
  token = '',
  maxPages = MAX_PAGES,
} = {}) {
  if (typeof fetchImpl !== 'function') throw new Error('fetch is unavailable');
  const headers = {
    Accept: 'application/vnd.github+json',
    'X-GitHub-Api-Version': '2022-11-28',
    'User-Agent': 'GameHoursSite',
  };
  const cleanToken = typeof token === 'string' ? token.trim() : '';
  if (cleanToken) headers.Authorization = `Bearer ${cleanToken}`;

  const collected = [];
  const pages = Math.max(1, Math.min(MAX_PAGES, Number(maxPages) || MAX_PAGES));
  for (let page = 1; page <= pages; page += 1) {
    const url = `${RELEASES_API}?per_page=${PER_PAGE}&page=${page}`;
    const options = { headers };
    if (typeof AbortSignal !== 'undefined' && typeof AbortSignal.timeout === 'function') {
      options.signal = AbortSignal.timeout(8000);
    }
    const response = await fetchImpl(url, options);
    if (!response || !response.ok) {
      throw new Error(`GitHub releases request failed with HTTP ${response ? response.status : 'none'}`);
    }
    const batch = await response.json();
    if (!Array.isArray(batch)) throw new Error('GitHub releases response is not a list');
    for (const raw of batch) {
      const release = cleanRelease(raw);
      if (release) collected.push(release);
    }
    if (batch.length < PER_PAGE) break;
  }
  const releases = sortReleases(collected);
  if (!releases.length) throw new Error('GitHub returned no published releases');
  return releases;
}

async function readBakedReleases(request) {
  const base = request && request.url ? request.url : 'https://gamehours.pages.dev/api/releases';
  const url = new URL(BAKED_RELEASES, base);
  url.searchParams.set('cb', String(Date.now()));
  const options = { headers: { Accept: 'application/json', 'User-Agent': 'GameHoursSite' } };
  if (typeof AbortSignal !== 'undefined' && typeof AbortSignal.timeout === 'function') {
    options.signal = AbortSignal.timeout(8000);
  }
  const response = await fetch(url, options);
  if (!response || !response.ok) {
    throw new Error(`baked releases request failed with HTTP ${response ? response.status : 'none'}`);
  }
  const payload = await response.json();
  const list = payload && Array.isArray(payload.releases)
    ? payload.releases
    : (Array.isArray(payload) ? payload : null);
  if (!list) throw new Error('baked releases response is not a list');
  const releases = sortReleases(list.map(cleanRelease).filter(Boolean));
  if (!releases.length) throw new Error('baked releases file has no published releases');
  return releases;
}

export async function onRequest(context) {
  const request = context && context.request;
  const method = String(request && request.method ? request.method : 'GET').toUpperCase();
  if (method !== 'GET' && method !== 'HEAD') {
    return json({ ok: false, error: 'method_not_allowed' }, 405, { Allow: 'GET, HEAD' });
  }
  const env = (context && context.env) || {};
  const token = env.GITHUB_TOKEN || env.GH_TOKEN || '';
  const errors = [];
  try {
    const releases = await readBakedReleases(request);
    return json({ ok: true, releases });
  } catch (error) {
    errors.push(`baked: ${error && error.message ? error.message : 'unknown error'}`);
  }
  try {
    const releases = await fetchGitHubReleases({ token });
    return json({ ok: true, releases });
  } catch (error) {
    errors.push(`github: ${error && error.message ? error.message : 'unknown error'}`);
  }
  const message = errors.join('; ');
  console.error(`[api/releases] unavailable: ${message}`);
  return json({ ok: false, error: 'unavailable' }, 502);
}
