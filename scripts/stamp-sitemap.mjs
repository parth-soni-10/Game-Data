#!/usr/bin/env node
// Stamp web/sitemap.xml lastmod dates from the build history.
//
// Each public URL gets the UTC date of the last non-merge commit that changed
// its page file. Merge commits are skipped so a pull request keeps the date of
// the commit that changed the page, on the branch and after merge.
//
// Run `node scripts/stamp-sitemap.mjs` to write the dates.
// Run `node scripts/stamp-sitemap.mjs --check` to fail when a date is stale.

import { execFileSync } from 'node:child_process';
import { readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = fileURLToPath(new URL('..', import.meta.url));

// Keep this list in step with the public URLs in web/sitemap.xml.
// The login, dashboard, 404 and API paths stay out: they are noindex.
export const SITEMAP_PAGES = [
  { loc: 'https://gamehours.pages.dev/', file: 'web/index.html' },
  { loc: 'https://gamehours.pages.dev/about', file: 'web/about.html' },
  { loc: 'https://gamehours.pages.dev/help/why-is-my-playtime-wrong', file: 'web/help/why-is-my-playtime-wrong.html' },
  { loc: 'https://gamehours.pages.dev/help/what-leaves-my-pc', file: 'web/help/what-leaves-my-pc.html' },
  { loc: 'https://gamehours.pages.dev/help', file: 'web/help.html' },
  { loc: 'https://gamehours.pages.dev/help/export', file: 'web/help/export.html' },
  { loc: 'https://gamehours.pages.dev/help/web-dashboard', file: 'web/help/web-dashboard.html' },
  { loc: 'https://gamehours.pages.dev/help/pairing', file: 'web/help/pairing.html' },
  { loc: 'https://gamehours.pages.dev/help/updates', file: 'web/help/updates.html' },
  { loc: 'https://gamehours.pages.dev/contact', file: 'web/contact.html' },
  { loc: 'https://gamehours.pages.dev/privacy', file: 'web/privacy.html' },
  { loc: 'https://gamehours.pages.dev/leaderboard', file: 'web/leaderboard.html' },
  { loc: 'https://gamehours.pages.dev/changelog', file: 'web/changelog.html' },
  { loc: 'https://gamehours.pages.dev/releases', file: 'web/releases.html' },
  { loc: 'https://gamehours.pages.dev/how-detection-works', file: 'web/how-detection-works.html' },
  { loc: 'https://gamehours.pages.dev/open-source', file: 'web/open-source.html' },
  { loc: 'https://gamehours.pages.dev/steam-backlog-calculator', file: 'web/steam-backlog-calculator.html' },
  { loc: 'https://gamehours.pages.dev/burn-rate-calculator', file: 'web/burn-rate-calculator.html' },
  { loc: 'https://gamehours.pages.dev/compare', file: 'web/compare.html' },
  { loc: 'https://gamehours.pages.dev/alternatives', file: 'web/alternatives.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/playnite', file: 'web/alternatives/playnite.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/playcounter', file: 'web/alternatives/playcounter.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/vaultime', file: 'web/alternatives/vaultime.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/moth', file: 'web/alternatives/moth.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/kibby', file: 'web/alternatives/kibby.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/altair-play', file: 'web/alternatives/altair-play.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/game-library', file: 'web/alternatives/game-library.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/pyroblast', file: 'web/alternatives/pyroblast.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/gametrack', file: 'web/alternatives/gametrack.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/gamelog', file: 'web/alternatives/gamelog.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/gameshard', file: 'web/alternatives/gameshard.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/exophase', file: 'web/alternatives/exophase.html' },
  { loc: 'https://gamehours.pages.dev/alternatives/timeplayed', file: 'web/alternatives/timeplayed.html' },
  { loc: 'https://gamehours.pages.dev/guides', file: 'web/guides.html' },
  { loc: 'https://gamehours.pages.dev/guides/how-to-track-playtime-on-windows', file: 'web/guides/how-to-track-playtime-on-windows.html' },
  { loc: 'https://gamehours.pages.dev/guides/steam-playtime-is-wrong', file: 'web/guides/steam-playtime-is-wrong.html' },
  { loc: 'https://gamehours.pages.dev/guides/game-hours-vs-steam-hours', file: 'web/guides/game-hours-vs-steam-hours.html' },
  { loc: 'https://gamehours.pages.dev/profile', file: 'web/profile.html' },
  { loc: 'https://gamehours.pages.dev/status', file: 'web/status.html' },
  { loc: 'https://gamehours.pages.dev/demo', file: 'web/demo.html' },
  { loc: 'https://gamehours.pages.dev/press', file: 'web/press.html' },
];

export function sitemapDates(xml) {
  return [...xml.matchAll(/<lastmod>([^<]*)<\/lastmod>/g)].map((match) => match[1]);
}

export function commitDate(root, file) {
  const raw = execFileSync('git', ['log', '-1', '--no-merges', '--format=%cI', '--', file], {
    cwd: root,
    encoding: 'utf8',
  }).trim();
  if (!raw) throw new Error(`no commit date found for ${file}`);
  const date = new Date(raw);
  if (Number.isNaN(date.getTime())) throw new Error(`bad commit date for ${file}: ${raw}`);
  return date.toISOString().slice(0, 10);
}

export function stampSitemap(xml, dateFor) {
  const blocks = [...xml.matchAll(/<url>[\s\S]*?<\/url>/g)];
  const locs = blocks.map((match) => match[0].match(/<loc>([^<]+)<\/loc>/)?.[1]);
  const expected = SITEMAP_PAGES.map((page) => page.loc);
  if (JSON.stringify(locs) !== JSON.stringify(expected)) {
    throw new Error(`sitemap URLs must be exactly: ${expected.join(', ')}`);
  }
  const pages = new Map(SITEMAP_PAGES.map((page) => [page.loc, page.file]));
  let out = '';
  let last = 0;
  for (const match of blocks) {
    const block = match[0];
    const loc = block.match(/<loc>([^<]+)<\/loc>/)[1];
    const date = dateFor(pages.get(loc));
    if (
      !/^\d{4}-\d{2}-\d{2}$/.test(date) ||
      new Date(`${date}T00:00:00Z`).toISOString().slice(0, 10) !== date
    ) {
      throw new Error(`bad sitemap date for ${loc}: ${date}`);
    }
    const updated = /<lastmod>[^<]*<\/lastmod>/.test(block)
      ? block.replace(/<lastmod>[^<]*<\/lastmod>/, `<lastmod>${date}</lastmod>`)
      : block.replace('</url>', `  <lastmod>${date}</lastmod>\n  </url>`);
    out += xml.slice(last, match.index) + updated;
    last = match.index + block.length;
  }
  return out + xml.slice(last);
}

export function stampSitemapFile({ root = ROOT, check = false } = {}) {
  const file = join(root, 'web', 'sitemap.xml');
  const source = readFileSync(file, 'utf8');
  const updated = stampSitemap(source, (pageFile) => commitDate(root, pageFile));
  const dates = sitemapDates(updated);
  if (updated === source) return { ok: true, changed: false, dates };
  if (check) return { ok: false, changed: true, dates };
  writeFileSync(file, updated);
  return { ok: true, changed: true, dates };
}

function parseArgs(argv) {
  const options = { root: ROOT, check: false };
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === '--check') options.check = true;
    else if (argv[i] === '--root') options.root = argv[(i += 1)];
    else throw new Error(`unknown argument: ${argv[i]}`);
  }
  return options;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const options = parseArgs(process.argv.slice(2));
  const result = stampSitemapFile(options);
  if (!result.ok) {
    console.error(
      `web/sitemap.xml dates are stale. Run: node scripts/stamp-sitemap.mjs (expected ${result.dates.join(', ')})`,
    );
    process.exit(1);
  }
  console.log(`sitemap.xml lastmod ${result.dates.join(', ')}${result.changed ? ' (written)' : ''}`);
}
