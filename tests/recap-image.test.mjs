// Tests for the shareable year recap image builder and dashboard wiring.
// Run with: node --test tests/recap-image.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { recapImageData, recapImageName, drawRecapImage } from '../web/js/recap-image.js';

const summary = {
  profile: { name: 'Parth' },
  recap: {
    anchor: '2026-12-23',
    year: {
      kind: 'year',
      label: '2026',
      totalSeconds: 123 * 3600 + 25 * 60,
      gamesPlayed: 3,
      hasSessions: true,
      games: [
        { name: 'Hades II', seconds: 80 * 3600 },
        { name: 'Celeste', seconds: 30 * 3600 },
        { name: 'Zero', seconds: 0 },
      ],
    },
  },
};

function fakeContext() {
  const texts = [];
  return {
    texts,
    fillStyle: '',
    font: '',
    textBaseline: '',
    fillRect() {},
    fillText(text, x, y) { texts.push({ text: String(text), x, y }); },
  };
}

test('the image data carries the real year total, player name and top games', () => {
  const data = recapImageData(summary);
  assert.equal(data.label, '2026');
  assert.equal(data.name, 'Parth');
  assert.equal(data.totalSeconds, 123 * 3600 + 25 * 60);
  assert.equal(data.totalText, '123h 25m 00s');
  assert.equal(data.sessionsText, '3 games');
  assert.deepEqual(data.topGames.map((g) => g.name), ['Hades II', 'Celeste']);
  assert.equal(recapImageName(data), 'gamehours-recap-2026.png');
});

test('a year with no play time has no image and the generic name is only a name', () => {
  const quiet = { profile: { name: 'Player' }, recap: { year: { label: '2025', totalSeconds: 0, gamesPlayed: 0, hasSessions: false, games: [] } } };
  assert.equal(recapImageData(quiet), null);
  assert.equal(recapImageData({}), null);
  const data = recapImageData(summary);
  const quietName = { ...data, name: '' };
  const ctx = fakeContext();
  assert.equal(drawRecapImage(ctx, quietName), true);
  assert.equal(ctx.texts.some((t) => t.text === 'Player'), false);
});

test('drawing paints the branding, year, total hours and top games with no HTML', () => {
  const ctx = fakeContext();
  const data = recapImageData(summary);
  assert.equal(drawRecapImage(ctx, data, 1200, 630), true);
  const words = ctx.texts.map((t) => t.text);
  for (const expected of ['Game Hours', '2026', '123h 25m 00s', '3 games in 2026', 'Parth', 'Top games', 'Hades II', 'Celeste', 'gamehours.pages.dev']) {
    assert.ok(words.includes(expected), `missing ${expected}: ${words.join(' | ')}`);
  }
  assert.equal(words.includes('Zero'), false, 'zero-second games are not drawn');
  assert.equal(words.some((t) => t.startsWith('<')), false, 'names are plain text');
  assert.equal(ctx.texts.find((t) => t.text === 'Hades II').x, 1200 * 0.52);
  assert.equal(drawRecapImage(null, data), false);
  assert.equal(drawRecapImage(ctx, null), false);
});

test('the dashboard shows Share only for the yearly view and wires the download button', () => {
  const html = readFileSync(new URL('../web/dashboard.html', import.meta.url), 'utf8');
  const js = readFileSync(new URL('../web/js/dashboard.js', import.meta.url), 'utf8');
  assert.match(html, /id="share-recap"[^>]*aria-label="Share recap image"/);
  assert.match(html, /id="share-recap"[^>]*hidden/);
  assert.match(js, /import \{ recapImageData, recapImageName, drawRecapImage \} from '\.\/recap-image\.js';/);
  assert.match(js, /els\.shareRecap\.hidden = !\(kind === 'year' && recapImageData\(data\)\);/);
  assert.match(js, /els\.shareRecap\.addEventListener\('click'/);
  assert.match(js, /link\.download = fileName;/);
  assert.match(js, /navigator\.canShare/);
});
