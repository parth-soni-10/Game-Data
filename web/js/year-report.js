// Printable yearly report from the dashboard's real year recap.
// The report opens in a clean print window so the browser can save it as a
// PDF. Every number and title comes from the loaded summary; no network call
// and no external service is used.
import { formatDuration, formatFull, clampSeconds } from './duration.js';

const STATUS_LABELS = {
  backlog: 'Backlog',
  playing: 'Playing',
  on_hold: 'On hold',
  finished: 'Beaten',
  completed: 'Completed',
  dropped: 'Dropped',
};

function safeDate(value) {
  const text = String(value || '').trim();
  return /^\d{4}-\d{2}-\d{2}$/.test(text) ? text : '';
}

function safeCount(value) {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? Math.trunc(n) : 0;
}

export function escapeHtml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

export function yearReportData(summary) {
  const year = summary && summary.recap && summary.recap.year;
  if (!year || year.hasSessions !== true) return null;
  const totalSeconds = clampSeconds(year.totalSeconds);
  if (totalSeconds <= 0) return null;
  const label = String(year.label || (summary.recap.anchor ? String(summary.recap.anchor).slice(0, 4) : '')).trim() || 'Year';
  const rawName = String((summary.profile && summary.profile.name) || '').trim();
  const name = rawName && rawName !== 'Player' ? rawName : '';
  const games = (Array.isArray(year.games) ? year.games : [])
    .filter((game) => game && String(game.name || '').trim() && clampSeconds(game.seconds) > 0)
    .slice(0, 12)
    .map((game) => {
      const status = String(game.status || '').trim().toLowerCase();
      return {
        name: String(game.name).trim().slice(0, 200),
        seconds: clampSeconds(game.seconds),
        timeText: formatDuration(game.seconds),
        status: STATUS_LABELS[status] || '',
        finishedOn: safeDate(game.finishedOn),
      };
    });
  const months = (Array.isArray(year.buckets) ? year.buckets : [])
    .slice(0, 12)
    .map((month) => ({
      label: String((month && month.label) || '').trim().slice(0, 20),
      seconds: clampSeconds(month && month.seconds),
      timeText: formatDuration(month && month.seconds),
    }))
    .filter((month) => month.label);
  const avg = Number(year.averageRating);
  const averageRating = Number.isFinite(avg) && avg > 0 && avg <= 5 ? Math.round(avg * 10) / 10 : null;
  const ratedCount = safeCount(year.ratedCount);
  const busiest = year.busiest && clampSeconds(year.busiest.seconds) > 0
    ? {
      label: String(year.busiest.label || '').trim().slice(0, 40),
      seconds: clampSeconds(year.busiest.seconds),
      timeText: formatDuration(year.busiest.seconds),
    }
    : null;
  const streakStart = safeDate(year.streakStart);
  const streakEnd = safeDate(year.streakEnd);
  return {
    label,
    name,
    startDate: safeDate(year.startDate),
    endDate: safeDate(year.endDate),
    totalSeconds,
    totalText: formatFull(totalSeconds),
    gamesPlayed: safeCount(year.gamesPlayed),
    sessionCount: safeCount(year.sessionCount),
    finished: safeCount(year.finished),
    longestStreak: safeCount(year.longestStreak),
    streakRange: streakStart && streakEnd ? `${streakStart} to ${streakEnd}` : '',
    averageRating,
    ratedCount,
    busiest,
    months,
    topGames: games,
  };
}

export function yearReportFileName(data) {
  const year = String((data && data.label) || 'year').replace(/[^0-9A-Za-z-]+/g, '-');
  return `gamehours-year-${year}.html`;
}

export function yearReportHtml(data) {
  if (!data) return '';
  const title = `Game Hours ${data.label} year report`;
  const dateLine = data.startDate && data.endDate
    ? `${data.startDate} to ${data.endDate}`
    : String(data.label || '');
  const who = data.name ? `Played by ${escapeHtml(data.name)}` : 'Year in play';
  const monthRows = data.months.map((month) => `<tr><th scope="row">${escapeHtml(month.label)}</th><td>${escapeHtml(month.timeText)}</td></tr>`).join('');
  const gameRows = data.topGames.map((game, index) => `<tr><th scope="row">${index + 1}</th><td>${escapeHtml(game.name)}</td><td>${escapeHtml(game.timeText)}</td><td>${escapeHtml(game.status)}</td><td>${escapeHtml(game.finishedOn)}</td></tr>`).join('');
  const ratingText = data.averageRating !== null
    ? `${data.averageRating.toFixed(1)} / 5`
    : 'No rated sessions';
  const ratingNote = data.averageRating !== null && data.ratedCount > 0
    ? `${data.ratedCount} rated ${data.ratedCount === 1 ? 'session' : 'sessions'}`
    : '';
  const streakText = data.longestStreak > 0
    ? `${data.longestStreak} ${data.longestStreak === 1 ? 'day' : 'days'}`
    : 'None recorded';
  const busiestText = data.busiest
    ? `${data.busiest.label} · ${data.busiest.timeText}`
    : 'No busiest month recorded';
  return `<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow">
<title>${escapeHtml(title)}</title>
<style>
  @page { size: A4; margin: 16mm; }
  * { box-sizing: border-box; }
  html { background: #ffffff; color: #111111; }
  body { margin: 0 auto; padding: 24px; max-width: 820px; font-family: "Segoe UI", system-ui, -apple-system, sans-serif; font-size: 12pt; line-height: 1.45; background: #ffffff; color: #111111; }
  .toolbar { display: flex; flex-wrap: wrap; align-items: center; gap: 10px; margin-bottom: 24px; padding: 10px 12px; border: 1px solid #cfcfcf; border-radius: 10px; background: #f5f5f5; font-size: 10pt; }
  .toolbar button { min-height: 36px; padding: 6px 14px; border: 1px solid #111111; border-radius: 999px; background: #111111; color: #ffffff; font: inherit; cursor: pointer; }
  .brand { margin: 0; font-size: 9pt; font-weight: 700; letter-spacing: 0.14em; text-transform: uppercase; color: #555555; }
  h1 { margin: 4px 0 4px; font-size: 28pt; line-height: 1.05; letter-spacing: -0.03em; }
  .who, .dates { margin: 0; color: #444444; }
  .dates { font-size: 10pt; }
  .rule { margin: 16px 0 18px; border: 0; border-top: 2px solid #111111; }
  .stats { display: grid; grid-template-columns: repeat(3, minmax(0, 1fr)); gap: 10px; margin: 0 0 20px; }
  .stat { padding: 10px 12px; border: 1px solid #cfcfcf; border-radius: 8px; break-inside: avoid; }
  .stat dt { margin: 0; font-size: 8pt; font-weight: 600; letter-spacing: 0.08em; text-transform: uppercase; color: #555555; }
  .stat dd { margin: 4px 0 0; font-size: 15pt; font-weight: 700; line-height: 1.15; overflow-wrap: anywhere; }
  .note { margin: 2px 0 0; font-size: 9pt; color: #555555; }
  h2 { margin: 22px 0 8px; font-size: 13pt; }
  table { width: 100%; border-collapse: collapse; margin: 0 0 8px; font-size: 10pt; }
  thead { display: table-header-group; }
  tr { break-inside: avoid; }
  th, td { padding: 6px 8px; border-bottom: 1px solid #d8d8d8; text-align: left; vertical-align: top; overflow-wrap: anywhere; }
  thead th { border-bottom: 1px solid #111111; font-size: 8pt; letter-spacing: 0.06em; text-transform: uppercase; color: #555555; }
  .months th { font-weight: 500; }
  .months td, .games td:first-of-type { text-align: right; white-space: nowrap; font-variant-numeric: tabular-nums; }
  .footer { margin-top: 24px; padding-top: 10px; border-top: 1px solid #cfcfcf; font-size: 9pt; color: #555555; }
  @media print {
    html, body { background: #ffffff; color: #000000; }
    body { max-width: none; padding: 0; }
    .toolbar { display: none; }
  }
  @media (max-width: 560px) {
    body { padding: 16px; }
    .stats { grid-template-columns: repeat(2, minmax(0, 1fr)); }
    h1 { font-size: 22pt; }
  }
</style>
</head>
<body>
<div class="toolbar">
  <button type="button" onclick="window.print()">Print or save PDF</button>
  <span>Choose “Save as PDF” in your browser's print dialog.</span>
</div>
<p class="brand">Game Hours</p>
<h1>${escapeHtml(data.label)} year report</h1>
<p class="who">${who}</p>
<p class="dates">${escapeHtml(dateLine)}</p>
<hr class="rule">
<dl class="stats">
  <div class="stat"><dt>Total play time</dt><dd>${escapeHtml(data.totalText)}</dd></div>
  <div class="stat"><dt>Games played</dt><dd>${escapeHtml(data.gamesPlayed)}</dd></div>
  <div class="stat"><dt>Sessions</dt><dd>${escapeHtml(data.sessionCount)}</dd></div>
  <div class="stat"><dt>Finished</dt><dd>${escapeHtml(data.finished)}</dd></div>
  <div class="stat"><dt>Longest streak</dt><dd>${escapeHtml(streakText)}</dd>${data.streakRange ? `<dd class="note">${escapeHtml(data.streakRange)}</dd>` : ''}</div>
  <div class="stat"><dt>Average rating</dt><dd>${escapeHtml(ratingText)}</dd>${ratingNote ? `<dd class="note">${escapeHtml(ratingNote)}</dd>` : ''}</div>
  <div class="stat"><dt>Busiest month</dt><dd>${escapeHtml(busiestText)}</dd></div>
</dl>
${monthRows ? `<h2>Play time by month</h2>
<table class="months">
  <thead><tr><th scope="col">Month</th><th scope="col">Play time</th></tr></thead>
  <tbody>${monthRows}</tbody>
</table>` : ''}
${gameRows ? `<h2>Top games in ${escapeHtml(data.label)}</h2>
<table class="games">
  <thead><tr><th scope="col">#</th><th scope="col">Game</th><th scope="col">Play time</th><th scope="col">Status</th><th scope="col">Finished</th></tr></thead>
  <tbody>${gameRows}</tbody>
</table>` : ''}
<p class="footer">Made with Game Hours from your uploaded sessions (${escapeHtml(dateLine)}). Real data only; nothing here is estimated. gamehours.pages.dev</p>
</body>
</html>
`;
}

export function openYearReport(summary, win) {
  const data = yearReportData(summary);
  if (!data) return false;
  if (!win || !win.document || typeof win.document.open !== 'function') return false;
  win.document.open();
  win.document.write(yearReportHtml(data));
  win.document.close();
  if (typeof win.focus === 'function') win.focus();
  if (typeof win.print === 'function') win.print();
  return true;
}
