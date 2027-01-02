#!/usr/bin/env node
// Bake the latest public release into the home page at deploy time.
//
// The home page still reads /api/release for live data. This deploy-time text
// is the last-resort fallback, so a failed release proxy or edge request can
// never leave the version line reading "unavailable".
//
// Run by the Web deploy workflow before asset stamping, or by hand:
//   GH_TOKEN=... node scripts/bake-release.mjs

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { parseReleaseFeed } from '../web/functions/api/release.js';

const ROOT = fileURLToPath(new URL('..', import.meta.url));
const API = 'https://api.github.com/repos/parth-soni-10/Game-Data/releases/latest';
const FEED = 'https://github.com/parth-soni-10/Game-Data/releases.atom';
export const START = '<!-- release-fallback:start -->';
export const END = '<!-- release-fallback:end -->';

const dateFormat = new Intl.DateTimeFormat('en-GB', {
  day: 'numeric',
  month: 'short',
  year: 'numeric',
  timeZone: 'UTC',
});

function escapeHtml(value) {
  return String(value)
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;');
}

export function releaseAssetSha256(release, assetName = 'gamehours-windows-x64.exe') {
  const assets = Array.isArray(release && release.assets) ? release.assets : [];
  const asset = assets.find((item) => item && item.name === assetName);
  if (!asset) return '';
  const digest = typeof asset.digest === 'string' ? asset.digest.trim().toLowerCase() : '';
  const match = digest.match(/^sha256:([0-9a-f]{64})$/);
  if (match) return match[1];
  const sha = typeof asset.sha256 === 'string' ? asset.sha256.trim().toLowerCase() : '';
  return /^[0-9a-f]{64}$/.test(sha) ? sha : '';
}

export function releaseSignature(body) {
  const match = String(body || '').match(/\bCode signature:\s*(signed|unsigned)\b/i);
  return match ? match[1].toLowerCase() : 'not stated';
}

export function releaseParts(release) {
  if (!release || typeof release !== 'object') return [];
  const tag = typeof release.tag_name === 'string' ? release.tag_name.trim() : '';
  const date = new Date(release.published_at || '');
  if (!tag || Number.isNaN(date.getTime())) return [];
  return [
    `Version: ${tag}`,
    `Release date: ${dateFormat.format(date)}`,
    `Signature: ${releaseSignature(release.body)}`,
  ];
}

export function releaseText(release) {
  return releaseParts(release).join(' · ');
}

// Match the runtime markup from web/js/site.js: one unbreakable span per item,
// with the separator dot inside the span before it.
export function releaseMarkup(release) {
  const parts = releaseParts(release);
  if (!parts.length) return '';
  return parts.map((part, index) => {
    const separator = index < parts.length - 1
      ? '<span class="hero__release-sep" aria-hidden="true"> ·</span>'
      : '';
    return `<span class="hero__release-item">${escapeHtml(part)}${separator}</span>`;
  }).join(' ');
}

const RELEASE_MARKUP = /^<span class="hero__release-item">[^<]+<span class="hero__release-sep" aria-hidden="true"> ·<\/span><\/span> <span class="hero__release-item">[^<]+<span class="hero__release-sep" aria-hidden="true"> ·<\/span><\/span> <span class="hero__release-item">[^<]+<\/span>$/;

export function bakeHtml(html, markup) {
  const source = String(html || '');
  const start = source.indexOf(START);
  const end = source.indexOf(END);
  if (start === -1 || end === -1 || end < start) {
    throw new Error('release fallback markers are missing from web/index.html');
  }
  const value = String(markup || '').trim();
  if (!value || /unavailable/i.test(value)) {
    throw new Error('release fallback text is empty or unavailable');
  }
  if (!RELEASE_MARKUP.test(value)) {
    throw new Error('release fallback markup must have three grouped spans with dots inside the first two');
  }
  return source.slice(0, start + START.length) + value + source.slice(end);
}

export async function readLatestRelease({ token = '', fetchImpl = fetch } = {}) {
  const errors = [];
  try {
    const headers = {
      accept: 'application/vnd.github+json',
      'user-agent': 'gamehours-release-baker',
      'x-github-api-version': '2022-11-28',
    };
    if (token) headers.authorization = `Bearer ${token}`;
    const res = await fetchImpl(API, { headers, signal: AbortSignal.timeout(8000) });
    if (!res.ok) throw new Error(`api ${res.status}`);
    const data = await res.json();
    if (!releaseText(data)) throw new Error('api shape');
    return data;
  } catch (error) {
    errors.push(`api: ${error && error.message}`);
  }
  try {
    const res = await fetchImpl(FEED, {
      headers: { accept: 'application/atom+xml, application/xml;q=0.9, text/xml;q=0.8', 'user-agent': 'gamehours-release-baker' },
      signal: AbortSignal.timeout(8000),
    });
    if (!res.ok) throw new Error(`feed ${res.status}`);
    const data = parseReleaseFeed(await res.text());
    if (!data || !releaseText(data)) throw new Error('feed shape');
    return data;
  } catch (error) {
    errors.push(`feed: ${error && error.message}`);
  }
  throw new Error(errors.join('; '));
}

export async function bakeReleaseFile({ root = ROOT, token = '', fetchImpl = fetch, log = console.log } = {}) {
  const file = join(root, 'web', 'index.html');
  const jsonFile = join(root, 'web', 'release.json');
  const source = readFileSync(file, 'utf8');
  const previousJson = existsSync(jsonFile) ? readFileSync(jsonFile, 'utf8') : '';
  const release = await readLatestRelease({ token, fetchImpl });
  const text = releaseText(release);
  const markup = releaseMarkup(release);
  const updated = bakeHtml(source, markup);
  const payload = {
    ok: true,
    tag_name: String(release.tag_name).trim().slice(0, 100),
    published_at: String(release.published_at).trim(),
    body: String(release.body || '').slice(0, 20000),
    sha256: releaseAssetSha256(release),
  };
  const nextJson = `${JSON.stringify(payload)}\n`;
  if (updated !== source) writeFileSync(file, updated);
  if (nextJson !== previousJson) writeFileSync(jsonFile, nextJson);
  const changed = updated !== source || nextJson !== previousJson;
  log(`${changed ? 'Baked' : 'Unchanged'} home release fallback: ${text}`);
  return { text, markup, changed, release: payload };
}

async function main() {
  try {
    await bakeReleaseFile({ token: process.env.GH_TOKEN || process.env.GITHUB_TOKEN || '' });
  } catch (error) {
    // Keep the already committed real fallback when GitHub cannot be read.
    console.warn(`Could not refresh the baked release fallback; kept the current fallback. ${error.message}`);
  }
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await main();
}
