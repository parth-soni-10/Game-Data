#!/usr/bin/env node
// Bake the real GitHub releases into web/changelog.html between the fallback
// markers. It also writes web/releases.json for /api/releases, so the public
// API does not depend on the shared unauthenticated GitHub API limit.
//
// Run with a token to avoid the unauthenticated API limit:
//   GITHUB_TOKEN=... node web/tools/bake-changelog.mjs
// Run with --check to fail when either baked file differs from GitHub.

import { existsSync, readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { fetchGitHubReleases } from '../functions/api/releases.js';
import { renderReleaseList } from '../js/changelog.js';

const START = '<!-- changelog-fallback:start -->';
const END = '<!-- changelog-fallback:end -->';
const INDENT = '            ';
const file = fileURLToPath(new URL('../changelog.html', import.meta.url));
const releasesFile = fileURLToPath(new URL('../releases.json', import.meta.url));

export function bakeReleasesJson(releases) {
  return `${JSON.stringify({ ok: true, releases }, null, 2)}\n`;
}

export function replaceFallback(source, releases) {
  const start = source.indexOf(START);
  const end = source.indexOf(END);
  if (start === -1 || end === -1 || end < start) {
    throw new Error('changelog fallback markers are missing or out of order');
  }
  const markup = renderReleaseList(releases);
  if (!markup.trim()) throw new Error('cannot bake an empty release list');
  const indented = markup.split('\n').map((line) => `${INDENT}${line}`).join('\n');
  return `${source.slice(0, start + START.length)}\n${indented}\n${INDENT}${source.slice(end)}`;
}

export function fetchBakedReleases({ token = '' } = {}) {
  return fetchGitHubReleases({ token });
}

async function main() {
  const check = process.argv.includes('--check');
  const token = process.env.GITHUB_TOKEN || process.env.GH_TOKEN || '';
  const releases = await fetchBakedReleases({ token });
  const source = readFileSync(file, 'utf8');
  const updated = replaceFallback(source, releases);
  const previousReleases = existsSync(releasesFile) ? readFileSync(releasesFile, 'utf8') : '';
  const nextReleases = bakeReleasesJson(releases);
  const changed = updated !== source || nextReleases !== previousReleases;
  if (check) {
    if (changed) {
      console.error('changelog fallback or releases.json is stale. Run: node web/tools/bake-changelog.mjs');
      process.exitCode = 1;
    } else {
      console.log(`changelog fallback and releases.json are current (${releases.length} releases)`);
    }
    return;
  }
  if (updated !== source) writeFileSync(file, updated);
  if (nextReleases !== previousReleases) writeFileSync(releasesFile, nextReleases);
  console.log(`changelog fallback and releases.json ${changed ? 'updated' : 'unchanged'} (${releases.length} releases: ${releases.map((release) => release.tag).join(', ')})`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  main().catch((error) => {
    console.error(error && error.message ? error.message : error);
    process.exitCode = 1;
  });
}
