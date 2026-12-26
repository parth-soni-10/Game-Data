#!/usr/bin/env node
// Bake the real GitHub releases into web/changelog.html between the fallback
// markers. The page still fetches /api/releases on every load; this baked list
// is what stays visible when GitHub cannot be reached or JavaScript is off.
//
// Run with a token to avoid the unauthenticated API limit:
//   GITHUB_TOKEN=... node web/tools/bake-changelog.mjs
// Run with --check to fail when the baked list differs from GitHub.

import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { fetchGitHubReleases } from '../functions/api/releases.js';
import { renderReleaseList } from '../js/changelog.js';

const START = '<!-- changelog-fallback:start -->';
const END = '<!-- changelog-fallback:end -->';
const INDENT = '            ';
const file = fileURLToPath(new URL('../changelog.html', import.meta.url));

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
  const changed = updated !== source;
  if (check) {
    if (changed) {
      console.error('changelog fallback is stale. Run: node web/tools/bake-changelog.mjs');
      process.exitCode = 1;
    } else {
      console.log(`changelog fallback is current (${releases.length} releases)`);
    }
    return;
  }
  if (changed) writeFileSync(file, updated);
  console.log(`changelog fallback ${changed ? 'updated' : 'unchanged'} (${releases.length} releases: ${releases.map((release) => release.tag).join(', ')})`);
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  main().catch((error) => {
    console.error(error && error.message ? error.message : error);
    process.exitCode = 1;
  });
}
