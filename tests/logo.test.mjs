// Tests that one real Game Hours logo is used everywhere the mark appears.
// Run with: node --test tests/logo.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';

const root = new URL('../', import.meta.url);
const read = (path) => readFileSync(new URL(path, root));
const text = (path) => read(path).toString('utf8').replace(/\r\n/g, '\n');

const INK = '#0F110D';
const LIME = '#C8F04B';

function pngInfo(path) {
  const buf = read(path);
  assert.equal(buf.subarray(0, 8).toString('hex'), '89504e470d0a1a0a', `${path}: PNG signature`);
  assert.equal(buf.subarray(12, 16).toString('ascii'), 'IHDR', `${path}: IHDR`);
  return {
    width: buf.readUInt32BE(16),
    height: buf.readUInt32BE(20),
    bitDepth: buf[24],
    colorType: buf[25],
  };
}

function icoFrames(path) {
  const buf = read(path);
  assert.equal(buf.readUInt16LE(0), 0, `${path}: reserved`);
  assert.equal(buf.readUInt16LE(2), 1, `${path}: icon type`);
  const count = buf.readUInt16LE(4);
  const frames = [];
  for (let i = 0; i < count; i += 1) {
    const off = 6 + i * 16;
    const w = buf[off] || 256;
    const h = buf[off + 1] || 256;
    const bytes = buf.readUInt32LE(off + 8);
    const at = buf.readUInt32LE(off + 12);
    const data = buf.subarray(at, at + bytes);
    const png = data.subarray(0, 8).toString('hex') === '89504e470d0a1a0a';
    const pngW = png ? data.readUInt32BE(16) : null;
    const pngH = png ? data.readUInt32BE(20) : null;
    frames.push({ w, h, png, pngW, pngH });
  }
  return frames;
}

test('the Windows exe, installer, window and tray icon uses the real logo at all sizes', () => {
  const frames = icoFrames('assets/gamehours.ico');
  const sizes = frames.map((f) => f.w).sort((a, b) => a - b);
  assert.deepEqual(sizes, [16, 20, 24, 32, 40, 48, 64, 128, 256]);
  for (const frame of frames) {
    assert.equal(frame.w, frame.h, 'square ICO frame');
    assert.equal(frame.png, true, `${frame.w}px frame is a PNG image`);
    assert.equal(frame.pngW, frame.w, `${frame.w}px frame width matches its directory entry`);
    assert.equal(frame.pngH, frame.h, `${frame.w}px frame height matches its directory entry`);
  }
  assert.deepEqual(pngInfo('assets/icon-256.png'), {
    width: 256, height: 256, bitDepth: 8, colorType: 6,
  });
  const tray = text('scripts/gen_icon.py');
  assert.match(tray, /max\(86 \* size \/ SIZE, 1\.75 if small else 0\.0\)/, 'ring keeps a minimum stroke at small sizes');
  assert.match(tray, /max\(78 \* size \/ SIZE, 1\.75 if small else 0\.0\)/, 'hands keep a minimum stroke at small sizes');
});

test('the favicon, apple-touch icon and manifest icons all come from the same drawing', () => {
  const favicon = icoFrames('web/favicon.ico');
  assert.deepEqual(favicon.map((f) => f.w).sort((a, b) => a - b), [16, 32, 48]);
  for (const frame of favicon) {
    assert.equal(frame.png, true, `${frame.w}px favicon frame is PNG`);
    assert.equal(frame.pngW, frame.w);
    assert.equal(frame.pngH, frame.h);
  }
  const touch = pngInfo('web/apple-touch-icon.png');
  assert.deepEqual(touch, { width: 180, height: 180, bitDepth: 8, colorType: 2 }, 'apple-touch-icon is opaque RGB');
  for (const px of [192, 256, 512]) {
    const info = pngInfo(`web/assets/icon-${px}.png`);
    assert.deepEqual(info, { width: px, height: px, bitDepth: 8, colorType: 6 });
  }
  const manifest = JSON.parse(text('web/manifest.webmanifest'));
  const sources = manifest.icons.map((icon) => icon.src);
  assert.ok(sources.includes('/assets/icon-192.png'));
  assert.ok(sources.includes('/assets/icon-512.png'));
  for (const src of sources) {
    assert.ok(existsSync(new URL(`web${src}`, root)), `manifest icon exists: ${src}`);
  }
  const gen = text('scripts/gen_icon.py');
  for (const out of ['assets/gamehours.ico', 'assets/icon-256.png', 'web/favicon.ico', 'web/apple-touch-icon.png']) {
    assert.ok(gen.includes(out), `generator writes ${out}`);
  }
  for (const px of [192, 256, 512]) assert.ok(gen.includes('icon-{px}.png'), 'generator writes web icon sizes');
  assert.ok(gen.includes(INK));
  assert.ok(gen.includes(LIME));
});

test('the site logo is the dark rounded square with the lime clock ring and hands', () => {
  const svg = text('web/assets/icon.svg');
  assert.match(svg, /<rect [^>]*fill="#0F110D"/, 'dark rounded square');
  assert.match(svg, /rx="13\.125"/, 'rounded corners match the app icon');
  assert.match(svg, /<circle cx="32" cy="32" r="20\.625"[^>]*stroke="#C8F04B"/, 'lime clock ring');
  assert.match(svg, /d="M32 32V14\.5M32 32h14\.6875"/, 'hands at 12 and 3');
  assert.match(svg, /<circle cx="32" cy="32" r="3\.25" fill="#C8F04B"/, 'lime centre dot');
  assert.doesNotMatch(svg, /animate|@keyframes|<script/i, 'no moving parts in the logo');
  const css = text('web/css/site.css');
  assert.doesNotMatch(css, /@keyframes tick\b|\.brand__second/);
});

test('every site header uses the same logo image, not an inline look-alike', () => {
  for (const name of ['index', 'about', 'contact', 'privacy', 'changelog', 'login', '404', 'compare', 'head-to-head', 'roadmap', 'open-source', 'how-detection-works', 'steam-backlog-calculator', 'burn-rate-calculator']) {
    const html = text(`web/${name}.html`);
    assert.match(
      html,
      /<img class="brand__mark" src="\/assets\/icon\.svg" width="32" height="32" alt=""[^>]*>/,
      `${name}: header logo`,
    );
    assert.doesNotMatch(html, /class="m-disc"|class="m-ring"|class="m-hand"|brand__second/, `${name}: old inline mark`);
  }
  const leaderboard = text('web/leaderboard.html');
  assert.match(leaderboard, /<img class="recap-brand__mark" src="\/assets\/icon\.svg" width="36" height="36" alt=""[^>]*>/);
  assert.doesNotMatch(leaderboard, /recap-brand__mark[^>]*>\s*<svg/, 'leaderboard header drops the gamepad icon');
  assert.match(text('web/dashboard.html'), /\/assets\/icon-256\.png/, 'dashboard uses the same real logo');
});
