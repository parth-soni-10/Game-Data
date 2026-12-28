import{formatDuration as h,formatFull as $,clampSeconds as i}from"./duration.18a63bbcc42f.js";const v={backlog:"Backlog",playing:"Playing",on_hold:"On hold",finished:"Beaten",completed:"Completed",dropped:"Dropped"};function d(t){const e=String(t||"").trim();return/^\d{4}-\d{2}-\d{2}$/.test(e)?e:""}function l(t){const e=Number(t);return Number.isFinite(e)&&e>0?Math.trunc(e):0}export function escapeHtml(t){return String(t??"").replace(/&/g,"&amp;").replace(/</g,"&lt;").replace(/>/g,"&gt;").replace(/"/g,"&quot;").replace(/'/g,"&#39;")}export function yearReportData(t){const e=t&&t.recap&&t.recap.year;if(!e||e.hasSessions!==!0)return null;const s=i(e.totalSeconds);if(s<=0)return null;const f=String(e.label||(t.recap.anchor?String(t.recap.anchor).slice(0,4):"")).trim()||"Year",n=String(t.profile&&t.profile.name||"").trim(),p=n&&n!=="Player"?n:"",m=(Array.isArray(e.games)?e.games:[]).filter(o=>o&&String(o.name||"").trim()&&i(o.seconds)>0).slice(0,12).map(o=>{const y=String(o.status||"").trim().toLowerCase();return{name:String(o.name).trim().slice(0,200),seconds:i(o.seconds),timeText:h(o.seconds),status:v[y]||"",finishedOn:d(o.finishedOn)}}),c=(Array.isArray(e.buckets)?e.buckets:[]).slice(0,12).map(o=>({label:String(o&&o.label||"").trim().slice(0,20),seconds:i(o&&o.seconds),timeText:h(o&&o.seconds)})).filter(o=>o.label),a=Number(e.averageRating),g=Number.isFinite(a)&&a>0&&a<=5?Math.round(a*10)/10:null,r=l(e.ratedCount),u=e.busiest&&i(e.busiest.seconds)>0?{label:String(e.busiest.label||"").trim().slice(0,40),seconds:i(e.busiest.seconds),timeText:h(e.busiest.seconds)}:null,b=d(e.streakStart),x=d(e.streakEnd);return{label:f,name:p,startDate:d(e.startDate),endDate:d(e.endDate),totalSeconds:s,totalText:$(s),gamesPlayed:l(e.gamesPlayed),sessionCount:l(e.sessionCount),finished:l(e.finished),longestStreak:l(e.longestStreak),streakRange:b&&x?`${b} to ${x}`:"",averageRating:g,ratedCount:r,busiest:u,months:c,topGames:m}}export function yearReportFileName(t){return`gamehours-year-${String(t&&t.label||"year").replace(/[^0-9A-Za-z-]+/g,"-")}.html`}export function yearReportHtml(t){if(!t)return"";const e=`Game Hours ${t.label} year report`,s=t.startDate&&t.endDate?`${t.startDate} to ${t.endDate}`:String(t.label||""),f=t.name?`Played by ${escapeHtml(t.name)}`:"Year in play",n=t.months.map(r=>`<tr><th scope="row">${escapeHtml(r.label)}</th><td>${escapeHtml(r.timeText)}</td></tr>`).join(""),p=t.topGames.map((r,u)=>`<tr><th scope="row">${u+1}</th><td>${escapeHtml(r.name)}</td><td>${escapeHtml(r.timeText)}</td><td>${escapeHtml(r.status)}</td><td>${escapeHtml(r.finishedOn)}</td></tr>`).join(""),m=t.averageRating!==null?`${t.averageRating.toFixed(1)} / 5`:"No rated sessions",c=t.averageRating!==null&&t.ratedCount>0?`${t.ratedCount} rated ${t.ratedCount===1?"session":"sessions"}`:"",a=t.longestStreak>0?`${t.longestStreak} ${t.longestStreak===1?"day":"days"}`:"None recorded",g=t.busiest?`${t.busiest.label} · ${t.busiest.timeText}`:"No busiest month recorded";return`<!doctype html>
<html lang="en">
<head>
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<meta name="robots" content="noindex, nofollow">
<title>${escapeHtml(e)}</title>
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
<h1>${escapeHtml(t.label)} year report</h1>
<p class="who">${f}</p>
<p class="dates">${escapeHtml(s)}</p>
<hr class="rule">
<dl class="stats">
  <div class="stat"><dt>Total play time</dt><dd>${escapeHtml(t.totalText)}</dd></div>
  <div class="stat"><dt>Games played</dt><dd>${escapeHtml(t.gamesPlayed)}</dd></div>
  <div class="stat"><dt>Sessions</dt><dd>${escapeHtml(t.sessionCount)}</dd></div>
  <div class="stat"><dt>Finished</dt><dd>${escapeHtml(t.finished)}</dd></div>
  <div class="stat"><dt>Longest streak</dt><dd>${escapeHtml(a)}</dd>${t.streakRange?`<dd class="note">${escapeHtml(t.streakRange)}</dd>`:""}</div>
  <div class="stat"><dt>Average rating</dt><dd>${escapeHtml(m)}</dd>${c?`<dd class="note">${escapeHtml(c)}</dd>`:""}</div>
  <div class="stat"><dt>Busiest month</dt><dd>${escapeHtml(g)}</dd></div>
</dl>
${n?`<h2>Play time by month</h2>
<table class="months">
  <thead><tr><th scope="col">Month</th><th scope="col">Play time</th></tr></thead>
  <tbody>${n}</tbody>
</table>`:""}
${p?`<h2>Top games in ${escapeHtml(t.label)}</h2>
<table class="games">
  <thead><tr><th scope="col">#</th><th scope="col">Game</th><th scope="col">Play time</th><th scope="col">Status</th><th scope="col">Finished</th></tr></thead>
  <tbody>${p}</tbody>
</table>`:""}
<p class="footer">Made with Game Hours from your uploaded sessions (${escapeHtml(s)}). Real data only; nothing here is estimated. gamehours.pages.dev</p>
</body>
</html>
`}export function openYearReport(t,e){const s=yearReportData(t);return!s||!e||!e.document||typeof e.document.open!="function"?!1:(e.document.open(),e.document.write(yearReportHtml(s)),e.document.close(),typeof e.focus=="function"&&e.focus(),typeof e.print=="function"&&e.print(),!0)}