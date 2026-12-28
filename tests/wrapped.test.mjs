// Tests for the 2026 wrapped: real recap numbers (sessions, longest streak,
// busiest month), the wrapped data model, list-safe share links and the home
// and /wrapped wiring. Run with: node --test tests/wrapped.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { buildRecap } from '../web/functions/lib/recap.js';
import { drawFrame } from '../web/js/wrapped-film.js';
import {
  WRAPPED_DURATION,
  WRAPPED_YEAR,
  decodeWrappedShare,
  encodeWrappedShare,
  sanitizeWrapped,
  sentenceParts,
  sentenceText,
  shortDuration,
  totalParts,
  wrappedFileBase,
  wrappedFromSummary,
  wrappedPreview,
  wrappedShareText,
  wrappedShareUrl,
  wrappedStats,
  wrappedText,
} from '../web/js/wrapped-data.js';

const NOW = Date.parse('2026-12-31T12:00:00Z');
const readWeb = (rel) => readFileSync(new URL(`../web/${rel}`, import.meta.url), 'utf8');

const GAMES = [
  { id: 'g1', name: 'Hades II', source: 'Steam' },
  { id: 'g2', name: 'Celeste', source: 'Steam' },
  { id: 'g3', name: 'Unplayed', source: 'Steam' },
];

function realSessions() {
  return [
    { game_id: 'g1', started_at: '2026-01-01T10:00:00Z', ended_at: '2026-01-01T11:00:00Z', seconds: 3600 },
    { game_id: 'g1', started_at: '2026-01-02T10:00:00Z', ended_at: '2026-01-02T11:00:00Z', seconds: 3600 },
    { game_id: 'g1', started_at: '2026-01-03T10:00:00Z', ended_at: '2026-01-03T11:00:00Z', seconds: 3600 },
    { game_id: 'g1', started_at: '2026-03-10T10:00:00Z', ended_at: '2026-03-10T14:00:00Z', seconds: 14400 },
    { game_id: 'g2', started_at: '2026-03-11T23:30:00Z', ended_at: '2026-03-12T00:30:00Z', seconds: 3600 },
    { game_id: 'g1', started_at: '2025-06-01T10:00:00Z', ended_at: '2025-06-01T12:00:00Z', seconds: 7200 },
  ];
}

test('the yearly recap counts real sessions and the longest run of play days', () => {
  const year = buildRecap(GAMES, realSessions(), 0, NOW, '2026-12-31').year;
  assert.equal(year.label, '2026');
  assert.equal(year.startDate, '2026-01-01');
  assert.equal(year.endDate, '2026-12-31');
  assert.equal(year.totalSeconds, 3600 * 3 + 14400 + 3600, 'only 2026 sessions count');
  assert.equal(year.sessionCount, 5, 'each 2026 session counts once');
  assert.equal(year.longestStreak, 3, 'Jan 1-3 is the longest run');
  assert.equal(year.streakStart, '2026-01-01');
  assert.equal(year.streakEnd, '2026-01-03');
  assert.equal(year.gamesPlayed, 2);
  assert.equal(year.games[0].name, 'Hades II');
  assert.equal(year.busiest.date.startsWith('2026-03-'), true, 'March holds the most time');

  const empty = buildRecap(GAMES, [], 0, NOW, '2026-12-31').year;
  assert.equal(empty.sessionCount, 0);
  assert.equal(empty.longestStreak, 0);
  assert.equal(empty.hasSessions, false);
});

function summaryFor(year) {
  return { profile: { name: 'Parth' }, recap: { anchor: '2026-12-31', year } };
}

test('a wrapped carries only real yearly numbers and one plain sentence', () => {
  const year = buildRecap(GAMES, realSessions(), 0, NOW, '2026-12-31').year;
  const result = wrappedFromSummary(summaryFor(year));
  assert.equal(result.state, 'ok');
  const data = result.data;
  assert.equal(data.year, 2026);
  assert.equal(data.name, 'Parth');
  assert.equal(data.totalSeconds, year.totalSeconds);
  assert.equal(data.topGame.name, 'Hades II');
  assert.equal(data.topGame.seconds, 3600 * 3 + 14400);
  assert.equal(data.topGame.seconds, year.games[0].seconds);
  assert.equal(data.gamesPlayed, 2);
  assert.equal(data.sessions, 5);
  assert.equal(data.longestStreak, 3);
  assert.equal(data.busiest.month, 'March');
  assert.equal(data.busiest.seconds, 14400 + 3600);
  assert.equal(data.preview, false);

  assert.equal(
    sentenceText(data),
    'You kept coming back to Hades II, and March was your busiest month at 5h 00m.',
  );
  const parts = sentenceParts(data);
  assert.equal(parts[1].text, 'Hades II');
  assert.equal(parts[1].highlight, true);
  assert.deepEqual(wrappedStats(data).map((stat) => [stat.label, stat.value]), [
    ['GAMES PLAYED', '2'],
    ['SESSIONS', '5'],
    ['DAYS IN A ROW', '3'],
  ]);
  const text = wrappedText(data);
  assert.match(text, /Parth's 2026 wrapped/);
  assert.match(text, /Total play time: 8h 00m/);
  assert.match(text, /Sessions: 5/);
  assert.match(text, /Longest streak: 3 days in a row/);
  assert.match(text, /gamehours\.pages\.dev/);
});

test('missing stats are left out, never shown as zero, and the wrong year is not wrapped', () => {
  const bare = sanitizeWrapped({ y: 2026, n: 'Player', t: 5400, gp: 0, se: 0, ls: 0, gs: 0, bs: 0 });
  assert.equal(bare.totalSeconds, 5400);
  assert.equal(bare.name, '', 'the neutral Player name is not shown as a name');
  assert.equal(bare.topGame, null);
  assert.equal(bare.gamesPlayed, null);
  assert.equal(bare.sessions, null);
  assert.equal(bare.longestStreak, null);
  assert.equal(bare.busiest, null);
  assert.deepEqual(wrappedStats(bare), []);
  assert.equal(sentenceText(bare), 'You put 1h 30m into 2026.');
  assert.equal(wrappedText(bare).includes('Sessions: 0'), false, 'a missing stat is omitted');
  assert.equal(wrappedText(bare).includes('Games played: 0'), false);

  const old = wrappedFromSummary(summaryFor({ kind: 'year', label: '2025', totalSeconds: 3600, hasSessions: true, games: [] }));
  assert.equal(old.state, 'unavailable');
  const quiet = wrappedFromSummary(summaryFor({ kind: 'year', label: '2026', totalSeconds: 0, hasSessions: false, games: [] }));
  assert.equal(quiet.state, 'empty');
  assert.equal(quiet.data, undefined, 'an empty year has no wrapped data');
  const noRecap = wrappedFromSummary({ profile: { name: 'Parth' } });
  assert.equal(noRecap.state, 'unavailable');
  assert.equal(sanitizeWrapped({ y: 2026, t: 0 }), null);
  assert.equal(sanitizeWrapped(null), null);
});

test('the big counted total keeps its real unit parts', () => {
  assert.deepEqual(totalParts(412 * 3600 + 30 * 60), [{ value: 412, unit: 'h' }, { value: 30, unit: 'm' }]);
  assert.deepEqual(totalParts(45 * 60 + 20), [{ value: 45, unit: 'm' }]);
  assert.deepEqual(totalParts(38), [{ value: 38, unit: 's' }]);
  assert.equal(shortDuration(62 * 3600 + 10 * 60), '62h 10m');
  assert.equal(shortDuration(45 * 60), '45m');
});

test('a share link carries the wrapped data in the fragment and validates it', () => {
  const data = wrappedFromSummary(summaryFor(buildRecap(GAMES, realSessions(), 0, NOW, '2026-12-31').year)).data;
  const code = encodeWrappedShare(data);
  assert.match(code, /^[A-Za-z0-9_-]+$/);
  const url = wrappedShareUrl(data, 'https://gamehours.pages.dev/');
  assert.equal(url, `https://gamehours.pages.dev/wrapped#s=${code}`);
  assert.equal(url.includes('?'), false, 'the data is never in the query string');
  const opened = decodeWrappedShare(code);
  assert.deepEqual(opened, data);
  assert.equal(wrappedFileBase(data), 'gamehours-wrapped-2026');
  assert.match(wrappedShareText(data, url), /Parth's 2026 wrapped on Game Hours: 8h 00m/);
  assert.match(wrappedShareText(data, url), /games played: 2, sessions: 5, longest streak, days in a row: 3/);

  assert.equal(decodeWrappedShare(''), null);
  assert.equal(decodeWrappedShare('not-a-link!'), null);
  assert.equal(decodeWrappedShare('eyJ2IjoyfQ'), null, 'unknown versions are rejected');
  const forged = Buffer.from(JSON.stringify({ v: 1, y: 2026, n: '<img src=x>', t: -50, gp: 3, ls: -2 })).toString('base64url');
  assert.equal(decodeWrappedShare(forged), null, 'a share link without a real total is rejected');
  const trimmed = Buffer.from(JSON.stringify({ v: 1, y: 2026, n: '  Parth  ', t: 7200, g: 'Hades II', gs: 3600, gp: 0, se: 2, ls: 9, bm: 'May', bs: 1800 })).toString('base64url');
  assert.deepEqual(decodeWrappedShare(trimmed), {
    preview: false,
    year: 2026,
    name: 'Parth',
    totalSeconds: 7200,
    topGame: { name: 'Hades II', seconds: 3600 },
    gamesPlayed: null,
    sessions: 2,
    longestStreak: 9,
    busiest: { month: 'May', seconds: 1800 },
  });
});

test('the installed preview is clearly marked sample data', () => {
  const preview = wrappedPreview();
  assert.equal(preview.preview, true);
  assert.equal(WRAPPED_YEAR, 2026);
  assert.equal(preview.topGame.name, 'Hades II');
  assert.match(wrappedText(preview), /Your 2026 wrapped/);
  const html = readWeb('wrapped.html');
  assert.match(html, /Preview · sample data/);
  assert.match(html, /id="wrapped-canvas"[^>]*width="1080"[^>]*height="1920"/);
});

test('the film is one 1080 x 1920 canvas template with real-data motion and a browser clip save', () => {
  assert.ok(WRAPPED_DURATION >= 30 && WRAPPED_DURATION <= 60, `film is ${WRAPPED_DURATION}s`);
  const film = readWeb('js/wrapped-film.js');
  assert.match(film, /STAGE_WIDTH = 1080/);
  assert.match(film, /STAGE_HEIGHT = 1920/);
  assert.match(film, /export function drawFrame\(ctx, data, time\)/);
  assert.match(film, /export async function recordWrappedClip/);
  assert.match(film, /canvas\.captureStream\(30\)/);
  assert.match(film, /new MediaRecorder/);
  assert.match(film, /video\/mp4;codecs=avc1\.42E01E/);
  assert.match(film, /video\/webm;codecs=vp9/);
  assert.doesNotMatch(film, /fetch\(/, 'the film makes no network call');
  assert.match(film, /getContext\('2d'\)/);
  // The frame is deterministic for the same data and time.
  const drawn = [];
  const fakeCtx = new Proxy({}, {
    get(target, prop) {
      if (prop in target) return target[prop];
      if (prop === 'measureText') return (text) => ({ width: String(text).length * 20 });
      return (...args) => { drawn.push([prop, ...args]); };
    },
    set(target, prop, value) { target[prop] = value; return true; },
  });
  // drawFrame uses only the canvas 2D API; a tiny stub is enough to record its text.
  const data = wrappedPreview();
  assert.equal(drawFrame(fakeCtx, data, WRAPPED_DURATION), true);
  const texts = drawn.filter(([name]) => name === 'fillText').map(([, text]) => String(text));
  assert.ok(texts.includes('412'), 'the final frame draws the counted hours');
  assert.ok(texts.includes('30'), 'the final frame draws the counted minutes');
  assert.ok(texts.join('').includes('GAME HOURS'), 'the top bar label is drawn');
  assert.equal(drawFrame(null, data, 0), false);

  // Count-up is smooth: an early frame shows fewer hours than the final frame.
  drawn.length = 0;
  drawFrame(fakeCtx, data, 3);
  const earlyTexts = drawn.filter(([name]) => name === 'fillText').map(([, text]) => String(text));
  assert.equal(earlyTexts.includes('412'), false, 'the count starts below the final total');
});

test('the wrapped page shows a still under reduced motion and keeps controls keyboard reachable', () => {
  const page = readWeb('js/wrapped-page.js');
  assert.match(page, /prefers-reduced-motion: reduce/);
  assert.match(page, /film\.showStill\(\)/);
  assert.match(page, /addEventListener\('click'/);
  assert.match(page, /copyShareLink/);
  assert.match(page, /navigator\.share/);
  assert.match(page, /wrappedFromSummary\(summary\)/);
  assert.match(page, /anchor: `\$\{WRAPPED_YEAR\}-12-31`/);
  assert.match(page, /location\.hash/);
  assert.doesNotMatch(page, /innerHTML/, 'names and text are never set as HTML');
  const html = readWeb('wrapped.html');
  assert.match(html, /<button[^>]*id="wrapped-play"/);
  assert.match(html, /<button[^>]*id="wrapped-save-video"/);
  assert.match(html, /<button[^>]*id="wrapped-copy-link"/);
  assert.match(html, /id="wrapped-text"/);
  assert.match(html, /<meta name="robots" content="noindex">/);
});

test('the home page has the wrapped section, a signed-in path and a marked preview', () => {
  const home = readWeb('index.html');
  assert.match(home, /<section class="wrapped-home wrap" id="wrapped-home"/);
  assert.match(home, /id="wrapped-cta" href="\/login\?next=wrapped"/);
  assert.match(home, /data-wrapped-canvas width="1080" height="1920"/);
  assert.match(home, /Preview · sample data/);
  assert.match(home, /Play preview/);
  assert.match(home, /\/js\/hashed\/wrapped-home\.[0-9a-f]{12}\.js/);
  assert.match(home, /href="\/wrapped"/);
  assert.match(home, /id="download"/, 'the download button stays on the page');
  assert.match(home, /id="download-count"/, 'the downloads counter stays on the page');

  const homeJs = readWeb('js/wrapped-home.js');
  assert.match(homeJs, /localStorage\.getItem\('gamehours\.key'\)/);
  assert.match(homeJs, /setAttribute\('href', '\/wrapped'\)/);
  assert.match(homeJs, /'Your 2026 wrapped'/);
  assert.match(homeJs, /import\('\.\/wrapped-film\.js'\)/);
  assert.match(homeJs, /wrappedPreview\(\)/);
  assert.doesNotMatch(homeJs, /fetch\(/, 'the home section fetches no user data');

  const login = readWeb('js/login.js');
  assert.match(login, /next === 'wrapped'/);
  assert.match(login, /return '\/wrapped'/);
});

test('the wrapped section styles use site tokens and no new dependency', () => {
  const site = readWeb('css/site.css');
  assert.match(site, /--wrapped-film-paper: #f4f1e8;/);
  assert.match(site, /\.wrapped-home__frame canvas[\s\S]*?background: var\(--wrapped-film-paper\)/);
  const css = readWeb('css/wrapped.css');
  assert.match(css, /\.wrapped__stage[\s\S]*?background: var\(--wrapped-film-paper\)/);
  assert.doesNotMatch(css, /#[0-9a-fA-F]{3,6}\b/, 'no hard-coded colours in the wrapped page styles');
  assert.match(css, /@media \(min-width: 56rem\)/);
  const pkg = readFileSync(new URL('../package.json', import.meta.url), 'utf8');
  assert.equal(/"dependencies"/.test(pkg), false, 'no new runtime package');
});

test('a share link opens the wrapped page in shared mode without a network call', () => {
  const code = encodeWrappedShare(wrappedPreview());
  assert.equal(code.length > 0, true);
  const source = readWeb('js/wrapped-page.js');
  assert.match(source, /if \(shared\) \{[\s\S]*?render\(shared, 'shared'\)/);
  assert.match(source, /decodeWrappedShare\(code\)/);
  assert.match(source, /location\.hash/);
});
