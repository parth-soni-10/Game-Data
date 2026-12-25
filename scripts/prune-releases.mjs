// Keeps the newest five GitHub releases plus any protected tags and deletes
// the rest, with their assets. The release workflow runs this after each
// release with the built-in token:
//   node scripts/prune-releases.mjs --keep 5 --protect-tag "$env:TAG"
// Pass --protect-tag more than once to keep each listed release (for example
// the build baked into the site, the latest release the site links to and the
// build just made). Run it by hand with a token:
//   GH_TOKEN=... node scripts/prune-releases.mjs --repo owner/name --keep 5
// A dry run prints what would be deleted and deletes nothing: add --dry-run.
// Draft releases are left alone. Deleting a release also deletes its assets;
// the git tag stays.

import { pathToFileURL } from 'node:url';

const API = 'https://api.github.com';
const PAGE_SIZE = 100;

function parseArgs(argv) {
  const options = { keep: 5, protectTags: [], dryRun: false, repo: '' };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--dry-run') options.dryRun = true;
    else if (arg === '--keep') options.keep = Number(argv[++i]);
    else if (arg === '--protect-tag') {
      for (const tag of String(argv[++i] ?? '').split(',')) {
        if (tag.trim()) options.protectTags.push(tag.trim());
      }
    }
    else if (arg === '--repo') options.repo = String(argv[++i] ?? '');
    else throw new Error(`Unknown option: ${arg}`);
  }
  if (!Number.isInteger(options.keep) || options.keep < 1) {
    throw new Error('--keep must be a whole number of 1 or more');
  }
  return options;
}

export function protectedTagsOf({ protectTag = '', protectTags = [] } = {}) {
  const tags = new Set();
  for (const value of [protectTag, ...(Array.isArray(protectTags) ? protectTags : [protectTags])]) {
    for (const tag of String(value || '').split(',')) {
      const trimmed = tag.trim();
      if (trimmed) tags.add(trimmed);
    }
  }
  return tags;
}

export function chooseReleases(releases, { keep = 5, protectTag = '', protectTags = [] } = {}) {
  const live = releases.filter((release) => release && !release.draft);
  live.sort((a, b) => {
    const aTime = Date.parse(a.published_at || a.created_at || '') || 0;
    const bTime = Date.parse(b.published_at || b.created_at || '') || 0;
    if (aTime !== bTime) return bTime - aTime;
    return Number(b.id) - Number(a.id);
  });
  const keepIds = new Set(live.slice(0, keep).map((release) => release.id));
  const wanted = protectedTagsOf({ protectTag, protectTags });
  for (const release of live) {
    if (wanted.has(release.tag_name)) keepIds.add(release.id);
  }
  return {
    kept: live.filter((release) => keepIds.has(release.id)),
    removed: live.filter((release) => !keepIds.has(release.id)),
  };
}

async function request(fetchImpl, token, path, init = {}) {
  return fetchImpl(`${API}${path}`, {
    ...init,
    headers: {
      accept: 'application/vnd.github+json',
      authorization: `Bearer ${token}`,
      'x-github-api-version': '2022-11-28',
      'user-agent': 'gamehours-release-pruner',
      ...(init.headers || {}),
    },
  });
}

export async function listReleases({ repo, token, fetchImpl = fetch }) {
  const all = [];
  for (let page = 1; ; page += 1) {
    const res = await request(fetchImpl, token, `/repos/${repo}/releases?per_page=${PAGE_SIZE}&page=${page}`);
    if (!res.ok) throw new Error(`List releases failed: HTTP ${res.status}`);
    const batch = await res.json();
    if (!Array.isArray(batch)) throw new Error('List releases returned bad data');
    all.push(...batch);
    if (batch.length < PAGE_SIZE) break;
  }
  return all;
}

function assetsOf(release) {
  const assets = Array.isArray(release.assets) ? release.assets : [];
  return {
    count: assets.length,
    bytes: assets.reduce((sum, asset) => sum + (Number(asset && asset.size) || 0), 0),
  };
}

export async function pruneReleases({
  repo,
  token,
  keep = 5,
  protectTag = '',
  protectTags = [],
  dryRun = false,
  fetchImpl = fetch,
  log = console.log,
}) {
  if (!repo) throw new Error('Missing repository (owner/name)');
  if (!token) throw new Error('Missing GitHub token');
  const releases = await listReleases({ repo, token, fetchImpl });
  const { kept, removed } = chooseReleases(releases, { keep, protectTag, protectTags });
  let assetsRemoved = 0;
  let bytesFreed = 0;
  for (const release of removed) {
    const assets = assetsOf(release);
    const label = release.tag_name || `release ${release.id}`;
    if (dryRun) {
      log(`Would delete ${label} (${assets.count} assets, ${(assets.bytes / 1048576).toFixed(2)} MB)`);
    } else {
      const res = await request(fetchImpl, token, `/repos/${repo}/releases/${release.id}`, { method: 'DELETE' });
      if (!res.ok && res.status !== 404) {
        throw new Error(`Delete ${label} failed: HTTP ${res.status}`);
      }
      log(`Deleted ${label} (${assets.count} assets, ${(assets.bytes / 1048576).toFixed(2)} MB)`);
    }
    assetsRemoved += assets.count;
    bytesFreed += assets.bytes;
  }
  const keptTags = kept.map((release) => release.tag_name).join(', ');
  log(
    `${dryRun ? 'Would remove' : 'Removed'} ${removed.length} releases, ${assetsRemoved} assets, ` +
      `${(bytesFreed / 1048576).toFixed(2)} MB. Kept ${kept.length}: ${keptTags}`,
  );
  return { removed, kept, assetsRemoved, bytesFreed, dryRun };
}

async function main() {
  const options = parseArgs(process.argv.slice(2));
  const token = process.env.GH_TOKEN || process.env.GITHUB_TOKEN || '';
  const repo = options.repo || process.env.GITHUB_REPOSITORY || '';
  await pruneReleases({
    repo,
    token,
    keep: options.keep,
    protectTags: options.protectTags,
    dryRun: options.dryRun,
  });
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main().catch((error) => {
    console.error(error.message);
    process.exitCode = 1;
  });
}
