#!/usr/bin/env node
// Build the RSS feed for the changelog from the real GitHub releases.
// Run with a token to avoid the unauthenticated API limit:
//   GITHUB_TOKEN=... node scripts/bake-feed.mjs
import { writeFileSync } from 'node:fs';
import { fileURLToPath, pathToFileURL } from 'node:url';

const API = 'https://api.github.com/repos/parth-soni-10/Game-Data/releases?per_page=10';
const OUT = fileURLToPath(new URL('../web/changelog.xml', import.meta.url));
const SITE = 'https://gamehours.pages.dev';
const FEED = `${SITE}/changelog.xml`;

export function escapeXml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

function rfc822(value) {
  const date = new Date(value);
  return Number.isNaN(date.getTime()) ? new Date(0).toUTCString() : date.toUTCString();
}

export function renderFeed(releases) {
  const rows = (Array.isArray(releases) ? releases : [])
    .filter((release) => release && typeof release.tag_name === 'string' && release.tag_name.trim())
    .filter((release) => !Number.isNaN(new Date(release.published_at || '').getTime()))
    .sort((a, b) => new Date(b.published_at) - new Date(a.published_at))
    .slice(0, 10);
  const last = rows[0] ? rfc822(rows[0].published_at) : new Date(0).toUTCString();
  const items = rows.map((release) => {
    const tag = release.tag_name.trim();
    const link = typeof release.html_url === 'string' && /^https:\/\/github\.com\//.test(release.html_url)
      ? release.html_url
      : `https://github.com/parth-soni-10/Game-Data/releases/tag/${encodeURIComponent(tag)}`;
    const title = `Game Hours ${tag}`;
    const body = String(release.body || '').trim();
    return [
      '    <item>',
      `      <title>${escapeXml(title)}</title>`,
      `      <link>${escapeXml(link)}</link>`,
      `      <guid isPermaLink="true">${escapeXml(link)}</guid>`,
      `      <pubDate>${rfc822(release.published_at)}</pubDate>`,
      `      <description>${escapeXml(body)}</description>`,
      '    </item>',
    ].join('\n');
  }).join('\n');
  return [
    '<?xml version="1.0" encoding="UTF-8"?>',
    '<rss version="2.0">',
    '  <channel>',
    '    <title>Game Hours releases</title>',
    `    <link>${SITE}/changelog</link>`,
    '    <description>Game Hours app releases and their real changelog notes.</description>',
    '    <language>en</language>',
    `    <lastBuildDate>${last}</lastBuildDate>`,
    `    <atom:link xmlns:atom="http://www.w3.org/2005/Atom" href="${FEED}" rel="self" type="application/rss+xml"/>`,
    items,
    '  </channel>',
    '</rss>',
    '',
  ].filter(Boolean).join('\n');
}

export async function readReleases({ token = '', fetchImpl = fetch } = {}) {
  const headers = {
    accept: 'application/vnd.github+json',
    'user-agent': 'gamehours-feed-baker',
    'x-github-api-version': '2022-11-28',
  };
  if (token) headers.authorization = `Bearer ${token}`;
  const res = await fetchImpl(API, { headers, signal: AbortSignal.timeout(10000) });
  if (!res.ok) throw new Error(`GitHub releases API answered HTTP ${res.status}`);
  const rows = await res.json();
  if (!Array.isArray(rows) || rows.length === 0) throw new Error('GitHub releases API returned no releases');
  return rows;
}

async function main() {
  const token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN || '';
  const releases = await readReleases({ token });
  const xml = renderFeed(releases);
  writeFileSync(OUT, xml);
  console.log(`changelog.xml updated with ${releases.length} releases`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((error) => {
    console.error(error && error.message ? error.message : error);
    process.exitCode = 1;
  });
}
