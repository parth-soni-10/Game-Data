// GET /api/status
//
// Real public availability check for the website, the web dashboard and the
// latest Windows download, with the last release publish time. Every check
// runs on the request: the site and dashboard routes are requested with HEAD /
// a read-only summary GET, the latest release comes from GitHub Releases (with
// the deploy-baked release.json only as a fallback), and the Windows exe asset
// is requested with HEAD. No fake uptime or invented values are returned; a
// failed check is reported as unavailable with a plain detail.
//
// Response:
//   { ok, checkedAt,
//     release: { tag, publishedAt, url, downloadUrl, assetName, sha256, source } | null,
//     components: { site: { ok, detail },
//                   dashboard: { ok, detail },
//                   download: { ok, detail, url } } }

import { fetchGitHubReleases } from './releases.js';

export const SITE_URL = 'https://gamehours.pages.dev';
const REPO = 'parth-soni-10/Game-Data';
const RELEASE_PAGE = `https://github.com/${REPO}/releases/tag/`;
const DOWNLOAD_BASE = `https://github.com/${REPO}/releases/download/`;
const DOWNLOAD_ASSET = 'gamehours-windows-x64.exe';
const CHECK_TIMEOUT_MS = 8000;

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

function signal() {
  return typeof AbortSignal !== 'undefined' && typeof AbortSignal.timeout === 'function'
    ? AbortSignal.timeout(CHECK_TIMEOUT_MS)
    : undefined;
}

function cleanTag(value) {
  const tag = String(value || '').trim();
  return /^[A-Za-z0-9._+-]{1,120}$/.test(tag) ? tag : '';
}

export function cleanStatusRelease(raw, source = 'github') {
  if (!raw || typeof raw !== 'object') return null;
  const tag = cleanTag(raw.tag_name ?? raw.tag);
  const parsed = Date.parse(raw.published_at ?? raw.publishedAt);
  if (!tag || !Number.isFinite(parsed)) return null;
  const assets = Array.isArray(raw.assets) ? raw.assets : [];
  const asset = assets.find((item) => item && item.name === DOWNLOAD_ASSET && typeof item.url === 'string'
    && item.url.startsWith(`${DOWNLOAD_BASE}${tag}/`) && !/\s/.test(item.url));
  const downloadUrl = asset
    ? asset.url
    : `${DOWNLOAD_BASE}${encodeURIComponent(tag)}/${DOWNLOAD_ASSET}`;
  const rawUrl = typeof (raw.html_url ?? raw.url) === 'string' ? (raw.html_url ?? raw.url).trim() : '';
  const url = rawUrl.startsWith(RELEASE_PAGE) && !/\s/.test(rawUrl)
    ? rawUrl
    : `${RELEASE_PAGE}${encodeURIComponent(tag)}`;
  return {
    tag,
    publishedAt: new Date(parsed).toISOString(),
    url,
    downloadUrl,
    assetName: DOWNLOAD_ASSET,
    sha256: asset && typeof asset.sha256 === 'string' && /^[0-9a-f]{64}$/.test(asset.sha256) ? asset.sha256 : '',
    source,
  };
}

async function checkSite(fetchImpl, siteUrl) {
  try {
    const res = await fetchImpl(`${siteUrl}/`, {
      method: 'HEAD',
      redirect: 'follow',
      signal: signal(),
    });
    const ok = Boolean(res && res.ok);
    return { ok, detail: ok ? `Website responded with HTTP ${res.status}` : `Website answered HTTP ${res && res.status}` };
  } catch (_) {
    return { ok: false, detail: 'Website did not respond' };
  }
}

async function checkDashboard(fetchImpl, siteUrl) {
  try {
    const [page, api] = await Promise.all([
      fetchImpl(`${siteUrl}/dashboard`, { method: 'HEAD', redirect: 'follow', signal: signal() }),
      fetchImpl(`${siteUrl}/api/summary`, { method: 'GET', headers: { accept: 'application/json' }, signal: signal() }),
    ]);
    const pageOk = Boolean(page && page.ok);
    const apiStatus = api && Number.isFinite(Number(api.status)) ? Number(api.status) : 0;
    const apiOk = apiStatus >= 200 && apiStatus < 500;
    const ok = pageOk && apiOk;
    if (ok) return { ok: true, detail: `Dashboard page and summary API responded (HTTP ${page.status} and ${apiStatus})` };
    const parts = [];
    if (!pageOk) parts.push(`dashboard page HTTP ${page ? page.status : 'none'}`);
    if (!apiOk) parts.push(`summary API HTTP ${apiStatus || 'none'}`);
    return { ok: false, detail: `Dashboard check failed: ${parts.join(', ')}` };
  } catch (_) {
    return { ok: false, detail: 'Dashboard check failed' };
  }
}

async function readBakedRelease(fetchImpl, siteUrl) {
  try {
    const res = await fetchImpl(`${siteUrl}/release.json?cb=${Date.now()}`, {
      headers: { accept: 'application/json' },
      signal: signal(),
    });
    if (!res || !res.ok) return null;
    const data = await res.json();
    return cleanStatusRelease(data, 'baked');
  } catch (_) {
    return null;
  }
}

async function loadRelease(fetchImpl, token, siteUrl) {
  try {
    const releases = await fetchGitHubReleases({ fetchImpl, token, maxPages: 1 });
    const latest = cleanStatusRelease(releases[0], 'github');
    if (latest) return latest;
  } catch (_) {
    // Fall through to the baked release.json file.
  }
  return readBakedRelease(fetchImpl, siteUrl);
}

async function checkDownload(fetchImpl, release) {
  if (!release) {
    return { ok: false, detail: 'No published release was found', url: '' };
  }
  try {
    const res = await fetchImpl(release.downloadUrl, {
      method: 'HEAD',
      redirect: 'follow',
      signal: signal(),
    });
    const ok = Boolean(res && (res.ok || res.status === 206));
    return {
      ok,
      detail: ok
        ? `${release.assetName} answered HTTP ${res.status}`
        : `Download answered HTTP ${res && res.status}`,
      url: release.downloadUrl,
    };
  } catch (_) {
    return { ok: false, detail: 'Download did not respond', url: release.downloadUrl };
  }
}

export async function checkStatus({
  fetchImpl = globalThis.fetch,
  token = '',
  siteUrl = SITE_URL,
  now = Date.now(),
} = {}) {
  const base = String(siteUrl || SITE_URL).replace(/\/+$/, '');
  if (typeof fetchImpl !== 'function') {
    return {
      ok: false,
      checkedAt: new Date(now).toISOString(),
      release: null,
      components: {
        site: { ok: false, detail: 'Status check has no network access' },
        dashboard: { ok: false, detail: 'Status check has no network access' },
        download: { ok: false, detail: 'Status check has no network access', url: '' },
      },
    };
  }
  const [site, dashboard, release] = await Promise.all([
    checkSite(fetchImpl, base),
    checkDashboard(fetchImpl, base),
    loadRelease(fetchImpl, token, base),
  ]);
  const download = await checkDownload(fetchImpl, release);
  return {
    ok: site.ok && dashboard.ok && download.ok,
    checkedAt: new Date(now).toISOString(),
    release: release ? { ...release } : null,
    components: { site, dashboard, download },
  };
}

export async function onRequest(context) {
  const request = context && context.request;
  const method = String(request && request.method ? request.method : 'GET').toUpperCase();
  if (method !== 'GET' && method !== 'HEAD') {
    return json({ ok: false, error: 'method_not_allowed' }, 405, { allow: 'GET, HEAD' });
  }
  const env = (context && context.env) || {};
  let siteUrl = SITE_URL;
  try {
    const origin = new URL(request.url).origin;
    if (/^https?:\/\//.test(origin)) siteUrl = origin;
  } catch (_) {
    siteUrl = SITE_URL;
  }
  const data = await checkStatus({
    token: env.GITHUB_TOKEN || env.GH_TOKEN || '',
    siteUrl,
  });
  const response = json(data);
  if (method === 'HEAD') {
    return new Response(null, { status: response.status, headers: response.headers });
  }
  return response;
}
