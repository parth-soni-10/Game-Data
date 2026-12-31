// Site asset and landing page checks kept after the PWA removal.
// Run with: node --test tests/site-assets.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readdirSync, readFileSync, statSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

const webUrl = (path) => new URL(`../web${path}`, import.meta.url);
const readWeb = (path) => readFileSync(webUrl(path), 'utf8');
function walk(dir, base = dir, out = []) {
  for (const name of readdirSync(dir)) {
    const full = join(dir, name);
    if (statSync(full).isDirectory()) walk(full, base, out);
    else out.push(`/${full.slice(base.length + 1).split('\\').join('/')}`);
  }
  return out;
}

test('every image under web/assets/img is referenced by a page, stylesheet or script', () => {
  const imgDir = fileURLToPath(webUrl('/assets/img'));
  const files = walk(imgDir);
  assert.ok(files.length > 0, 'no images found');
  const sources = [
    ...['/index.html', '/login.html', '/dashboard.html', '/privacy.html', '/leaderboard.html', '/about.html', '/help/why-is-my-playtime-wrong.html', '/help/what-leaves-my-pc.html', '/contact.html', '/changelog.html', '/404.html', '/compare.html'].map(readWeb),
    readWeb('/css/site.css'),
    ...readdirSync(webUrl('/js')).filter((name) => name.endsWith('.js')).map((name) => readWeb(`/js/${name}`)),
  ].join('\n');
  for (const path of files) {
    assert.ok(sources.includes(`/assets/img${path}`), `unreferenced image /assets/img${path}`);
  }
});

test('media and icons have a 30-day cache lifetime while CSS, JS and sw.js revalidate', () => {
  const headers = readWeb('/_headers');
  for (const path of ['/assets/img/*', '/assets/video/*', '/assets/icons/*', '/assets/icon-256.png', '/assets/icon-512.png', '/assets/icon.svg', '/favicon.ico']) {
    const start = headers.indexOf(`${path}\n`);
    assert.notEqual(start, -1, `missing header block ${path}`);
    const next = headers.indexOf('\n\n', start);
    const block = headers.slice(start, next === -1 ? undefined : next);
    assert.match(block, /Cache-Control:\s*public,\s*max-age=2592000/);
  }
  assert.match(headers, /\/\*\.html\n\s+Cache-Control:\s*public,\s*max-age=0,\s*must-revalidate/);
  assert.match(headers, /\/css\/hashed\/\*\n\s+Cache-Control:\s*public,\s*max-age=31536000,\s*immutable/);
  assert.match(headers, /\/js\/hashed\/\*\n\s+Cache-Control:\s*public,\s*max-age=31536000,\s*immutable/);
  assert.doesNotMatch(headers, /\/css\/\*|\/js\/\*/);
});

test('the icon script writes the 256px web favicon too', () => {
  const script = readFileSync(new URL('../scripts/gen_icon.py', import.meta.url), 'utf8');
  assert.match(script, /for px in \(256, 512\):/);
  assert.match(script, /icon-256\.png/);
});

test('the launch film has an English captions track, no music credit on the site, and an 18.2 second VTT file', () => {
  const html = readWeb('/index.html');
  assert.match(html, /<track kind="captions" src="\/assets\/video\/gamehours-film\.vtt" srclang="en" label="English" default>/);
  assert.match(html, /Eighteen seconds of Game Hours\./);
  assert.doesNotMatch(html, /36 seconds, 1080p|if it does not play here/i);
  assert.doesNotMatch(html, /incompetech|Somewhere Sunny|Kevin MacLeod|CC BY/i);
  assert.doesNotMatch(html, /Forty-six|forty-six|46 seconds/);
  const vtt = readWeb('/assets/video/gamehours-film.vtt');
  assert.match(vtt, /^WEBVTT/);
  assert.match(vtt, /00:00:18\.200/);
  assert.match(vtt, /Tap Dec 27 on the play time rhythm chart to read 2h 43m/);
  assert.doesNotMatch(vtt, /\[Music\]|incompetech|Kevin MacLeod|CC BY|NOTE/i);
});

test('the launch film file is an 18.2 second MP4 and the poster is a real WebP', () => {
  const mp4 = readFileSync(webUrl('/assets/video/gamehours-film.mp4'));
  assert.equal(mp4.toString('ascii', 4, 8), 'ftyp');
  const mvhd = mp4.indexOf(Buffer.from('mvhd'));
  assert.ok(mvhd > 0, 'MP4 must have a movie header');
  const version = mp4[mvhd + 4];
  const timescale = version === 1 ? mp4.readUInt32BE(mvhd + 24) : mp4.readUInt32BE(mvhd + 16);
  const duration = version === 1 ? Number(mp4.readBigUInt64BE(mvhd + 28)) : mp4.readUInt32BE(mvhd + 20);
  assert.equal(duration / timescale, 18.2);
  const poster = readFileSync(webUrl('/assets/video/gamehours-film-poster.webp'));
  assert.equal(poster.toString('ascii', 0, 4), 'RIFF');
  assert.equal(poster.toString('ascii', 8, 12), 'WEBP');
  assert.ok(poster.length > 10000, 'poster must hold the real frame');
});

test('old screenshot URLs redirect to the versioned replacements', () => {
  const lines = readWeb('/_redirects').split(/\r?\n/).filter((line) => line.trim() && !line.startsWith('#'));
  const rules = new Map();
  for (const line of lines) {
    const [from, to, code] = line.trim().split(/\s+/);
    if (from.startsWith('/dashboard/')) {
      assert.equal(code, '200', `${from} serves the dashboard shell`);
      assert.equal(to, '/dashboard', `${from} rewrite target uses the clean page URL`);
      assert.ok(existsSync(webUrl('/dashboard.html')), 'dashboard shell exists');
      continue;
    }
    assert.equal(code, '301', `${from} must use a permanent redirect`);
    assert.ok(existsSync(webUrl(to)), `${from} target ${to} must exist`);
    assert.equal(existsSync(webUrl(from)), false, `${from} old file must be deleted`);
    rules.set(from, to);
  }
  const families = [
    ['/assets/img/headers/01-live-timer', '/assets/img/shots/dashboard-phone-light-2026-12-20.webp'],
    ['/assets/img/headers/02-weekly-hours', '/assets/img/shots/dashboard-desktop-light-2026-12-20.webp'],
    ['/assets/img/headers/03-game-library', '/assets/img/shots/dashboard-desktop-dark-2026-12-20.webp'],
    ['/assets/img/headers/04-not-a-game', '/assets/img/shots/dashboard-phone-dark-2026-12-20.webp'],
    ['/assets/img/headers/05-phone-sync', '/assets/img/shots/login-desktop-light-2026-12-20.webp'],
  ];
  for (const [prefix, target] of families) {
    for (const suffix of ['', '-480', '-800', '-1200']) {
      assert.equal(rules.get(`${prefix}${suffix}.webp`), target, `${prefix}${suffix}.webp redirect`);
    }
  }
  const oldApp = ['settings', 'phone-signin-qr', 'dashboard-this-week', 'dashboard-stats-week', 'dashboard-rhythm', 'manual-session'];
  for (const name of oldApp) {
    assert.ok(rules.get(`/assets/img/app/${name}.webp`)?.startsWith('/assets/img/app/'), `${name}.webp redirect`);
  }
  assert.equal(rules.get('/assets/img/app/dashboard-stats-week.webp'), '/assets/img/app/dashboard-kpis-2026-12.webp');
  const replacedShots = {
    '/assets/img/shots/dashboard-desktop-dark-2026-12.webp': '/assets/img/shots/dashboard-desktop-dark-2026-12-20.webp',
    '/assets/img/shots/dashboard-desktop-light-2026-12.webp': '/assets/img/shots/dashboard-desktop-light-2026-12-20.webp',
    '/assets/img/shots/dashboard-phone-dark-2026-12.webp': '/assets/img/shots/dashboard-phone-dark-2026-12-20.webp',
    '/assets/img/shots/dashboard-phone-light-2026-12.webp': '/assets/img/shots/dashboard-phone-light-2026-12-20.webp',
    '/assets/img/shots/login-desktop-light-2026-12.webp': '/assets/img/shots/login-desktop-light-2026-12-20.webp',
  };
  for (const [from, to] of Object.entries(replacedShots)) {
    assert.equal(rules.get(from), to, `${from} replaced screenshot redirect`);
  }
  for (const name of ['social', 'about', 'contact', 'privacy', 'leaderboard']) {
    assert.equal(rules.get(`/assets/img/${name}-card.jpg`), `/assets/img/${name}-card-2026-12.jpg`, `${name} card redirect`);
    assert.equal(existsSync(webUrl(`/assets/img/${name}-card-2026-12.jpg`)), true, `${name} card replacement exists`);
  }
});

test('the landing page shows no capture notes near the screenshots or the video', () => {
  const html = readWeb('/index.html');
  assert.doesNotMatch(html, /Real captures/i);
  assert.doesNotMatch(html, /Data shown/i);
  assert.doesNotMatch(html, /taken on 19 December 2026|taken on 20 December 2026/i);
  assert.doesNotMatch(html, /scaled to fit the page/i);
  assert.doesNotMatch(html, /No mockups|no edited data/i);
  assert.doesNotMatch(html, /Manual session: play a game that is not tracked automatically\./);
  assert.doesNotMatch(html, /captured from Game Hours/i);
  assert.doesNotMatch(html, /shots__note/);
  assert.doesNotMatch(html, /3D phone mockups/);
  assert.doesNotMatch(html, /sketchfab\.com/);
  assert.ok(html.includes('src="/assets/img/app/manual-session-2026-12.webp"'), 'manual session screenshot stays');
  assert.match(html, /alt="Game Hours Now playing screen with a Start a session by hand card/, 'manual session alt text stays');
  assert.match(html, /<a href="\/assets\/video\/gamehours-film\.mp4">Open the video file<\/a>/, 'open-file link stays');
  const css = readWeb('/css/site.css');
  assert.doesNotMatch(css, /\.shots__note/);
});

test('the landing page shows the new dashboard screenshots at their real size', () => {
  const html = readWeb('/index.html');
  const shots = [
    ['/assets/img/shots/dashboard-desktop-light-2026-12-20.webp', 1280, 800],
    ['/assets/img/shots/dashboard-desktop-dark-2026-12-20.webp', 1280, 800],
    ['/assets/img/shots/dashboard-phone-light-2026-12-20.webp', 780, 488],
    ['/assets/img/shots/dashboard-phone-dark-2026-12-20.webp', 780, 488],
    ['/assets/img/shots/login-desktop-light-2026-12-20.webp', 1280, 800],
    ['/assets/img/shots/dashboard-library-desktop-light-2026-12-20.webp', 1280, 800],
    ['/assets/img/shots/dashboard-rhythm-desktop-dark-2026-12-20.webp', 1280, 800],
  ];
  for (const [src, width, height] of shots) {
    assert.ok(html.includes(`src="${src}"`), src);
    assert.ok(html.includes(`width="${width}" height="${height}"`), `${src} size`);
    const bytes = readFileSync(webUrl(src));
    assert.equal(bytes.toString('ascii', 0, 4), 'RIFF', src);
    assert.equal(bytes.toString('ascii', 8, 12), 'WEBP', src);
  }
});

test('the landing page shows the six real app screenshots at their real size', () => {
  const html = readWeb('/index.html');
  const shots = [
    ['/assets/img/app/settings-2026-12.webp', 1440, 900],
    ['/assets/img/app/phone-signin-qr-2026-12.webp', 448, 552],
    ['/assets/img/app/dashboard-this-week-2026-12.webp', 222, 232],
    ['/assets/img/app/dashboard-kpis-2026-12.webp', 1168, 122],
    ['/assets/img/app/dashboard-rhythm-2026-12.webp', 1033, 352],
    ['/assets/img/app/manual-session-2026-12.webp', 1166, 392],
  ];
  for (const [src, width, height] of shots) {
    assert.ok(html.includes(`src="${src}"`), src);
    assert.ok(html.includes(`width="${width}" height="${height}"`), `${src} size`);
    const bytes = readFileSync(webUrl(src));
    assert.equal(bytes.toString('ascii', 0, 4), 'RIFF', src);
    assert.equal(bytes.toString('ascii', 8, 12), 'WEBP', src);
  }
});

test('the film section keeps the open-file link and shows no music credit', () => {
  const html = readWeb('/index.html');
  assert.match(html, /<a href="\/assets\/video\/gamehours-film\.mp4">Open the video file<\/a>/);
  assert.doesNotMatch(html, /Music:|Somewhere Sunny|Kevin MacLeod|incompetech|CC BY/i);
});

test('every page shows the footer credit', () => {
  for (const page of ['/index.html', '/login.html', '/dashboard.html', '/privacy.html', '/leaderboard.html', '/about.html', '/help/why-is-my-playtime-wrong.html', '/help/what-leaves-my-pc.html', '/contact.html', '/changelog.html', '/404.html', '/compare.html', '/steam-backlog-calculator.html']) {
    assert.match(readWeb(page), /Made by Parth and Aaradhya/, page);
  }
});
