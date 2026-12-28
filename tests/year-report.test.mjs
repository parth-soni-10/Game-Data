// Printable yearly report: real year data only, clean print HTML and printer opener.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  escapeHtml,
  openYearReport,
  yearReportData,
  yearReportFileName,
  yearReportHtml,
} from '../web/js/year-report.js';

const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');

function summary({ year: yearOverrides = {}, profile = { name: 'Parth' } } = {}) {
  const year = {
    kind: 'year',
    label: '2026',
    startDate: '2026-01-01',
    endDate: '2026-12-31',
    totalSeconds: 123 * 3600 + 25 * 60 + 5,
    gamesPlayed: 4,
    sessionCount: 57,
    longestStreak: 9,
    streakStart: '2026-03-01',
    streakEnd: '2026-03-09',
    finished: 2,
    averageRating: 4.2,
    ratedCount: 12,
    busiest: { label: 'March', date: '2026-03-01', seconds: 40 * 3600 },
    buckets: [
      { label: 'Jan', seconds: 3600 },
      { label: 'Feb', seconds: 0 },
      { label: 'Mar', seconds: 40 * 3600 },
    ],
    hasSessions: true,
    games: [
      { name: 'Hades II', seconds: 80 * 3600, status: 'finished', finishedOn: '2026-12-20' },
      { name: 'Celeste <b>', seconds: 30 * 3600, status: 'completed', finishedOn: '2026-11-02' },
      { name: 'Zero', seconds: 0, status: 'playing' },
    ],
    ...yearOverrides,
  };
  return {
    profile,
    recap: { anchor: '2026-12-23', year },
  };
}

test('yearReportData keeps real year totals, months, top games and rating, and drops empty years', () => {
  const data = yearReportData(summary());
  assert.equal(data.label, '2026');
  assert.equal(data.name, 'Parth');
  assert.equal(data.startDate, '2026-01-01');
  assert.equal(data.endDate, '2026-12-31');
  assert.equal(data.totalSeconds, 123 * 3600 + 25 * 60 + 5);
  assert.equal(data.totalText, '123h 25m 05s');
  assert.equal(data.gamesPlayed, 4);
  assert.equal(data.sessionCount, 57);
  assert.equal(data.finished, 2);
  assert.equal(data.longestStreak, 9);
  assert.equal(data.streakRange, '2026-03-01 to 2026-03-09');
  assert.equal(data.averageRating, 4.2);
  assert.equal(data.ratedCount, 12);
  assert.deepEqual(data.busiest, { label: 'March', seconds: 40 * 3600, timeText: '40h 00m' });
  assert.deepEqual(data.months.map((month) => [month.label, month.seconds]), [['Jan', 3600], ['Feb', 0], ['Mar', 40 * 3600]]);
  assert.deepEqual(data.topGames.map((game) => [game.name, game.status, game.finishedOn]), [
    ['Hades II', 'Beaten', '2026-12-20'],
    ['Celeste <b>', 'Completed', '2026-11-02'],
  ]);
  assert.equal(yearReportFileName(data), 'gamehours-year-2026.html');

  assert.equal(yearReportData({ recap: { year: { label: '2026', hasSessions: false, totalSeconds: 0 } } }), null);
  assert.equal(yearReportData({ recap: { year: { label: '2026', hasSessions: true, totalSeconds: 0 } } }), null);
  assert.equal(yearReportData({}), null);
  const generic = yearReportData(summary({ profile: { name: 'Player' } }));
  assert.equal(generic.name, '');
  const noRating = yearReportData(summary({ year: { averageRating: null, ratedCount: 0, busiest: null } }));
  assert.equal(noRating.averageRating, null);
  assert.equal(noRating.busiest, null);
});

test('yearReportHtml is a clean escaped printable A4 report with no invented values', () => {
  const data = yearReportData(summary({
    year: {
      games: [
        { name: '<script>alert(1)</script>', seconds: 2 * 3600, status: 'finished', finishedOn: '2026-12-01' },
        { name: 'A & B', seconds: 3600, status: 'playing', finishedOn: '' },
      ],
    },
  }));
  const html = yearReportHtml(data);
  assert.match(html, /^<!doctype html>/);
  assert.match(html, /<title>Game Hours 2026 year report<\/title>/);
  assert.match(html, /@page \{ size: A4; margin: 16mm; \}/);
  assert.match(html, /@media print \{/);
  assert.match(html, /class="toolbar"/);
  assert.match(html, /Print or save PDF/);
  assert.match(html, /<h1>2026 year report<\/h1>/);
  assert.match(html, /Played by Parth/);
  assert.match(html, /2026-01-01 to 2026-12-31/);
  assert.match(html, /123h 25m 05s/);
  assert.match(html, /4\.2 \/ 5/);
  assert.match(html, /12 rated sessions/);
  assert.match(html, /9 days/);
  assert.match(html, /2026-03-01 to 2026-03-09/);
  assert.match(html, /March · 40h 00m/);
  assert.match(html, /<th scope="row">Jan<\/th><td>1h 00m<\/td>/);
  assert.match(html, /<th scope="row">Feb<\/th><td>0s<\/td>/);
  assert.match(html, /&lt;script&gt;alert\(1\)&lt;\/script&gt;/);
  assert.doesNotMatch(html, /<script>alert\(1\)<\/script>/);
  assert.match(html, /A &amp; B/);
  assert.match(html, /Real data only; nothing here is estimated/);
  assert.doesNotMatch(html, /fetch\(|https?:\/\//, 'no network call or remote asset');
  assert.equal(escapeHtml(`<&>"'`), '&lt;&amp;&gt;&quot;&#39;');

  const empty = yearReportData(summary({ year: { averageRating: null, ratedCount: 0, busiest: null } }));
  const emptyHtml = yearReportHtml(empty);
  assert.match(emptyHtml, /No rated sessions/);
  assert.match(emptyHtml, /No busiest month recorded/);
  assert.equal(yearReportHtml(null), '');
});

test('openYearReport writes the report, focuses the window and calls print', () => {
  const calls = [];
  const win = {
    document: {
      open: () => calls.push('open'),
      write: (html) => calls.push(['write', html]),
      close: () => calls.push('close'),
    },
    focus: () => calls.push('focus'),
    print: () => calls.push('print'),
  };
  assert.equal(openYearReport(summary(), win), true);
  assert.deepEqual(calls.map((call) => (Array.isArray(call) ? call[0] : call)), ['open', 'write', 'close', 'focus', 'print']);
  assert.match(calls[1][1], /Print or save PDF/);
  assert.equal(openYearReport({ recap: { year: { hasSessions: false } } }, win), false);
  assert.equal(openYearReport(summary(), null), false);
  assert.equal(openYearReport(summary(), {}), false);
});

test('the dashboard has a disabled-until-ready Year report button wired through insights', () => {
  const html = read('web/dashboard.html');
  const js = read('web/js/insights.js');
  assert.match(html, /id="export-year-report"[^>]*aria-label="Year report: print or save PDF"[^>]*disabled/);
  assert.match(html, /id="export-year-report"[\s\S]*?<span class="btn__text">Year report<\/span>/);
  assert.match(js, /import \{ openYearReport, yearReportData, yearReportHtml, yearReportFileName \} from '\.\/year-report\.js';/);
  assert.match(js, /latestSummary = summary;/);
  assert.match(js, /setYearReportReady\(summary\)/);
  assert.match(js, /button\.disabled = !ready;/);
  assert.match(js, /function wireYearReport\(\)/);
  assert.match(js, /window\.open\('', '_blank'\)/);
  assert.match(js, /openYearReport\(latestSummary, win\)/);
  assert.match(js, /link\.download = yearReportFileName\(data\);/);
  assert.match(read('web/help/web-dashboard.html'), /Year report/);
  assert.match(read('web/help/web-dashboard.html'), /Save as PDF/);
});
