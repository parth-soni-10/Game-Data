// Releases archive page and release asset API checks.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { cleanRelease, fetchGitHubReleases } from '../web/functions/api/releases.js';
import { initReleasesArchive, normalizeRelease, renderReleaseArchive, renderReleasesArchive } from '../web/js/changelog.js';
import { SITEMAP_PAGES } from '../scripts/stamp-sitemap.mjs';
const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const SHA = 'a'.repeat(64);
const RELEASE = {
  tag: 'v2.21.0-build.276',
  name: 'v2.21.0-build.276',
  url: 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.21.0-build.276',
  published_at: '2026-12-28T03:04:55Z',
  body: '- **Real note.** Change.',
  prerelease: false,
  assets: [
    { name: 'gamehours-windows-x64.exe', size: 13965824, url: 'https://github.com/parth-soni-10/Game-Data/releases/download/v2.21.0-build.276/gamehours-windows-x64.exe', sha256: SHA },
  ],
};
test('the deploy-baked releases file is valid, ordered and carries real asset digests', () => {
  const data = JSON.parse(read('web/releases.json'));
  assert.equal(data.ok, true);
  assert.ok(Array.isArray(data.releases) && data.releases.length >= 1);
  for (let index = 0; index < data.releases.length; index += 1) {
    const release = data.releases[index];
    assert.match(release.tag, /^v\d+\.\d+\.\d+-build\.\d+$/);
    assert.ok(!Number.isNaN(Date.parse(release.published_at)));
    assert.match(release.url, /^https:\/\/github\.com\/parth-soni-10\/Game-Data\/releases\/tag\//);
    assert.ok(Array.isArray(release.assets));
    if (index > 0) {
      assert.ok(Date.parse(data.releases[index - 1].published_at) >= Date.parse(release.published_at));
    }
  }
  assert.ok(data.releases.some((release) => release.assets.some((asset) => /^[0-9a-f]{64}$/.test(asset.sha256))));
});

test('the releases API keeps real asset download URLs, sizes and GitHub SHA-256 digests', async () => {
  const raw = {
    tag_name: 'v2.21.0-build.276',
    name: 'v2.21.0-build.276',
    html_url: 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.21.0-build.276',
    published_at: '2026-12-28T03:04:55Z',
    body: '- **Real note.** Change.',
    draft: false,
    prerelease: false,
    assets: [
      { name: 'gamehours-windows-x64.exe', size: 13965824, browser_download_url: 'https://github.com/parth-soni-10/Game-Data/releases/download/v2.21.0-build.276/gamehours-windows-x64.exe', digest: 'sha256:' + SHA },
      { name: 'evil', size: 1, browser_download_url: 'https://evil.test/x.exe', digest: 'sha256:' + SHA },
      { name: 'no-digest.txt', size: 4, browser_download_url: 'https://github.com/parth-soni-10/Game-Data/releases/download/v2.21.0-build.276/no-digest.txt', digest: null },
    ],
  };
  const clean = cleanRelease(raw);
  assert.equal(clean.assets.length, 2);
  assert.deepEqual(clean.assets[0], {
    name: 'gamehours-windows-x64.exe', size: 13965824,
    url: raw.assets[0].browser_download_url, sha256: SHA,
  });
  assert.equal(clean.assets[1].sha256, '', 'a missing digest stays empty, never invented');
  const releases = await fetchGitHubReleases({
    fetchImpl: async () => ({ ok: true, status: 200, json: async () => [raw] }),
  });
  assert.equal(releases.length, 1);
  assert.equal(releases[0].assets[0].sha256, SHA);
});
test('the archive renders notes, date, direct downloads and SHA-256 values safely', () => {
  const html = renderReleaseArchive(RELEASE);
  assert.match(html, /v2\.21\.0-build\.276/);
  assert.match(html, /<time datetime="2026-12-28T03:04:55\.000Z">28 Dec 2026<\/time>/);
  assert.match(html, /<strong>Real note\.<\/strong> Change\./);
  assert.match(html, /gamehours-windows-x64\.exe/);
  assert.match(html, /13\.3 MB/);
  assert.match(html, new RegExp(SHA));
  const missing = normalizeRelease({ ...RELEASE, assets: [{ ...RELEASE.assets[0], sha256: '' }] });
  assert.equal(missing.assets[0].sha256, '');
  assert.match(renderReleasesArchive([{ ...RELEASE, assets: [{ ...RELEASE.assets[0], sha256: '' }] }]), /SHA-256 not published/);
  assert.match(renderReleaseArchive({ ...RELEASE, body: '<script>alert(1)</script>' }), /&lt;script&gt;/);
  assert.equal(renderReleaseArchive({ tag: '' }), '');
});
test('the archive page loads from /api/releases and shows an honest failure instead of fake rows', async () => {
  const list = { innerHTML: '', children: [] };
  const status = { hidden: true, innerHTML: '', textContent: '' };
  const doc = { getElementById(id) { return id === 'releases-list' ? list : id === 'releases-status' ? status : null; } };
  const ok = await initReleasesArchive(doc, async () => ({ ok: true, status: 200, json: async () => ({ ok: true, releases: [RELEASE] }) }));
  assert.deepEqual(ok, { ok: true, releases: 1 });
  assert.match(list.innerHTML, /gamehours-windows-x64\.exe/);
  assert.match(list.innerHTML, /SHA-256/);
  assert.equal(status.hidden, true);
  const failed = await initReleasesArchive(doc, async () => ({ ok: false, status: 502, json: async () => ({}) }));
  assert.deepEqual(failed, { ok: false, releases: 0 });
  assert.equal(status.hidden, false);
  assert.match(status.innerHTML, /Could not load the releases archive/);
  const page = read('web/releases.html');
  assert.match(page, /<title>Game Hours releases: every version and download<\/title>/);
  assert.match(page, /<h1>Releases archive<\/h1>/);
  assert.match(page, /id="releases-list"/);
  assert.match(page, /<script type="module" src="\/js\/hashed\/changelog\.[0-9a-f]{12}\.js"><\/script>/);
  assert.match(read('web/changelog.html'), /href="\/releases"/);
  assert.ok(SITEMAP_PAGES.some((entry) => entry.loc === 'https://gamehours.pages.dev/releases' && entry.file === 'web/releases.html'));
});

test('the archive SHA code uses the page mono token so it renders with the release text', () => {
  const css = read('web/css/pages.css');
  const rule = css.match(/\.releases-archive__sha code\s*\{([^}]*)\}/);
  assert.ok(rule, 'SHA code rule exists');
  assert.match(rule[1], /font-family:\s*var\(--mono\)/, 'SHA code uses the shared mono font token');
});
