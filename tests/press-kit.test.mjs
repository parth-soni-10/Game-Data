// Press kit page: real local logos and screenshots, honest description and links.
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { SITEMAP_PAGES } from '../scripts/stamp-sitemap.mjs';

const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const exists = (path) => existsSync(new URL('../' + path, import.meta.url));
const html = read('web/press.html');

function pngSize(bytes) {
  return [bytes.readUInt32BE(16), bytes.readUInt32BE(20)];
}
function webpSize(bytes) {
  assert.equal(bytes.toString('ascii', 0, 4), 'RIFF');
  assert.equal(bytes.toString('ascii', 8, 12), 'WEBP');
  const chunk = bytes.toString('ascii', 12, 16);
  if (chunk === 'VP8X') return [1 + bytes.readUIntLE(24, 3), 1 + bytes.readUIntLE(27, 3)];
  if (chunk === 'VP8 ') return [bytes.readUInt16LE(26) & 0x3fff, bytes.readUInt16LE(28) & 0x3fff];
  if (chunk === 'VP8L') {
    const bits = bytes.readUInt32LE(21);
    return [(bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1];
  }
  throw new Error('unknown WebP chunk ' + chunk);
}
function jpegSize(bytes) {
  let index = 2;
  while (index < bytes.length) {
    if (bytes[index] !== 0xff) { index += 1; continue; }
    const marker = bytes[index + 1];
    index += 2;
    if (marker === 0xd8 || marker === 0x01 || (marker >= 0xd0 && marker <= 0xd7)) continue;
    const length = bytes.readUInt16BE(index);
    if (marker >= 0xc0 && marker <= 0xc3) {
      return [bytes.readUInt16BE(index + 5), bytes.readUInt16BE(index + 3)];
    }
    index += length;
  }
  return null;
}
function attr(tag, name) {
  return tag.match(new RegExp(`\\b${name}="([^"]*)"`))?.[1] ?? '';
}

test('the press kit page has unique metadata, a quoteable honest description and discovery links', () => {
  assert.match(html, /<title>Game Hours press kit: logos, screenshots and facts<\/title>/);
  assert.match(html, /<meta name="description" content="[^"]{130,160}">/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours\.pages\.dev\/press">/);
  assert.match(html, /<h1>Press kit<\/h1>/);
  assert.match(html, /id="press-description"/);
  assert.match(html, /free Windows tray app that records how long you play each game automatically/);
  assert.match(html, /Sessions stay on your PC unless you sign in and turn sync on/);
  assert.match(html, /private web dashboard at gamehours\.pages\.dev/);
  assert.match(html, /open source under the MIT licence, made by Parth Soni and Aaradhya \(Aarson13\)/);
  assert.match(html, /Release builds are unsigned/);
  assert.match(html, /No mockups or invented figures were made for the press kit|no mockups or invented figures were made for the press kit/i);
  assert.match(html, /Made by Parth and Aaradhya/);
  assert.doesNotMatch(html, /★★★★★|\baward\b|5-star|downloads so far/i);
  assert.ok(SITEMAP_PAGES.some((entry) => entry.loc === 'https://gamehours.pages.dev/press' && entry.file === 'web/press.html'));
  assert.match(read('web/sitemap.xml'), /<loc>https:\/\/gamehours\.pages\.dev\/press<\/loc>/);
  assert.match(read('web/llms.txt'), /https:\/\/gamehours\.pages\.dev\/press/);
  assert.match(read('web/about.html'), /href="\/press"/);
  assert.match(html, /href="\/about"/);
  assert.match(html, /href="\/contact"/);
  assert.match(html, /href="\/demo"/);
});

test('every press kit image is a real local asset with real dimensions and alt text', () => {
  const images = [...html.matchAll(/<img\b[^>]*>/g)].map((match) => match[0]);
  assert.ok(images.length >= 12, 'logo, app, dashboard and social images are present');
  for (const tag of images) {
    const src = attr(tag, 'src');
    assert.match(src, /^\/assets\//, 'press assets are local: ' + src);
    assert.ok(exists('web' + src), 'missing press image ' + src);
    const cls = attr(tag, 'class');
    if (cls.includes('brand__mark')) continue;
    assert.ok(attr(tag, 'alt').trim().length > 0, 'alt text for ' + src);
    const width = Number(attr(tag, 'width'));
    const height = Number(attr(tag, 'height'));
    assert.ok(width > 0 && height > 0, 'dimensions for ' + src);
    const bytes = readFileSync(new URL('../web' + src, import.meta.url));
    let actual;
    if (src.endsWith('.png')) actual = pngSize(bytes);
    else if (src.endsWith('.webp')) actual = webpSize(bytes);
    else if (src.endsWith('.jpg')) actual = jpegSize(bytes);
    else if (src.endsWith('.svg')) {
      const viewBox = read('web' + src).match(/viewBox="0 0 (\d+) (\d+)"/);
      actual = [Number(viewBox[1]), Number(viewBox[2])];
    }
    assert.deepEqual(actual, [width, height], 'real dimensions for ' + src);
    if (src.includes('/img/')) {
      assert.equal(attr(tag, 'loading'), 'lazy', 'content screenshots load lazily');
      assert.equal(attr(tag, 'decoding'), 'async', 'content screenshots decode async');
    }
  }
  const srcs = images.map((tag) => attr(tag, 'src'));
  for (const required of [
    '/assets/icon.svg',
    '/assets/img/app/settings-2026-12.webp',
    '/assets/img/app/phone-signin-qr-2026-12.webp',
    '/assets/img/app/manual-session-2026-12.webp',
    '/assets/img/shots/dashboard-desktop-light-2026-12-20.webp',
    '/assets/img/shots/dashboard-desktop-dark-2026-12-20.webp',
    '/assets/img/shots/dashboard-phone-light-2026-12-20.webp',
    '/assets/img/shots/dashboard-phone-dark-2026-12-20.webp',
    '/assets/img/social-card-2026-12.jpg',
  ]) {
    assert.ok(srcs.includes(required), 'press kit previews ' + required);
  }
});

test('every download link on the press kit points to an existing real file', () => {
  const links = [...html.matchAll(/<a\b[^>]*href="(\/assets\/[^"]+)"[^>]*download[^>]*>/g)].map((match) => match[1]);
  assert.ok(links.length >= 24, 'logo, screenshot and social downloads');
  for (const href of links) {
    assert.ok(exists('web' + href), 'missing download ' + href);
  }
  for (const required of [
    '/assets/icon.svg',
    '/assets/icon-512.png',
    '/assets/icon-256.png',
    '/assets/img/shots/dashboard-desktop-light-2026-12-20.webp',
    '/assets/img/shots/dashboard-desktop-light-2026-12-20.avif',
    '/assets/img/app/settings-2026-12.webp',
    '/assets/img/social-card-2026-12.jpg',
  ]) {
    assert.ok(links.includes(required), 'download link ' + required);
  }
});
