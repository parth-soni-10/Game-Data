// Tests for scripts/bake-release.mjs: the home page gets a real release line
// baked at deploy time and keeps it when the release API cannot answer.
import test from 'node:test';
import assert from 'node:assert/strict';
import { mkdtempSync, mkdirSync, readFileSync, rmSync, writeFileSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import {
  START,
  END,
  bakeHtml,
  bakeReleaseFile,
  readLatestRelease,
  releaseMarkup,
  releaseText,
} from '../scripts/bake-release.mjs';

const release = {
  tag_name: 'v2.19.0-build.240',
  published_at: '2026-12-26T10:00:00Z',
  body: 'Automated Windows build. Code signature: signed.',
};

test('the home page carries a real baked release fallback between the markers', () => {
  const html = readFileSync(new URL('../web/index.html', import.meta.url), 'utf8');
  const start = html.indexOf(START);
  const end = html.indexOf(END);
  assert.ok(start !== -1 && end > start, 'release fallback markers must exist');
  const value = html.slice(start + START.length, end);
  const release = JSON.parse(readFileSync(new URL('../web/release.json', import.meta.url), 'utf8'));
  assert.equal(value, releaseMarkup(release), 'the baked fallback matches the runtime span markup for the baked release');
  assert.equal((value.match(/<span class="hero__release-item">/g) || []).length, 3, 'version, release date and signature are separate items');
  assert.equal((value.match(/<span class="hero__release-sep" aria-hidden="true"> ·<\/span>/g) || []).length, 2, 'only the first two items carry a dot');
  assert.match(value, /^<span class="hero__release-item">/);
  assert.match(value, /<span class="hero__release-item">Signature: (signed|unsigned|not stated)<\/span>$/);
  const plain = value.replace(/<[^>]+>/g, '');
  assert.match(plain, /^Version: v\d+\.\d+\.\d+-build\.\d+ · Release date: \d+ \w+ \d{4} · Signature: (signed|unsigned|not stated)$/);
  assert.doesNotMatch(plain, /unavailable/i);
});

test('the release text matches the home page wording and never invents a signature', () => {
  assert.equal(
    releaseText(release),
    'Version: v2.19.0-build.240 · Release date: 26 Dec 2026 · Signature: signed',
  );
  assert.equal(
    releaseText({ ...release, body: 'Automated Windows build.' }),
    'Version: v2.19.0-build.240 · Release date: 26 Dec 2026 · Signature: not stated',
  );
  assert.equal(releaseText({ ...release, published_at: 'not a date' }), '');
});

test('releaseMarkup uses the same grouped spans and separator dots as the runtime release line', () => {
  assert.equal(
    releaseMarkup(release),
    '<span class="hero__release-item">Version: v2.19.0-build.240<span class="hero__release-sep" aria-hidden="true"> ·</span></span> <span class="hero__release-item">Release date: 26 Dec 2026<span class="hero__release-sep" aria-hidden="true"> ·</span></span> <span class="hero__release-item">Signature: signed</span>',
  );
  assert.equal(releaseMarkup({ ...release, published_at: 'not a date' }), '');
});

test('bakeHtml writes grouped spans and rejects plain text, lost spans, missing markers or unavailable text', () => {
  const html = `<p id="release-info">${START}old${END}</p>`;
  const markup = releaseMarkup(release);
  assert.equal(bakeHtml(html, markup), `<p id="release-info">${START}${markup}${END}</p>`);
  assert.throws(() => bakeHtml(html, releaseText(release)), /grouped spans/, 'plain fallback text must be rejected');
  assert.throws(
    () => bakeHtml(html, markup.replace('<span class="hero__release-item">Release date:', 'Release date:')),
    /grouped spans/,
    'a missing item span must be rejected',
  );
  assert.throws(
    () => bakeHtml(html, markup.replace('<span class="hero__release-sep" aria-hidden="true"> ·</span>', '')),
    /grouped spans/,
    'a missing separator span must be rejected',
  );
  assert.throws(() => bakeHtml('<p id="release-info"></p>', markup), /markers/);
  assert.throws(() => bakeHtml(html, markup.replace('Signature: signed', 'Version: unavailable')), /unavailable/);
});

test('readLatestRelease uses the authenticated API first and falls back to the Atom feed', async () => {
  const calls = [];
  const api = await readLatestRelease({
    token: 't',
    fetchImpl: async (url) => {
      calls.push(String(url));
      return new Response(JSON.stringify(release), { status: 200 });
    },
  });
  assert.equal(api.tag_name, 'v2.19.0-build.240');
  assert.equal(calls.length, 1);
  assert.doesNotMatch(calls[0], /atom$/);

  const feedCalls = [];
  const requested = [];
  const feed = await readLatestRelease({
    fetchImpl: async (url, init) => {
      feedCalls.push({ url: String(url), headers: new Headers(init.headers) });
      if (String(url).includes('api.github.com')) return new Response('limited', { status: 403 });
      return new Response(`<?xml version="1.0"?><feed><entry>
        <updated>${release.published_at}</updated>
        <link rel="alternate" href="https://github.com/parth-soni-10/Game-Data/releases/tag/${release.tag_name}"/>
        <content>${release.body}</content>
      </entry></feed>`, { status: 200 });
    },
  });
  assert.equal(feed.tag_name, release.tag_name);
  assert.equal(feedCalls.length, 2);
  assert.equal(requested.length, 0);
  assert.match(feedCalls[1].url, /releases\.atom$/);
});

test('bakeReleaseFile writes the fresh fallback into index.html and keeps it unchanged when already current', async () => {
  const root = mkdtempSync(join(tmpdir(), 'gamehours-bake-'));
  try {
    mkdirSync(join(root, 'web'), { recursive: true });
    const file = join(root, 'web', 'index.html');
    writeFileSync(file, `<p id="release-info">${START}Version: v2.18.0-build.230 · Release date: 25 Dec 2026 · Signature: unsigned${END}</p>`);
    const logs = [];
    const fetchImpl = async () => new Response(JSON.stringify(release), { status: 200 });
    const first = await bakeReleaseFile({ root, fetchImpl, log: (line) => logs.push(line) });
    assert.equal(first.changed, true);
    const html = readFileSync(file, 'utf8');
    const start = html.indexOf(START);
    const end = html.indexOf(END);
    const baked = html.slice(start + START.length, end);
    assert.equal(baked, releaseMarkup(release));
    assert.equal((baked.match(/<span class="hero__release-item">/g) || []).length, 3);
    assert.equal((baked.match(/<span class="hero__release-sep" aria-hidden="true"> ·<\/span>/g) || []).length, 2);
    assert.doesNotMatch(baked, /unavailable/i);
    const bakedJson = JSON.parse(readFileSync(join(root, 'web', 'release.json'), 'utf8'));
    assert.deepEqual(bakedJson, {
      ok: true,
      tag_name: 'v2.19.0-build.240',
      published_at: '2026-12-26T10:00:00Z',
      body: release.body,
    });
    const second = await bakeReleaseFile({ root, fetchImpl, log: (line) => logs.push(line) });
    assert.equal(second.changed, false);
    assert.equal((html.match(/v2\.19\.0-build\.240/g) || []).length, 1);
    assert.equal((baked.match(/hero__release-item/g) || []).length, 3);
  } finally {
    rmSync(root, { recursive: true, force: true });
  }
});

test('the Web deploy workflow also runs after a successful Release to refresh the baked fallback', () => {
  const workflow = readFileSync(new URL('../.github/workflows/web-deploy.yml', import.meta.url), 'utf8');
  assert.match(workflow, /workflow_run:\s*\n\s*workflows:\s*\[Release\]\s*\n\s*types:\s*\[completed\]\s*\n\s*branches:\s*\[main\]/);
  assert.match(
    workflow,
    /if:\s*github\.event_name != 'workflow_run' \|\| github\.event\.workflow_run\.conclusion == 'success'/,
  );
});

test('the Web deploy workflow bakes the release before stamping the service worker', () => {
  const workflow = readFileSync(new URL('../.github/workflows/web-deploy.yml', import.meta.url), 'utf8');
  const bake = workflow.indexOf('node scripts/bake-release.mjs');
  const sw = workflow.indexOf('node scripts/stamp-sw.mjs', bake);
  assert.ok(bake !== -1, 'deploy must run the release baker');
  assert.ok(sw > bake, 'bake must run before the service worker stamp');
  assert.match(workflow, /git add web\/sitemap\.xml web\/sw\.js web\/index\.html web\/release\.json/);
  assert.match(workflow, /scripts\/bake-release\.mjs/);
  const headers = readFileSync(new URL('../web/_headers', import.meta.url), 'utf8');
  assert.match(headers, /\/release\.json\s*\n\s*Cache-Control:\s*no-store/);
});

test('the Release workflow still protects the baked tag when the fallback uses grouped spans', () => {
  const workflow = readFileSync(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
  assert.match(workflow, /release-fallback:start -->\(\?:<span\[\^>\]\*>\)\?Version:/);
  const match = `${START}${releaseMarkup(release)}`.match(/<!-- release-fallback:start -->(?:<span[^>]*>)?Version:\s*(v[^\s<]+)/);
  assert.ok(match, 'the release workflow pattern must find the tag inside the first span');
  assert.equal(match[1], release.tag_name);
});
