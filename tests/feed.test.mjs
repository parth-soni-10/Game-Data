// Tests for the changelog RSS feed and its subscribe link.
// Run with: node --test tests/feed.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { renderFeed, escapeXml } from '../scripts/bake-feed.mjs';

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');

test('the committed changelog RSS feed is valid and uses real release data', () => {
  const xml = read('web/changelog.xml');
  assert.match(xml, /^<\?xml version="1\.0" encoding="UTF-8"\?>/);
  assert.match(xml, /<rss version="2\.0">/);
  assert.match(xml, /<title>Game Hours releases<\/title>/);
  assert.match(xml, /<link>https:\/\/gamehours\.pages\.dev\/changelog<\/link>/);
  assert.match(xml, /<atom:link [^>]*href="https:\/\/gamehours\.pages\.dev\/changelog\.xml"[^>]*rel="self"[^>]*type="application\/rss\+xml"/);
  const items = [...xml.matchAll(/<item>([\s\S]*?)<\/item>/g)].map((m) => m[1]);
  assert.ok(items.length >= 5, `expected real releases, got ${items.length}`);
  assert.match(items[0], /<title>Game Hours v2\.21\.0-build\.272<\/title>/);
  assert.match(items[0], /<link>https:\/\/github\.com\/parth-soni-10\/Game-Data\/releases\/tag\/v2\.21\.0-build\.272<\/link>/);
  assert.match(items[0], /<pubDate>Sun, 27 Dec 2026 22:21:55 GMT<\/pubDate>/);
  assert.doesNotMatch(items[0], /AI session notes/);
  assert.match(items[0], /Shelves and tier lists/);
  for (const item of items) {
    assert.match(item, /<guid isPermaLink="true">https:\/\/github\.com\/parth-soni-10\/Game-Data\/releases\/tag\/[^<]+<\/guid>/);
    assert.doesNotMatch(item, /&(?!amp;|lt;|gt;|quot;|apos;|#)/, 'raw ampersand in item');
  }
});

test('the changelog advertises the feed and subscribe link', () => {
  const html = read('web/changelog.html');
  assert.match(html, /<link rel="alternate" type="application\/rss\+xml" title="Game Hours releases" href="\/changelog\.xml">/);
  assert.match(html, /<a href="\/changelog\.xml">Subscribe to releases \(RSS\)<\/a>/);
});

test('renderFeed escapes text, sorts newest first and ignores invalid rows', () => {
  assert.equal(escapeXml('a & <b> "c"'), 'a &amp; &lt;b&gt; &quot;c&quot;');
  const xml = renderFeed([
    { tag_name: 'v1.0.0-build.1', published_at: '2026-12-20T10:00:00Z', html_url: 'https://github.com/parth-soni-10/Game-Data/releases/tag/v1.0.0-build.1', body: 'Old <note> & more' },
    { tag_name: 'v2.0.0-build.2', published_at: '2026-12-27T10:00:00Z', html_url: 'https://github.com/parth-soni-10/Game-Data/releases/tag/v2.0.0-build.2', body: 'New & better' },
    { tag_name: '', published_at: '2026-12-27T10:00:00Z' },
    { tag_name: 'bad-date', published_at: 'not a date' },
  ]);
  assert.ok(xml.indexOf('v2.0.0-build.2') < xml.indexOf('v1.0.0-build.1'), 'newest release first');
  assert.match(xml, /New &amp; better/);
  assert.match(xml, /Old &lt;note&gt; &amp; more/);
  assert.doesNotMatch(xml, /bad-date/);
});
