// Tests for the changelog page, the releases API and the bake tool.
// Run with: node --test tests/changelog.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';
import {
  cleanRelease,
  fetchGitHubReleases,
  onRequest,
  sortReleases,
} from '../web/functions/api/releases.js';
import {
  RELEASES_URL,
  formatReleaseDate,
  initChangelog,
  normalizeReleases,
  renderMarkdownToHtml,
  renderReleaseList,
} from '../web/js/changelog.js';
import { replaceFallback } from '../web/tools/bake-changelog.mjs';

const BASE = 'https://gamehours.pages.dev';
const webUrl = (path) => new URL(`../web${path}`, import.meta.url);
const readWeb = (path) => readFileSync(webUrl(path), 'utf8');
const realFetch = globalThis.fetch;

function githubRelease(overrides = {}) {
  return {
    tag_name: 'v2.19.0-build.248',
    name: 'v2.19.0-build.248',
    html_url: 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.19.0-build.248',
    published_at: '2026-12-26T13:36:39Z',
    body: '- **Copied sessions no longer land on a new account.** New text.',
    draft: false,
    prerelease: false,
    ...overrides,
  };
}

function fakeResponse(data, { ok = true, status = 200 } = {}) {
  return {
    ok,
    status,
    json: async () => data,
  };
}

test('cleanRelease keeps real published fields and rejects drafts or missing dates', () => {
  const release = cleanRelease(githubRelease());
  assert.deepEqual(release, {
    tag: 'v2.19.0-build.248',
    name: 'v2.19.0-build.248',
    url: 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.19.0-build.248',
    published_at: '2026-12-26T13:36:39.000Z',
    body: '- **Copied sessions no longer land on a new account.** New text.',
    prerelease: false,
    assets: [],
  });
  assert.equal(cleanRelease(githubRelease({ draft: true })), null);
  assert.equal(cleanRelease(githubRelease({ tag_name: '   ' })), null);
  assert.equal(cleanRelease(githubRelease({ published_at: 'not a date' })), null);
  const fallbackUrl = cleanRelease(githubRelease({ html_url: 'https://evil.test/x' }));
  assert.equal(fallbackUrl.url, 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.19.0-build.248');
});

test('sortReleases orders newest first, removes duplicate tags and keeps every release', () => {
  const sorted = sortReleases([
    { tag: 'old', published_at: '2026-12-25T18:59:22.000Z' },
    { tag: 'new', published_at: '2026-12-26T13:36:39.000Z' },
    { tag: 'mid', published_at: '2026-12-26T02:31:25.000Z' },
    { tag: 'new', published_at: '2026-12-26T13:36:39.000Z' },
  ]);
  assert.deepEqual(sorted.map((release) => release.tag), ['new', 'mid', 'old']);
});

test('fetchGitHubReleases paginates, skips drafts and uses a token when one is provided', async () => {
  const calls = [];
  const firstPage = Array.from({ length: 100 }, (_, index) => githubRelease({
    tag_name: `v2.19.0-build.${300 - index}`,
    published_at: `2026-12-26T12:${String(59 - (index % 60)).padStart(2, '0')}:00Z`,
  }));
  const secondPage = [
    githubRelease({ tag_name: 'v2.18.0-build.233', published_at: '2026-12-25T18:59:22Z' }),
    githubRelease({ tag_name: 'v2.18.0-build.999', draft: true }),
  ];
  const releases = await fetchGitHubReleases({
    token: 'test-token',
    fetchImpl: async (url, init) => {
      calls.push({ url, headers: new Headers(init.headers) });
      return fakeResponse(calls.length === 1 ? firstPage : secondPage);
    },
  });
  assert.equal(calls.length, 2);
  assert.match(calls[0].url, /per_page=100&page=1$/);
  assert.match(calls[1].url, /per_page=100&page=2$/);
  assert.equal(calls[0].headers.get('authorization'), 'Bearer test-token');
  assert.equal(releases.length, 101);
  assert.equal(releases[0].tag, firstPage[0].tag_name);
  assert.equal(releases[releases.length - 1].tag, 'v2.18.0-build.233');
  assert.ok(!releases.some((release) => release.tag.endsWith('.999')));
});

test('fetchGitHubReleases fails instead of returning an empty or partial list', async () => {
  await assert.rejects(
    fetchGitHubReleases({ fetchImpl: async () => fakeResponse({ message: 'rate limited' }, { ok: false, status: 403 }) }),
    /HTTP 403/,
  );
  await assert.rejects(
    fetchGitHubReleases({ fetchImpl: async () => fakeResponse([]) }),
    /no published releases/,
  );
  await assert.rejects(
    fetchGitHubReleases({ fetchImpl: async () => { throw new Error('offline'); } }),
    /offline/,
  );
});

test('the releases endpoint serves the deploy-baked file when GitHub fails and returns 502 only when both sources fail', async () => {
  const previous = globalThis.fetch;
  const calls = [];
  const baked = {
    ok: true,
    releases: [{
      tag: 'v2.21.0-build.286',
      name: 'v2.21.0-build.286',
      url: 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.21.0-build.286',
      published_at: '2026-12-29T13:00:54Z',
      body: '- **Baked note.** Change.',
      prerelease: false,
      assets: [{
        name: 'gamehours-windows-x64.exe',
        size: 13300224,
        url: 'https://github.com/parth-soni-10/Game-Data/releases/download/v2.21.0-build.286/gamehours-windows-x64.exe',
        sha256: 'b'.repeat(64),
      }],
    }],
  };
  try {
    globalThis.fetch = async (url, init = {}) => {
      const target = String(url);
      calls.push({ url: target, headers: new Headers(init.headers || {}) });
      if (target.startsWith(`${BASE}/releases.json?cb=`)) return fakeResponse(baked);
      if (target.startsWith('https://api.github.com/')) {
        return fakeResponse({ message: 'API rate limit exceeded' }, { ok: false, status: 403 });
      }
      return fakeResponse({ message: 'not found' }, { ok: false, status: 404 });
    };
    const served = await onRequest({ request: new Request(`${BASE}/api/releases`), env: {} });
    assert.equal(served.status, 200, 'GitHub rate limit must not turn the baked releases into a 502');
    const payload = await served.json();
    assert.equal(payload.ok, true);
    assert.equal(payload.releases[0].tag, 'v2.21.0-build.286');
    assert.equal(payload.releases[0].assets[0].sha256, 'b'.repeat(64));
    assert.equal(calls.some((call) => call.url.includes('api.github.com')), false, 'the baked file is read first');

    globalThis.fetch = async (url, init = {}) => {
      const target = String(url);
      calls.push({ url: target, headers: new Headers(init.headers || {}) });
      if (target.startsWith(`${BASE}/releases.json?cb=`)) {
        return fakeResponse({ message: 'missing' }, { ok: false, status: 404 });
      }
      return fakeResponse([githubRelease({ tag_name: 'v2.21.0-build.287', published_at: '2026-12-29T14:00:00Z' })]);
    };
    const github = await onRequest({
      request: new Request(`${BASE}/api/releases`),
      env: { GITHUB_TOKEN: 'test-token' },
    });
    assert.equal(github.status, 200);
    assert.equal((await github.json()).releases[0].tag, 'v2.21.0-build.287');
    const githubCall = calls.find((call) => call.url.startsWith('https://api.github.com/'));
    assert.equal(githubCall.headers.get('authorization'), 'Bearer test-token');

    globalThis.fetch = async (url) => {
      if (String(url).startsWith(`${BASE}/releases.json?cb=`)) {
        return fakeResponse({ message: 'missing' }, { ok: false, status: 404 });
      }
      return fakeResponse({ message: 'API rate limit exceeded' }, { ok: false, status: 403 });
    };
    const bothDown = await onRequest({ request: new Request(`${BASE}/api/releases`), env: {} });
    assert.equal(bothDown.status, 502);
    assert.deepEqual(await bothDown.json(), { ok: false, error: 'unavailable' });
  } finally {
    globalThis.fetch = previous;
  }
});

test('the releases endpoint answers no-store JSON, allows GET and HEAD, and fails plainly', async () => {
  const previous = globalThis.fetch;
  try {
    globalThis.fetch = async () => fakeResponse([
      githubRelease({ tag_name: 'v2.19.0-build.246', published_at: '2026-12-26T12:49:50Z' }),
      githubRelease(),
    ]);
    const success = await onRequest({ request: new Request(`${BASE}/api/releases`, { method: 'GET' }), env: {} });
    assert.equal(success.status, 200);
    assert.equal(success.headers.get('cache-control'), 'no-store');
    const data = await success.json();
    assert.equal(data.ok, true);
    assert.deepEqual(data.releases.map((release) => release.tag), ['v2.19.0-build.248', 'v2.19.0-build.246']);

    const head = await onRequest({ request: new Request(`${BASE}/api/releases`, { method: 'HEAD' }), env: {} });
    assert.equal(head.status, 200);

    const post = await onRequest({ request: new Request(`${BASE}/api/releases`, { method: 'POST' }), env: {} });
    assert.equal(post.status, 405);
    assert.equal(post.headers.get('allow'), 'GET, HEAD');

    globalThis.fetch = async () => fakeResponse('not a list');
    const bad = await onRequest({ request: new Request(`${BASE}/api/releases`), env: {} });
    assert.equal(bad.status, 502);
    assert.equal(bad.headers.get('cache-control'), 'no-store');
    assert.deepEqual(await bad.json(), { ok: false, error: 'unavailable' });

    globalThis.fetch = async () => fakeResponse([], { ok: false, status: 500 });
    const down = await onRequest({ request: new Request(`${BASE}/api/releases`), env: {} });
    assert.equal(down.status, 502);
    assert.deepEqual(await down.json(), { ok: false, error: 'unavailable' });
  } finally {
    globalThis.fetch = previous;
  }
});

test('markdown rendering escapes HTML and renders release-note formatting safely', () => {
  assert.equal(formatReleaseDate('2026-12-26T13:36:39Z'), '26 Dec 2026');
  assert.equal(formatReleaseDate('2025-01-02T00:00:00Z'), '2 Jan 2025');
  const html = renderMarkdownToHtml([
    '- **Bold change.** See [the pull request](https://github.com/parth-soni-10/Game-Data/pull/1) and `code`.',
    '',
    '---',
    '',
    'Plain <script>alert(1)</script> paragraph with *emphasis*.',
  ].join('\n'));
  assert.match(html, /<ul><li><strong>Bold change\.<\/strong> See <a href="https:\/\/github\.com\/parth-soni-10\/Game-Data\/pull\/1" rel="noopener noreferrer">the pull request<\/a> and <code>code<\/code>\.<\/li><\/ul>/);
  assert.match(html, /<hr>/);
  assert.match(html, /Plain &lt;script&gt;alert\(1\)&lt;\/script&gt; paragraph with <em>emphasis<\/em>\./);
  assert.doesNotMatch(html, /<script>/);
  assert.doesNotMatch(renderMarkdownToHtml('[bad](javascript:alert(1))'), /<a\b/);
  assert.doesNotMatch(renderMarkdownToHtml('![image](https://example.test/x.png)'), /<img\b/);
  assert.equal(renderMarkdownToHtml(''), '');
});

test('normalizeReleases sorts live releases newest first and skips invalid entries', () => {
  const releases = normalizeReleases([
    { tag: 'v2.18.0-build.233', published_at: '2026-12-25T18:59:22Z', body: 'Old.', draft: false },
    { tag: 'v2.19.0-build.248', published_at: '2026-12-26T13:36:39Z', body: 'New.', draft: false },
    { tag: 'bad-date', published_at: 'not a date' },
    { tag: '', published_at: '2026-12-26T00:00:00Z' },
  ]);
  assert.deepEqual(releases.map((release) => release.tag), ['v2.19.0-build.248', 'v2.18.0-build.233']);
  assert.match(renderReleaseList(releases), /<time datetime="2026-12-26T13:36:39\.000Z">26 Dec 2026<\/time>/);
});

test('the client replaces the baked list on success and keeps it with a plain notice on failure', async () => {
  const list = {
    children: [{}],
    innerHTML: '<li>saved release</li>',
    attrs: new Map(),
    setAttribute(name, value) { this.attrs.set(name, value); },
    removeAttribute(name) { this.attrs.delete(name); },
  };
  const status = { hidden: true, innerHTML: '', textContent: 'old' };
  const doc = {
    getElementById(id) {
      if (id === 'changelog-list') return list;
      if (id === 'changelog-status') return status;
      return null;
    },
  };
  const live = await initChangelog(doc, async () => fakeResponse({
    ok: true,
    releases: [
      { tag: 'v2.19.0-build.248', published_at: '2026-12-26T13:36:39Z', body: '- **New.** Change.', url: 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.19.0-build.248' },
    ],
  }));
  assert.deepEqual(live, { ok: true, releases: 1 });
  assert.match(list.innerHTML, /v2\.19\.0-build\.248/);
  assert.match(list.innerHTML, /<strong>New\.<\/strong> Change\./);
  assert.equal(status.hidden, true);
  assert.equal(status.textContent, '');
  assert.equal(list.attrs.has('aria-busy'), false);

  const savedHtml = list.innerHTML;
  const failed = await initChangelog(doc, async () => fakeResponse({ ok: false }, { ok: false, status: 502 }));
  assert.deepEqual(failed, { ok: false, releases: 0 });
  assert.equal(list.innerHTML, savedHtml, 'the saved list stays visible');
  assert.equal(status.hidden, false);
  assert.match(status.innerHTML, /Could not load the latest releases from GitHub\./);
  assert.match(status.innerHTML, /Showing the releases saved with this page\./);
  assert.ok(status.innerHTML.includes(RELEASES_URL));

  const empty = await initChangelog(doc, async () => fakeResponse({ ok: true, releases: [] }));
  assert.deepEqual(empty, { ok: false, releases: 0 });
  assert.match(status.innerHTML, /Could not load the latest releases from GitHub\./);
});

test('without a saved list the client shows the failure instead of an empty page', async () => {
  const list = {
    children: [],
    innerHTML: '',
    attrs: new Map(),
    setAttribute(name, value) { this.attrs.set(name, value); },
    removeAttribute(name) { this.attrs.delete(name); },
  };
  const status = { hidden: true, innerHTML: '', textContent: '' };
  const doc = {
    getElementById(id) {
      if (id === 'changelog-list') return list;
      if (id === 'changelog-status') return status;
      return null;
    },
  };
  const result = await initChangelog(doc, async () => { throw new Error('offline'); });
  assert.deepEqual(result, { ok: false, releases: 0 });
  assert.equal(list.innerHTML, '');
  assert.equal(status.hidden, false);
  assert.match(status.innerHTML, /Could not load releases from GitHub\. Try again later\./);
});

test('the changelog page has real baked releases, newest first, with dates and notes', () => {
  const html = readWeb('/changelog.html');
  const start = html.indexOf('<!-- changelog-fallback:start -->');
  const end = html.indexOf('<!-- changelog-fallback:end -->');
  assert.ok(start !== -1 && end > start, 'fallback markers exist');
  const baked = html.slice(start, end);
  const tags = [...baked.matchAll(/class="changelog-release__version"[^>]*><a href="[^"]+">([^<]+)<\/a>/g)].map((match) => match[1]);
  const times = [...baked.matchAll(/<time datetime="([^"]+)">([^<]+)<\/time>/g)].map((match) => ({ iso: match[1], text: match[2] }));
  assert.ok(tags.length >= 1, 'the baked list is not empty');
  assert.equal(new Set(tags).size, tags.length, 'each release appears once');
  assert.equal(times.length, tags.length, 'each release has a real date');
  for (let index = 1; index < times.length; index += 1) {
    assert.ok(Date.parse(times[index - 1].iso) >= Date.parse(times[index].iso), 'baked releases are newest first');
  }
  for (const time of times) assert.ok(!Number.isNaN(Date.parse(time.iso)));
  assert.ok(tags.includes('v2.19.0-build.248'), 'a real GitHub release is baked');
  assert.ok(baked.includes('Copied sessions no longer land on a new account.'), 'real release notes are baked');
  assert.ok(times.some((time) => time.iso.startsWith('2026-12-26') && time.text === '26 Dec 2026'));
  assert.doesNotMatch(baked, /undefined|NaN|<script>/i);
  assert.match(html, /<script type="module" src="\/js\/hashed\/changelog\.[0-9a-f]{12}\.js"><\/script>/);
  assert.match(html, /id="changelog-status"[^>]*role="status"[^>]*aria-live="polite"[^>]*hidden/);
  assert.match(html, /id="changelog-list"[^>]*aria-label="Releases, newest first"/);
});

test('the bake tool replaces the fallback block and refuses empty or missing markers', () => {
  const source = '<ol>\n  <!-- changelog-fallback:start -->\n  old\n  <!-- changelog-fallback:end -->\n</ol>';
  const updated = replaceFallback(source, [{
    tag: 'v2.19.0-build.248',
    published_at: '2026-12-26T13:36:39Z',
    body: '- **Real note.** Text.',
    url: 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.19.0-build.248',
  }]);
  assert.match(updated, /v2\.19\.0-build\.248/);
  assert.match(updated, /<strong>Real note\.<\/strong>/);
  assert.doesNotMatch(updated, /\bold\b/);
  assert.throws(() => replaceFallback(source, []), /empty release list/);
  assert.throws(() => replaceFallback('<ol></ol>', [{ tag: 'x', published_at: '2026-12-26T00:00:00Z' }]), /markers/);
});

test('public pages link Changelog in the main nav and footer with plain words', () => {
  for (const page of ['/index.html', '/about.html', '/help/why-is-my-playtime-wrong.html', '/contact.html', '/privacy.html', '/login.html', '/leaderboard.html', '/404.html', '/changelog.html', '/how-detection-works.html', '/open-source.html', '/burn-rate-calculator.html', '/compare.html']) {
    const html = readWeb(page);
    const header = html.match(/<header[\s\S]*?<\/header>/)?.[0] ?? '';
    assert.match(header, /<a href="\/changelog"[^>]*>Changelog<\/a>/, `${page} main nav`);
  }
  for (const page of ['/index.html', '/about.html', '/help/why-is-my-playtime-wrong.html', '/contact.html', '/privacy.html', '/login.html', '/leaderboard.html', '/404.html', '/changelog.html', '/dashboard.html', '/compare.html']) {
    const html = readWeb(page);
    const footer = html.match(/<footer[\s\S]*?<\/footer>/)?.[0] ?? '';
    assert.match(footer, /<a href="\/changelog">Changelog<\/a>/, `${page} footer`);
  }
});



test('changelog styles use the shared tokens and no hard-coded palette colours', () => {
  const css = readWeb('/css/site.css');
  const start = css.indexOf('/* Changelog */');
  const end = css.indexOf('/* Site-wide instant tooltip', start);
  assert.ok(start !== -1 && end > start, 'changelog style block exists');
  const block = css.slice(start, end);
  assert.doesNotMatch(block, /#[0-9a-fA-F]{3,8}\b/);
  assert.doesNotMatch(block, /\brgba?\(|\bhsl\(/i);
  assert.doesNotMatch(block, /--[a-z0-9-]+\s*:/);
  for (const token of ['--space-', '--text-', '--line', '--panel', '--ink', '--muted', '--error', '--radius', '--mono']) {
    assert.ok(block.includes(`var(${token}`) || block.includes(`var(${token})`), `uses ${token}`);
  }
  assert.match(block, /\.changelog-release__notes\s*\{[^}]*overflow-wrap:\s*anywhere/s);
  assert.match(block, /\.changelog-release__version\s*\{[^}]*overflow-wrap:\s*anywhere/s);
});

test('the changelog GitHub status notice floats without moving the release list', () => {
  const css = readWeb('/css/site.css');
  const start = css.indexOf('.changelog__status {');
  assert.ok(start !== -1, 'status style exists');
  const rule = css.slice(start, css.indexOf('}', start) + 1);
  assert.match(rule, /position:\s*fixed/);
  assert.match(rule, /bottom:\s*max\(var\(--space-4\), env\(safe-area-inset-bottom\)\)/);
  assert.match(rule, /box-shadow:\s*var\(--shadow-toast\)/);
  assert.doesNotMatch(rule, /margin-top:/);
});
