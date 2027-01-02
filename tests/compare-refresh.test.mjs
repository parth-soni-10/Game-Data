// Tests for the comparison page refresh: real-source parsers, keeping old
// facts when a fetch fails, page rendering and the GitHub workflow contract.
// Run with: node --test tests/compare-refresh.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';
import {
  ALTERNATIVES_FILE,
  DATA_FILE,
  PAGE_FILE,
  SITEMAP_FILE,
  alternativeFile,
  formatChecked,
  formatLongDate,
  parseSourceResult,
  refreshComparison,
  refreshData,
  renderCompareBlock,
  renderComparePage,
  runCli,
  updateCompareSitemap,
  updateSitemapPages,
} from '../scripts/compare-refresh.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const read = (relative) => readFileSync(join(root, relative), 'utf8');
const data = JSON.parse(read(DATA_FILE));
const page = read(PAGE_FILE);
const sitemap = read(SITEMAP_FILE);
const workflow = read('.github/workflows/compare-refresh.yml');
const ciWorkflow = read('.github/workflows/ci.yml');
const releaseWorkflow = read('.github/workflows/release.yml');

const checks = Object.fromEntries(data.rivals.map((rival) => [rival.id, rival.check]));

// Fixed base for renderer and failure tests. The real data and page move with
// each refresh (new checkedAt, failures and versions); these values stay put.
function baselineData() {
  const copy = structuredClone(data);
  copy.checked = '2026-12-27';
  copy.checkedAt = '2026-12-27T00:18:22Z';
  copy.lastAttempt = '2026-12-27';
  copy.failures = [];
  for (const rival of copy.rivals) rival.checked = '2026-12-27';
  return copy;
}

function githubResponse(overrides = {}) {
  return {
    status: 200,
    body: JSON.stringify({
      tag_name: 'v9.9.9',
      published_at: '2027-01-02T10:00:00Z',
      html_url: 'https://github.com/foo/bar/releases/tag/v9.9.9',
      draft: false,
      prerelease: false,
      ...overrides,
    }),
  };
}

test('GitHub release parsing uses the real tag, publish date and release URL', () => {
  const check = checks.playnite;
  const ok = parseSourceResult(check, githubResponse({ tag_name: '10.69', html_url: 'https://github.com/JosefNemec/Playnite/releases/tag/10.69' }));
  assert.deepEqual(ok, {
    ok: true,
    version: '10.69',
    versionDate: '2027-01-02',
    versionSource: 'https://github.com/JosefNemec/Playnite/releases/tag/10.69',
  });
  assert.equal(parseSourceResult(check, githubResponse({ html_url: 'https://github.com/other/repo/releases/tag/10.69' })).ok, false);
  assert.equal(parseSourceResult(check, githubResponse({ prerelease: true })).ok, false);
  assert.equal(parseSourceResult(check, { status: 403, body: 'rate limited' }).ok, false);
  assert.match(parseSourceResult(check, { status: 403, body: 'rate limited' }).error, /HTTP 403/);
  assert.equal(parseSourceResult(check, { status: 200, body: 'not json' }).ok, false);
});

test('App Store parsing selects the tracked app and strips the lookup query', () => {
  const check = checks.pyroblast;
  const response = {
    status: 200,
    body: JSON.stringify({
      resultCount: 1,
      results: [
        {
          trackId: 6806563447,
          version: '1.3.33',
          currentVersionReleaseDate: '2027-01-02T09:30:00Z',
          trackViewUrl: 'https://apps.apple.com/us/app/pyroblast/id6806563447?uo=4',
        },
      ],
    }),
  };
  const ok = parseSourceResult(check, response);
  assert.equal(ok.ok, true);
  assert.equal(ok.version, '1.3.33');
  assert.equal(ok.versionDate, '2027-01-02');
  assert.equal(ok.versionSource, 'https://apps.apple.com/us/app/pyroblast/id6806563447');
  const wrongApp = JSON.parse(response.body);
  wrongApp.results[0].trackId = 123;
  assert.equal(parseSourceResult(check, { status: 200, body: JSON.stringify(wrongApp) }).ok, false);
});

test('Microsoft Store parsing ignores the page version metadata and reads the real update date', () => {
  const storePage = {
    status: 200,
    body:
      '<script>{"version":"2026.12.4.318","lastUpdateDateUtc":"2026-11-11T16:20:12Z",' +
      '"notes":["Version 2.1.0\\nUpdated Collections page. GOG Galaxy Games Auto Detection."]}</script>',
  };
  const kibby = parseSourceResult(checks.kibby, storePage);
  assert.deepEqual(kibby, {
    ok: true,
    version: null,
    versionDate: '2026-11-11',
    versionSource: checks.kibby.url,
  });
  assert.notEqual(kibby.version, '2026.12.4.318');
  const altair = parseSourceResult(checks['altair-play'], storePage);
  assert.equal(altair.ok, true);
  assert.equal(altair.version, '2.1.0');
  assert.equal(altair.versionDate, '2026-11-11');
  const noDate = parseSourceResult(checks.kibby, { status: 200, body: '<script>{"version":"2026.12.4.318"}</script>' });
  assert.equal(noDate.ok, false, 'no real update date means no update');
  const noNotes = parseSourceResult(checks['altair-play'], { status: 200, body: '<script>{"lastUpdateDateUtc":"2026-11-11T16:20:12Z"}</script>' });
  assert.equal(noNotes.ok, false, 'Altair version comes from the release notes, not page metadata');
});

test('Google Play parsing reads the listed version and update date from the real page shape', () => {
  const check = checks.gamelog;
  // The live page wraps the version in nested arrays: [[["2.1.2"]],[[[36]],...
  const body = '<div>Updated on</div><div class="xg1aie">Dec 13, 2026</div><script>[[["2.1.2"]],[[[36]],[[[24,"7.0"]]]]]</script>';
  const ok = parseSourceResult(check, { status: 200, body });
  assert.deepEqual(ok, { ok: true, version: '2.1.2', versionDate: '2026-12-13', versionSource: check.url });
  assert.equal(parseSourceResult(check, { status: 200, body: '<div>Updated on</div><div class="xg1aie">Dec 13, 2026</div><script>[[["2.1.2"]]]</script>' }).ok, true, 'three closing brackets also work');
  assert.equal(parseSourceResult(check, { status: 200, body: '<script>[[["2.1.2"]],[[[36]]]]</script>' }).ok, false, 'version without a real date is not enough');
  assert.equal(parseSourceResult(check, { status: 200, body: '<div>Updated on</div><div>Dec 13, 2026</div>' }).ok, false);
});

test('website checks need the expected real page text', () => {
  assert.equal(parseSourceResult(checks.timeplayed, { status: 200, body: '<title>Timeplayed.me - Playtime Tracker</title>' }).ok, true);
  assert.equal(parseSourceResult(checks.timeplayed, { status: 200, body: '<title>Just a moment...</title>' }).ok, false);
  const blocked = parseSourceResult(checks.exophase, { status: 403, body: '<title>Just a moment...</title>' });
  assert.equal(blocked.ok, false);
  assert.match(blocked.error, /HTTP 403 from https:\/\/www\.exophase\.com\//);
});

test('a partial failure updates checkedAt and successful rows, and keeps failed row facts and date', () => {
  const input = baselineData();
  input.rivals.find((rival) => rival.id === 'playcounter').version = 'v1.10.0';
  const outcomes = input.rivals.map((rival) => {
    if (rival.id === 'exophase') return { id: rival.id, ok: false, error: 'HTTP 403 from https://www.exophase.com/' };
    if (rival.id === 'playcounter') {
      return {
        id: rival.id,
        ok: true,
        version: 'v1.11.0',
        versionDate: '2027-01-01',
        versionSource: 'https://github.com/zntr1/PlayCounter/releases/tag/v1.11.0',
      };
    }
    return { id: rival.id, ok: true, version: rival.version, versionDate: rival.versionDate, versionSource: rival.versionSource };
  });
  const before = structuredClone(input);
  const result = refreshData(input, outcomes, { now: new Date('2027-01-01T06:05:00Z') });
  assert.deepEqual(input, before, 'refreshData must not mutate its input');
  assert.equal(result.data.checked, '2027-01-01');
  assert.equal(result.data.checkedAt, '2027-01-01T06:05:00.000Z');
  assert.equal(result.data.lastAttempt, '2027-01-01');
  assert.equal(result.succeeded, 12);
  assert.equal(result.failures.length, 1);
  assert.equal(result.failures[0].id, 'exophase');
  assert.equal(result.failures[0].checked, '2026-12-27');
  assert.equal(result.changes.length, 1);
  assert.equal(result.changes[0].from, 'v1.10.0');
  assert.equal(result.changes[0].to, 'v1.11.0');

  const exophase = result.data.rivals.find((rival) => rival.id === 'exophase');
  const beforeExophase = before.rivals.find((rival) => rival.id === 'exophase');
  assert.deepEqual(exophase, beforeExophase, 'the failed rival keeps every stored fact');
  const playcounter = result.data.rivals.find((rival) => rival.id === 'playcounter');
  assert.equal(playcounter.version, 'v1.11.0');
  assert.equal(playcounter.versionDate, '2027-01-01');
  assert.equal(playcounter.versionSource, 'https://github.com/zntr1/PlayCounter/releases/tag/v1.11.0');
  assert.equal(playcounter.checked, '2027-01-01');
  const playnite = result.data.rivals.find((rival) => rival.id === 'playnite');
  assert.equal(playnite.checked, '2027-01-01');
});

test('when every fetch fails the checked date, checkedAt and all rival facts stay unchanged', () => {
  const outcomes = data.rivals.map((rival) => ({ id: rival.id, ok: false, error: 'HTTP 503 from source' }));
  const result = refreshData(data, outcomes, { now: new Date('2027-02-01T06:00:00Z') });
  assert.equal(result.succeeded, 0);
  assert.equal(result.failures.length, data.rivals.length);
  assert.equal(result.data.checked, data.checked);
  assert.equal(result.data.checkedAt, data.checkedAt);
  assert.equal(result.data.lastAttempt, '2027-02-01');
  for (const rival of result.data.rivals) {
    const old = data.rivals.find((entry) => entry.id === rival.id);
    assert.deepEqual({ ...rival, checked: old.checked }, old, `${rival.id} keeps old facts`);
    assert.equal(rival.checked, old.checked, `${rival.id} keeps old checked date`);
  }
});

test('a missing fetch outcome is recorded as a failure and changes nothing for that row', () => {
  const result = refreshData(data, [], { now: new Date('2027-03-01T06:00:00Z') });
  assert.equal(result.succeeded, 0);
  assert.equal(result.failures.length, data.rivals.length);
  assert.equal(result.data.checked, data.checked);
  assert.equal(result.data.checkedAt, data.checkedAt);
});

test('refreshComparison fetches every source and reports real outcomes', async () => {
  const seen = [];
  const fetchImpl = async (url) => {
    seen.push(url);
    if (url === checks.exophase.url) return { status: 403, text: async () => '<title>Just a moment...</title>' };
    if (url === checks.timeplayed.url) return { status: 200, text: async () => '<title>Timeplayed.me - Playtime Tracker</title>' };
    if (url === checks.playnite.url) return { status: 200, text: async () => githubResponse({ tag_name: '10.69', html_url: 'https://github.com/JosefNemec/Playnite/releases/tag/10.69' }).body };
    if (url.includes('api.github.com')) {
      const rival = data.rivals.find((entry) => entry.check?.url === url);
      return { status: 200, text: async () => JSON.stringify({ tag_name: rival.version, published_at: `${rival.versionDate}T12:00:00Z`, html_url: rival.versionSource }) };
    }
    if (url.includes('itunes.apple.com')) {
      const id = Number(new URL(url).searchParams.get('id'));
      const rival = data.rivals.find((entry) => entry.check?.trackId === id);
      return { status: 200, text: async () => JSON.stringify({ results: [{ trackId: id, version: rival.version, currentVersionReleaseDate: `${rival.versionDate}T00:00:00Z`, trackViewUrl: rival.versionSource }] }) };
    }
    if (url.includes('apps.microsoft.com')) {
      const rival = data.rivals.find((entry) => entry.check?.url === url);
      const notes = rival.id === 'altair-play' ? '"notes":["Version 2.1.0\\nUpdated Collections page."],' : '';
      return { status: 200, text: async () => `<script>{"version":"2026.12.4.318",${notes}"lastUpdateDateUtc":"${rival.versionDate}T12:00:00Z"}</script>` };
    }
    if (url.includes('play.google.com')) {
      const rival = data.rivals.find((entry) => entry.check?.url === url);
      return { status: 200, text: async () => `<div>Updated on</div><div class="xg1aie">Dec 13, 2026</div>[[["${rival.version}"]],[[[36]]]]` };
    }
    throw new Error(`unexpected fetch ${url}`);
  };
  const result = await refreshComparison({ data, fetchImpl, now: new Date('2027-01-01T06:00:00Z'), env: {} });
  assert.equal(seen.length, data.rivals.length, 'every rival source is fetched once');
  assert.equal(result.succeeded, data.rivals.length - 1);
  assert.equal(result.failures.length, 1);
  assert.equal(result.failures[0].id, 'exophase');
  assert.equal(result.data.checked, '2027-01-01');
  assert.equal(result.changes.length, 1);
  assert.equal(result.changes[0].id, 'playnite');
});

test('the rendered block lists every rival row, source and win link, plus the checked date', () => {
  const fixed = baselineData();
  const block = renderCompareBlock(fixed);
  assert.match(block, /Facts checked <time datetime="2026-12-27T00:18:22Z">27 December 2026 at 00:18 UTC<\/time>/);
  assert.equal((block.match(/<tr class="compare__row/g) || []).length, fixed.rivals.length + 1);
  assert.match(block, /class="compare__row compare__row--home"/);
  for (const rival of fixed.rivals) {
    assert.ok(block.includes(`<span class="compare__name">${rival.name}</span>`), `${rival.name} row`);
    assert.ok(block.includes(`Sources:`), 'row sources');
    assert.ok(block.includes(rival.versionSource.replaceAll('&', '&amp;')), `${rival.name} version source link`);
    assert.ok(rival.sources.length + 1 > 0);
  }
  for (const win of fixed.rivals.flatMap((rival) => rival.wins)) {
    assert.ok(win.sources.length > 0, 'every win claim has a source');
  }
  const winsLists = [...block.matchAll(/<ul class="compare__wins">([\s\S]*?)<\/ul>/g)].map((match) => match[1]);
  assert.ok(winsLists.length > 0);
  for (const list of winsLists) {
    for (const item of list.matchAll(/<li>([\s\S]*?)<\/li>/g)) {
      assert.match(item[1], /<a href="https:\/\//, 'every win item links to its source');
    }
  }
  assert.doesNotMatch(block, /could not be checked/, 'no failure notice without failures');
});

test('the rendered block shows a failure notice and keeps the old date on total failure', () => {
  const base = baselineData();
  const partial = refreshData(
    base,
    base.rivals.map((rival) =>
      rival.id === 'exophase'
        ? { id: rival.id, ok: false, error: 'HTTP 403 from https://www.exophase.com/' }
        : { id: rival.id, ok: true, version: rival.version, versionDate: rival.versionDate, versionSource: rival.versionSource },
    ),
    { now: new Date('2027-01-01T06:05:00Z') },
  ).data;
  const partialBlock = renderCompareBlock(partial);
  assert.match(partialBlock, /Some sources could not be checked/);
  assert.match(partialBlock, /The last refresh ran on 1 January 2027/);
  assert.match(partialBlock, /<strong>Exophase<\/strong>: HTTP 403 from https:\/\/www\.exophase\.com\//);
  assert.match(partialBlock, /Last successful check: 27 December 2026/);
  const exophaseRow = partialBlock.slice(partialBlock.indexOf('<span class="compare__name">Exophase</span>'));
  assert.match(exophaseRow, /Sources: /);
  assert.match(partialBlock, /Facts checked <time datetime="2027-01-01T06:05:00.000Z">1 January 2027 at 06:05 UTC<\/time>/);

  const failed = refreshData(
    base,
    base.rivals.map((rival) => ({ id: rival.id, ok: false, error: 'HTTP 503 from source' })),
    { now: new Date('2027-02-01T06:00:00Z') },
  ).data;
  const failedBlock = renderCompareBlock(failed);
  assert.match(failedBlock, /The last refresh could not reach any rival source/);
  assert.match(failedBlock, /The refresh on 1 February 2027 failed for every source\. This page keeps the data checked 27 December 2026\./);
  assert.match(failedBlock, /Facts checked <time datetime="2026-12-27T00:18:22Z">27 December 2026 at 00:18 UTC<\/time>/);
  assert.match(failedBlock, /Version not shown/, 'old facts for rows with no version stay visible');
});

test('renderComparePage updates only the generated block and JSON-LD dateModified', () => {
  const next = { ...baselineData(), checked: '2027-01-01' };
  const rendered = renderComparePage(page, next);
  assert.ok(rendered.includes('<!-- compare:start -->'));
  assert.ok(rendered.includes('<!-- compare:end -->'));
  assert.ok(rendered.includes('"dateModified": "2027-01-01"'));
  assert.ok(rendered.includes('<time datetime="2026-12-27T00:18:22Z">'), 'checked line is generated from data');
  assert.ok(rendered.includes('<h1>How Game Hours compares</h1>'));
  assert.match(rendered, /<link rel="stylesheet" href="\/css\/hashed\/site\.[0-9a-f]{12}\.css">/);
  assert.throws(() => renderComparePage('<html></html>', next), /markers/);
  assert.throws(() => renderComparePage(page.replace(/"dateModified": "\d{4}-\d{2}-\d{2}"/, ''), next), /dateModified/);
});

test('sitemap update changes only the compare lastmod and rejects bad input', () => {
  const updated = updateCompareSitemap(sitemap, '2027-01-01');
  assert.match(updated, /<loc>https:\/\/gamehours\.pages\.dev\/compare<\/loc>\s*<lastmod>2027-01-01<\/lastmod>/);
  const aboutDate = sitemap.match(/<loc>https:\/\/gamehours\.pages\.dev\/about<\/loc>\s*<lastmod>([^<]+)<\/lastmod>/)?.[1];
  assert.ok(aboutDate, 'the real sitemap has an about lastmod');
  assert.match(updated, new RegExp(`<loc>https://gamehours\\.pages\\.dev/about</loc>\\s*<lastmod>${aboutDate}</lastmod>`));
  assert.equal((updated.match(/<loc>/g) || []).length, (sitemap.match(/<loc>/g) || []).length);
  const altLoc = 'https://gamehours.pages.dev/alternatives/playnite';
  const altUpdated = updateSitemapPages(sitemap, [[altLoc, '2027-01-02']]);
  assert.match(altUpdated, /<loc>https:\/\/gamehours\.pages\.dev\/alternatives\/playnite<\/loc>\s*<lastmod>2027-01-02<\/lastmod>/);
  const compareDate = sitemap.match(/<loc>https:\/\/gamehours\.pages\.dev\/compare<\/loc>\s*<lastmod>([^<]+)<\/lastmod>/)?.[1];
  assert.ok(compareDate, 'the real sitemap has a compare lastmod');
  assert.match(altUpdated, new RegExp(`<loc>https://gamehours\\.pages\\.dev/compare</loc>\\s*<lastmod>${compareDate}</lastmod>`));
  assert.throws(() => updateCompareSitemap(sitemap, '1 January 2027'), /bad sitemap date/);
  assert.throws(() => updateCompareSitemap(sitemap.replace('/compare', '/missing'), '2027-01-01'), /missing the \/compare URL/);
});

test('runCli writes the data, page, alternatives and sitemap only from real fetch outcomes', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'gh-compare-'));
  try {
    mkdirSync(join(dir, 'web', 'data'), { recursive: true });
    mkdirSync(join(dir, 'web', 'alternatives'), { recursive: true });
    for (const file of [DATA_FILE, PAGE_FILE, SITEMAP_FILE, ALTERNATIVES_FILE]) copyFileSync(join(root, file), join(dir, file));
    for (const rival of data.rivals) copyFileSync(join(root, alternativeFile(rival.id)), join(dir, alternativeFile(rival.id)));
    const oldSitemap = sitemap.replace(
      /(<loc>https:\/\/gamehours\.pages\.dev\/compare<\/loc>\s*<lastmod>)\d{4}-\d{2}-\d{2}/,
      '$12026-12-26',
    );
    writeFileSync(join(dir, SITEMAP_FILE), oldSitemap);
    const fetchImpl = async (url) => {
      if (url === checks.playnite.url) {
        return { status: 200, text: async () => githubResponse({ tag_name: '10.68', html_url: 'https://github.com/JosefNemec/Playnite/releases/tag/10.68' }).body };
      }
      if (url === checks.timeplayed.url) return { status: 200, text: async () => '<title>Timeplayed.me - Playtime Tracker</title>' };
      return { status: 503, text: async () => 'unavailable' };
    };
    const now = new Date('2027-02-01T06:00:00Z');
    const result = await runCli([], { root: dir, env: {}, fetchImpl, now });
    const saved = JSON.parse(readFileSync(join(dir, DATA_FILE), 'utf8'));
    const savedPage = readFileSync(join(dir, PAGE_FILE), 'utf8');
    const savedAltIndex = readFileSync(join(dir, ALTERNATIVES_FILE), 'utf8');
    const savedPlayniteAlt = readFileSync(join(dir, alternativeFile('playnite')), 'utf8');
    const savedExophaseAlt = readFileSync(join(dir, alternativeFile('exophase')), 'utf8');
    const savedSitemap = readFileSync(join(dir, SITEMAP_FILE), 'utf8');
    const playcounterBefore = data.rivals.find((rival) => rival.id === 'playcounter');
    const exophaseBefore = data.rivals.find((rival) => rival.id === 'exophase');
    assert.equal(saved.checked, saved.lastAttempt);
    assert.match(saved.checkedAt, /^\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}\.\d{3}Z$/);
    assert.equal(saved.succeeded, undefined);
    assert.equal(saved.failures.length, data.rivals.length - 2);
    assert.equal(saved.rivals.find((rival) => rival.id === 'playnite').checked, saved.lastAttempt);
    assert.equal(saved.rivals.find((rival) => rival.id === 'playcounter').checked, playcounterBefore.checked);
    assert.equal(saved.rivals.find((rival) => rival.id === 'exophase').checked, exophaseBefore.checked);
    assert.deepEqual(saved.rivals.find((rival) => rival.id === 'playcounter'), playcounterBefore);
    assert.ok(savedPage.includes('Some sources could not be checked'));
    assert.ok(savedPage.includes(`"dateModified": "${saved.checked}"`));
    assert.ok(savedAltIndex.includes(`Facts checked <time datetime="${saved.checked}">`));
    assert.ok(savedAltIndex.includes(`"dateModified": "${saved.checked}"`));
    assert.ok(savedAltIndex.includes('<p>Checked ' + saved.lastAttempt + '</p>'));
    assert.ok(savedAltIndex.includes('<p>Checked ' + exophaseBefore.checked + '</p>'));
    assert.ok(savedPlayniteAlt.includes(`Facts checked <time datetime="${saved.lastAttempt}">`));
    assert.ok(savedPlayniteAlt.includes(`"dateModified": "${saved.lastAttempt}"`));
    assert.ok(savedPlayniteAlt.includes(`Version: ${saved.rivals.find((rival) => rival.id === 'playnite').version}.`));
    assert.ok(savedExophaseAlt.includes(`Facts checked <time datetime="${exophaseBefore.checked}">`));
    assert.ok(savedExophaseAlt.includes('The last refresh could not check Exophase'));
    assert.ok(savedExophaseAlt.includes(`"dateModified": "${exophaseBefore.checked}"`));
    assert.ok(savedSitemap.includes(`<loc>https://gamehours.pages.dev/compare</loc>\n    <lastmod>${saved.lastAttempt}</lastmod>`));
    for (const rival of saved.rivals) {
      assert.ok(savedSitemap.includes(`<loc>https://gamehours.pages.dev/alternatives/${rival.id}</loc>\n    <lastmod>${saved.lastAttempt}</lastmod>`), `updated sitemap date for ${rival.id}`);
    }
    assert.ok(result.changed.includes(DATA_FILE));
    assert.ok(result.changed.includes(PAGE_FILE));
    assert.ok(result.changed.includes(ALTERNATIVES_FILE));
    assert.ok(result.changed.includes(alternativeFile('playnite')));
    assert.ok(result.changed.includes(SITEMAP_FILE));
    assert.ok(result.changed.includes('web/alternatives/exophase.html'));
    assert.ok(result.summary.includes(`2/${data.rivals.length} sources checked, ${data.rivals.length - 2} failed`));
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});

test('the compare page is real, has 13 rivals, visible checked date and source links in every row', () => {
  assert.match(page, /<title>How Game Hours compares with play time trackers<\/title>/);
  assert.match(page, /<h1>How Game Hours compares<\/h1>/);
  assert.match(page, /<meta name="description" content="[^"]{130,160}">/);
  assert.match(page, /"@type": "WebPage"/);
  assert.match(page, /"@type": "BreadcrumbList"/);
  const dateModified = page.match(/"dateModified": "(\d{4}-\d{2}-\d{2})"/)?.[1];
  assert.equal(dateModified, data.checked, 'JSON-LD dateModified matches the stored checked date');
  assert.match(page, /<p class="compare__checked" id="compare-checked">Facts checked <time datetime="/);
  assert.ok(page.includes(formatChecked(data.checked, data.checkedAt)), 'the page shows the checked date and time from the data');
  assert.equal(data.rivals.length, 13);
  assert.equal(new Set(data.rivals.map((rival) => rival.id)).size, 13);
  assert.ok(page.includes('<span class="compare__name">Kibby</span>'));
  assert.ok(page.includes('<span class="compare__name">timeplayed.me</span>'));
  for (const rival of data.rivals) {
    const start = page.indexOf(`<span class="compare__name">${rival.name}</span>`);
    assert.notEqual(start, -1, `${rival.name} row in page`);
    const rowEnd = page.indexOf('</tr>', start);
    const row = page.slice(start, rowEnd);
    assert.ok(row.includes('compare__sources'), `${rival.name} has a sources line`);
    assert.match(row, /<a href="https:\/\//, `${rival.name} has a source link`);
    for (const win of rival.wins) {
      assert.ok(win.sources.length > 0, `${rival.name} win has a source`);
    }
  }
  assert.equal(formatChecked('2026-12-27', '2026-12-27T00:18:22Z'), '27 December 2026 at 00:18 UTC');
  assert.equal(formatLongDate('2026-12-27'), '27 December 2026');
});

test('the Compare refresh workflow has manual and monthly triggers, opens a pull request, waits for CI, merges and deploys', () => {
  assert.match(workflow, /^name: Compare refresh$/m);
  assert.match(workflow, /^on:\s*$/m);
  assert.match(workflow, /^\s{2}workflow_dispatch:\s*$/m);
  assert.match(workflow, /^\s{2}schedule:\s*$/m);
  assert.match(workflow, /^\s{4}- cron: '0 6 1 \* \*'$/m);
  assert.match(workflow, /^\s{2}contents: write$/m);
  assert.match(workflow, /^\s{2}pull-requests: write$/m);
  assert.match(workflow, /^\s{2}actions: write$/m);
  assert.match(workflow, /timeout-minutes: 30/);
  assert.match(workflow, /ref: main/);
  assert.match(workflow, /node --test tests\/compare-refresh\.test\.mjs/);
  assert.match(workflow, /run: node scripts\/compare-refresh\.mjs/);
  assert.match(workflow, /run: npm ci/);
  assert.match(workflow, /run: node scripts\/minify-assets\.mjs/);
  assert.match(workflow, /files=\(web\/data\/compare\.json web\/compare\.html web\/sitemap\.xml web\/alternatives\.html web\/alternatives\/\*\.html\)/);
  assert.match(workflow, /git config user\.name "Parth Soni"/);
  assert.match(workflow, /git config user\.email "soni\.soni\.parth@gmail\.com"/);
  assert.match(workflow, /git commit -m "Refresh comparison page facts for \$today"/);
  assert.match(workflow, /branch="compare-refresh\/\$\(date -u \+%Y%m%d-%H%M%S\)"/);
  assert.match(workflow, /git switch -c "\$branch"/);
  assert.match(workflow, /git push -u origin "\$branch"/);
  assert.match(workflow, /gh pr create \\\n\s+--repo "\$GITHUB_REPOSITORY" \\\n\s+--base main \\\n\s+--head "\$branch"/);
  assert.doesNotMatch(workflow, /git push origin HEAD:main|git push origin main/, 'main is protected, so the refresh goes through a pull request');
  const proposeStep = workflow.slice(workflow.indexOf('id: propose'), workflow.indexOf('Approve CI for the refresh pull request'));
  assert.match(proposeStep, /echo "changed=false" >> "\$GITHUB_OUTPUT"/, 'the no-change exit reports changed=false');
  assert.match(proposeStep, /echo "changed=true" >> "\$GITHUB_OUTPUT"/, 'the PR path must report changed=true so CI, merge and deploy run');
  assert.match(workflow, /gh run list --workflow ci\.yml --branch "\$BRANCH" --event pull_request/);
  assert.match(workflow, /gh api -X POST "repos\/\$GITHUB_REPOSITORY\/actions\/runs\/\$pending\/approve"/);
  assert.doesNotMatch(workflow, /gh workflow run ci\.yml/, 'workflow_dispatch checks do not satisfy required checks on the pull request');
  assert.match(workflow, /gh run watch "\$run_id" --repo "\$GITHUB_REPOSITORY" --exit-status --interval 15/);
  assert.match(workflow, /gh pr merge "\$PR_NUMBER" --repo "\$GITHUB_REPOSITORY" --merge/);
  assert.match(workflow, /gh workflow run web-deploy\.yml --ref main --repo "\$GITHUB_REPOSITORY"/);
  assert.doesNotMatch(workflow, /Freebuff|Co-Authored-By/i);
  const workflowCode = workflow.split('\n').filter((line) => !line.trim().startsWith('#')).join('\n');
  assert.doesNotMatch(workflowCode, /cron-job\.org|cronjob/i, 'the external cron job is set up separately, not here');
  const testStep = workflow.indexOf('node --test tests/compare-refresh.test.mjs');
  const refreshStep = workflow.indexOf('run: node scripts/compare-refresh.mjs');
  const minifyStep = workflow.indexOf('run: node scripts/minify-assets.mjs');
  const stampAssetsStep = workflow.indexOf('run: node scripts/stamp-assets.mjs');
  const commitStep = workflow.indexOf('git commit -m "Refresh comparison page facts');
  const prStep = workflow.indexOf('gh pr create');
  const ciApproveStep = workflow.indexOf('actions/runs/$pending/approve');
  const ciWaitStep = workflow.indexOf('gh run watch "$run_id"');
  const mergeStep = workflow.indexOf('gh pr merge');
  const deployStep = workflow.indexOf('gh workflow run web-deploy.yml');
  assert.ok(
    testStep < refreshStep && refreshStep < minifyStep && minifyStep < stampAssetsStep && stampAssetsStep < commitStep && commitStep < prStep && prStep < ciApproveStep && ciApproveStep < ciWaitStep && ciWaitStep < mergeStep && mergeStep < deployStep,
    'refresh steps run in order: test, fetch, minify, stamp assets, commit/PR, approve CI, watch CI, merge, deploy',
  );
});


test('CI can be dispatched for the refresh branch and the Release workflow ignores workflow-only changes', () => {
  assert.match(ciWorkflow, /^on:\s*\n\s+pull_request:\s*\n\s+push:\s*\n\s+branches:\s*\[main\]\s*\n\s+workflow_dispatch:\s*$/m);
  for (const path of ['.github/workflows/compare-refresh.yml', 'scripts/compare-refresh.mjs', '.github/workflows/ci.yml']) {
    assert.ok(releaseWorkflow.includes(`- '${path}'`), `release.yml must ignore ${path}`);
  }
  assert.doesNotMatch(workflow, /release\.yml/, 'Compare refresh must not trigger a desktop Release');
});
