// Regression checks for responsive AVIF/WebP images on the landing page.
// Run with: node --test tests/image-sizing.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const webDir = fileURLToPath(new URL('../web/', import.meta.url)).replace(/[\\/]$/, '');
const html = readFileSync(join(webDir, 'index.html'), 'utf8');
const webUrl = (url) => join(webDir, url.replace(/^\//, ''));
const tags = (source, tag) => [...source.matchAll(new RegExp(`<${tag}(?:\\s+[^>]*)?>`, 'g'))].map((match) => match[0]);
const attr = (tag, name) => tag.match(new RegExp(`\\b${name}="([^"]*)"`))?.[1];
const srcsetUrls = (value) => value.split(',').map((part) => part.trim().split(/\s+/));
const avifWidth = (bytes) => {
  const at = bytes.indexOf(Buffer.from('ispe'));
  assert.notEqual(at, -1, 'AVIF has an ispe box');
  return bytes.readUInt32BE(at + 8);
};
const avifHeight = (bytes) => {
  const at = bytes.indexOf(Buffer.from('ispe'));
  return bytes.readUInt32BE(at + 12);
};
const webpSize = (bytes) => {
  assert.equal(bytes.toString('ascii', 0, 4), 'RIFF');
  assert.equal(bytes.toString('ascii', 8, 12), 'WEBP');
  const chunk = bytes.toString('ascii', 12, 16);
  if (chunk === 'VP8X') return [1 + bytes.readUIntLE(24, 3), 1 + bytes.readUIntLE(27, 3)];
  if (chunk === 'VP8 ') return [bytes.readUInt16LE(26) & 0x3fff, bytes.readUInt16LE(28) & 0x3fff];
  if (chunk === 'VP8L') {
    const bits = bytes.readUInt32LE(21);
    return [(bits & 0x3fff) + 1, ((bits >> 14) & 0x3fff) + 1];
  }
  throw new Error(`unknown WebP chunk ${chunk}`);
};

test('all landing page content images have AVIF sources and WebP fallbacks with dimensions', () => {
  const pictures = [...html.matchAll(/<picture>[\s\S]*?<\/picture>/g)].map((match) => match[0]);
  assert.equal(pictures.length, 13, '13 content images are wrapped in picture');
  for (const picture of pictures) {
    assert.match(picture, /<source type="image\/avif"/, 'every picture offers AVIF');
    assert.match(picture, /<img\b/, 'every picture keeps an img fallback');
  }
  const contentImages = tags(html, 'img').filter((tag) => (attr(tag, 'src') || '').startsWith('/assets/img/'));
  assert.equal(contentImages.length, 13);
  for (const tag of contentImages) {
    const src = attr(tag, 'src');
    assert.ok(existsSync(webUrl(src)), `missing fallback ${src}`);
    assert.ok(Number(attr(tag, 'width')) > 0, `${src} has width`);
    assert.ok(Number(attr(tag, 'height')) > 0, `${src} has height`);
    assert.ok((attr(tag, 'alt') || '').length > 0, `${src} has alt text`);
    assert.ok(attr(tag, 'loading') === 'lazy' || attr(tag, 'fetchpriority') === 'high', `${src} loading policy`);
  }
  const hero = html.match(/<figure class="hero__shot">[\s\S]*?<\/figure>/)?.[0] || '';
  assert.match(hero, /srcset="[^"]*dashboard-desktop-light-2026-12-20-480w\.avif 480w[^"]*"/, 'hero offers AVIF for the default light desktop');
  assert.match(hero, /srcset="[^"]*dashboard-desktop-dark-2026-12-20\.avif 1280w"/, 'hero offers dark desktop AVIF');
});

test('every AVIF and WebP candidate exists and matches its width descriptor and aspect ratio', () => {
  const avifSources = tags(html, 'source').filter((tag) => attr(tag, 'type') === 'image/avif');
  assert.equal(avifSources.length, 16, 'four hero AVIF sources and twelve picture AVIF sources');
  let checked = 0;
  for (const source of avifSources) {
    const sourceSet = attr(source, 'srcset');
    assert.ok(sourceSet, 'AVIF source has srcset');
    for (const [url, descriptor] of srcsetUrls(sourceSet)) {
      assert.match(url, /\.avif$/, `${url} is AVIF`);
      const file = webUrl(url);
      assert.ok(existsSync(file), `missing ${url}`);
      const bytes = readFileSync(file);
      assert.match(bytes.toString('ascii', 4, 12), /^ftypavi[fs]$/, `${url} has an AVIF brand`);
      if (descriptor) {
        assert.match(descriptor, /^\d+w$/, `${url} width descriptor`);
        assert.equal(avifWidth(bytes), Number(descriptor.slice(0, -1)), `${url} width`);
        assert.ok(avifHeight(bytes) > 0, `${url} height`);
        assert.ok(attr(source, 'sizes'), `AVIF source for ${url} has sizes`);
      }
      const fallback = file.replace(/\.avif$/, '.webp');
      assert.ok(existsSync(fallback), `WebP fallback exists for ${url}`);
      const [webpWidth, webpHeight] = webpSize(readFileSync(fallback));
      assert.equal(webpWidth, avifWidth(bytes), `${url} matches WebP width`);
      assert.equal(webpHeight, avifHeight(bytes), `${url} matches WebP height`);
      checked += 1;
    }
  }
  for (const img of tags(html, 'img').filter((tag) => (attr(tag, 'src') || '').startsWith('/assets/img/'))) {
    const imgSet = attr(img, 'srcset');
    if (!imgSet) continue;
    for (const [url, descriptor] of srcsetUrls(imgSet)) {
      assert.ok(existsSync(webUrl(url)), `missing WebP ${url}`);
      if (!descriptor) continue;
      const [width] = webpSize(readFileSync(webUrl(url)));
      assert.equal(width, Number(descriptor.slice(0, -1)), `${url} width`);
      checked += 1;
    }
  }
  assert.ok(checked > 100, `all AVIF and WebP candidates checked (${checked})`);
});

test('large screenshots include 480w candidates for the 390px layout', () => {
  const bases = [
    '/assets/img/shots/dashboard-desktop-light-2026-12-20',
    '/assets/img/shots/dashboard-desktop-dark-2026-12-20',
    '/assets/img/shots/dashboard-phone-light-2026-12-20',
    '/assets/img/shots/dashboard-phone-dark-2026-12-20',
    '/assets/img/shots/login-desktop-light-2026-12-20',
    '/assets/img/shots/dashboard-library-desktop-light-2026-12-20',
    '/assets/img/shots/dashboard-rhythm-desktop-dark-2026-12-20',
    '/assets/img/app/dashboard-kpis-2026-12',
    '/assets/img/app/dashboard-rhythm-2026-12',
    '/assets/img/app/manual-session-2026-12',
  ];
  for (const base of bases) {
    for (const ext of ['avif', 'webp']) {
      const url = `${base}-480w.${ext}`;
      assert.ok(existsSync(webUrl(url)), `missing 480w candidate ${url}`);
      assert.ok(html.includes(`${url} 480w`), `HTML references ${url} 480w`);
    }
  }
  assert.ok(html.includes('/assets/img/app/phone-signin-qr-2026-12-360w.avif 360w'), 'QR dialog has a 360w AVIF candidate');
  assert.ok(html.includes('/assets/img/app/phone-signin-qr-2026-12-360w.webp 360w'), 'QR dialog has a 360w WebP candidate');
});

test('every local image reference in the landing page exists', () => {
  const urls = new Set();
  for (const match of html.matchAll(/(?:^|\s)(?:src|srcset)="([^"]+)"/g)) {
    const value = match[1];
    if (match[0].includes('srcset=')) {
      for (const [url] of srcsetUrls(value)) if (url.startsWith('/assets/img/')) urls.add(url);
    } else if (value.startsWith('/assets/img/')) urls.add(value);
  }
  assert.ok(urls.size > 80, `many image references (${urls.size})`);
  for (const url of urls) assert.ok(existsSync(webUrl(url)), `missing ${url}`);
});
