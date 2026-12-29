#!/usr/bin/env node
// Refresh the comparison page from the real rival release, store and website
// sources. A failed fetch never changes a rival's stored facts; it is recorded
// in web/data/compare.json and shown on web/compare.html. The checked date only
// moves when at least one source was fetched for real.
//
// Run `node scripts/compare-refresh.mjs` to fetch, update data and render.
// Run `node scripts/compare-refresh.mjs --render-only` to render from data.

import { appendFileSync, readFileSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = fileURLToPath(new URL('..', import.meta.url));
export const DATA_FILE = 'web/data/compare.json';
export const PAGE_FILE = 'web/compare.html';
export const SITEMAP_FILE = 'web/sitemap.xml';
export const COMPARE_URL = 'https://gamehours.pages.dev/compare';
export const COMPARE_START = '<!-- compare:start -->';
export const COMPARE_END = '<!-- compare:end -->';

const VERSION_SOURCE_LABELS = {
  'github-release': 'Release page',
  'apple-lookup': 'App Store listing',
  'ms-store': 'Microsoft Store listing',
  'google-play': 'Google Play listing',
  page: 'Homepage',
};

const TABLE_COLUMNS = [
  ['platforms', 'Platforms'],
  ['price', 'Price'],
  ['tracking', 'Tracking'],
  ['achievements', 'Achievements'],
  ['mobile', 'Mobile app'],
  ['lengths', 'Game lengths'],
  ['launcher', 'Launcher / library'],
];

export function escapeHtml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&#39;');
}

export function isoDate(value) {
  if (!value) return null;
  const date = value instanceof Date ? value : new Date(value);
  if (Number.isNaN(date.getTime())) return null;
  return date.toISOString().slice(0, 10);
}

const SHORT_DATE = new Intl.DateTimeFormat('en-GB', {
  day: 'numeric',
  month: 'short',
  year: 'numeric',
  timeZone: 'UTC',
});

const LONG_DATE = new Intl.DateTimeFormat('en-GB', {
  day: 'numeric',
  month: 'long',
  year: 'numeric',
  timeZone: 'UTC',
});

export function formatShortDate(value) {
  if (!value) return '';
  const date = new Date(`${value}T00:00:00Z`);
  return Number.isNaN(date.getTime()) ? '' : SHORT_DATE.format(date);
}

export function formatLongDate(value) {
  if (!value) return '';
  const date = new Date(`${value}T00:00:00Z`);
  return Number.isNaN(date.getTime()) ? '' : LONG_DATE.format(date);
}

export function formatChecked(checked, checkedAt) {
  const day = formatLongDate(checked);
  const when = new Date(checkedAt || `${checked}T00:00:00Z`);
  if (Number.isNaN(when.getTime())) return day;
  const hh = String(when.getUTCHours()).padStart(2, '0');
  const mm = String(when.getUTCMinutes()).padStart(2, '0');
  return `${day} at ${hh}:${mm} UTC`;
}

function parseJson(text) {
  try {
    return { ok: true, value: JSON.parse(text) };
  } catch {
    return { ok: false };
  }
}

function parseStoreDate(value) {
  return isoDate(value);
}

function safeUrl(value) {
  const text = String(value ?? '').trim();
  return /^https:\/\//.test(text) || text.startsWith('/') ? text : '';
}

// Parse one fetched source response. Pure: no network and no file access.
export function parseSourceResult(check, response) {
  const fail = (error) => ({ ok: false, error });
  if (!check || !check.type) return fail('source check is missing');
  if (response && response.error) return fail(`request failed for ${check.url}: ${response.error}`);
  const status = Number(response?.status ?? 0);
  if (status < 200 || status >= 300) return fail(`HTTP ${status || 'error'} from ${check.url}`);
  const text = String(response?.body ?? '');

  if (check.type === 'github-release') {
    const parsed = parseJson(text);
    if (!parsed.ok || !parsed.value || typeof parsed.value !== 'object') return fail('GitHub release answer is not JSON');
    const release = parsed.value;
    if (release.draft === true || release.prerelease === true) return fail('GitHub latest release is a draft or prerelease');
    const tag = typeof release.tag_name === 'string' ? release.tag_name.trim() : '';
    const date = isoDate(release.published_at);
    const url = typeof release.html_url === 'string' ? release.html_url.trim() : '';
    const repo = check.url.match(/\/repos\/([^/]+\/[^/]+)\/releases\//)?.[1];
    if (!tag || !date) return fail('GitHub release is missing a tag or date');
    if (!/^https:\/\/github\.com\//.test(url)) return fail('GitHub release is missing its release page URL');
    if (repo && !url.startsWith(`https://github.com/${repo}/releases/tag/`)) {
      return fail('GitHub release URL does not match the tracked repository');
    }
    return { ok: true, version: tag, versionDate: date, versionSource: url };
  }

  if (check.type === 'apple-lookup') {
    const parsed = parseJson(text);
    if (!parsed.ok || !parsed.value || typeof parsed.value !== 'object') return fail('App Store answer is not JSON');
    const results = Array.isArray(parsed.value.results) ? parsed.value.results : [];
    const wanted = Number(check.trackId ?? new URL(check.url).searchParams.get('id'));
    const item = results.find((entry) => Number(entry?.trackId) === wanted);
    if (!item) return fail('App Store answer does not include the tracked app');
    const version = typeof item.version === 'string' ? item.version.trim() : '';
    const date = isoDate(item.currentVersionReleaseDate);
    const url = safeUrl(String(item.trackViewUrl ?? '').replace(/[?&]uo=4$/, ''));
    if (!version || !date) return fail('App Store answer is missing a version or date');
    if (!url || !/^https:\/\/apps\.apple\.com\//.test(url)) return fail('App Store answer is missing its listing URL');
    return { ok: true, version, versionDate: date, versionSource: url };
  }

  if (check.type === 'ms-store') {
    const dateMatch = text.match(/"lastUpdateDateUtc"\s*:\s*"([^"]+)"/);
    const date = dateMatch ? parseStoreDate(dateMatch[1]) : null;
    if (!date) return fail('Microsoft Store page has no real update date');
    let version = null;
    if (check.versionFromNotes) {
      const notesMatch = text.match(/"notes"\s*:\s*\[\s*"((?:[^"\\]|\\.)*)"/);
      const notes = notesMatch ? notesMatch[1].replace(/\\n/g, '\n').replace(/\\"/g, '"') : '';
      const versionMatch = notes.match(/\bVersion\s+([0-9]+(?:\.[0-9]+)+)/i);
      if (!versionMatch) return fail('Microsoft Store release notes have no version');
      version = versionMatch[1];
    }
    return { ok: true, version, versionDate: date, versionSource: check.url };
  }

  if (check.type === 'google-play') {
    const versionMatch = text.match(/\[\[\[\s*"(\d+(?:\.\d+)+)"\s*\]{2,3}/);
    if (!versionMatch) return fail('Google Play page has no version');
    const dateMatch = text.match(
      /Updated on[\s\S]{0,320}?((?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)\s+\d{1,2},\s+\d{4})/,
    );
    const date = dateMatch ? isoDate(new Date(`${dateMatch[1]} 00:00:00 UTC`)) : null;
    if (!date) return fail('Google Play page has no real update date');
    return { ok: true, version: versionMatch[1], versionDate: date, versionSource: check.url };
  }

  if (check.type === 'page') {
    if (!check.expect || !text.includes(check.expect)) {
      return fail('source page does not contain the expected text');
    }
    return { ok: true, version: null, versionDate: null, versionSource: check.url };
  }

  return fail(`unknown source type: ${check.type}`);
}

// Fetch one source. Network failures become a failed result, not a throw.
export async function fetchSource(check, fetchImpl = globalThis.fetch, env = process.env) {
  const headers = {
    'User-Agent': 'GameHoursCompareRefresh/1.0 (+https://gamehours.pages.dev/compare)',
    Accept:
      check.type === 'github-release' || check.type === 'apple-lookup'
        ? 'application/vnd.github+json, application/json'
        : 'text/html,application/xhtml+xml',
    'Accept-Language': 'en-US,en;q=0.9',
  };
  if (check.type === 'github-release' && env.GITHUB_TOKEN) {
    headers.Authorization = `Bearer ${env.GITHUB_TOKEN}`;
  }
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), 20000);
  try {
    const response = await fetchImpl(check.url, { headers, redirect: 'follow', signal: controller.signal });
    const body = await response.text();
    return { status: response.status, body };
  } catch (error) {
    const message = error?.name === 'AbortError' ? 'request timed out' : error?.message || 'request failed';
    return { status: 0, body: '', error: message };
  } finally {
    clearTimeout(timer);
  }
}

// Apply fetched outcomes to the stored page data. Pure.
export function refreshData(data, outcomes, { now = new Date() } = {}) {
  const when = now instanceof Date ? now : new Date(now);
  if (Number.isNaN(when.getTime())) throw new Error('refresh time is not a real date');
  const checkedAt = when.toISOString();
  const runDate = checkedAt.slice(0, 10);
  const next = structuredClone(data);
  const byId = new Map(outcomes.map((outcome) => [outcome.id, outcome]));
  const failures = [];
  const changes = [];
  let succeeded = 0;

  for (const rival of next.rivals) {
    const outcome = byId.get(rival.id);
    if (outcome && outcome.ok) {
      succeeded += 1;
      if (outcome.version && outcome.version !== rival.version) {
        changes.push({ id: rival.id, name: rival.name, from: rival.version, to: outcome.version });
        rival.version = outcome.version;
      }
      if (outcome.versionDate) rival.versionDate = outcome.versionDate;
      if (outcome.versionSource) rival.versionSource = safeUrl(outcome.versionSource) || rival.versionSource;
      rival.checked = runDate;
    } else {
      failures.push({
        id: rival.id,
        name: rival.name,
        date: runDate,
        reason: outcome?.error || 'no fetch result was returned',
        url: rival.check?.url || null,
        checked: rival.checked,
      });
    }
  }

  next.lastAttempt = runDate;
  next.failures = failures;
  if (succeeded > 0) {
    next.checked = runDate;
    next.checkedAt = checkedAt;
  }
  return { data: next, changes, failures, succeeded, checkedAt, runDate };
}

// Fetch every rival source and apply the parsed results.
export async function refreshComparison({
  data,
  fetchImpl = globalThis.fetch,
  now = new Date(),
  env = process.env,
} = {}) {
  const outcomes = [];
  for (const rival of data.rivals) {
    if (!rival.check) continue;
    const response = await fetchSource(rival.check, fetchImpl, env);
    const parsed = parseSourceResult(rival.check, response);
    outcomes.push({ id: rival.id, ...parsed });
  }
  return refreshData(data, outcomes, { now });
}

function versionSourceLabel(row) {
  if (row.versionSourceLabel) return row.versionSourceLabel;
  return VERSION_SOURCE_LABELS[row.check?.type] || 'Source';
}

function sourceLinks(row) {
  const sources = [];
  const seen = new Set();
  for (const source of row.sources || []) {
    if (!source || !safeUrl(source.url) || seen.has(source.url)) continue;
    seen.add(source.url);
    sources.push(source);
  }
  if (row.versionSource && safeUrl(row.versionSource) && !seen.has(row.versionSource)) {
    sources.push({ label: versionSourceLabel(row), url: row.versionSource });
  }
  return sources;
}

function renderSources(row) {
  const links = sourceLinks(row);
  if (!links.length) return '';
  const text = links
    .map((source) => `<a href="${escapeHtml(source.url)}">${escapeHtml(source.label)}</a>`)
    .join(' · ');
  return `<span class="compare__sources">Sources: ${text}</span>`;
}

function renderVersion(row) {
  const versionText = row.version ? escapeHtml(row.version) : 'Version not shown';
  const linked =
    row.version && row.versionSource && safeUrl(row.versionSource)
      ? `<a href="${escapeHtml(row.versionSource)}">${versionText}</a>`
      : versionText;
  const date =
    row.versionDate && row.versionDateKind
      ? `${row.versionDateKind === 'release' ? 'Released' : 'Updated'} ${escapeHtml(formatShortDate(row.versionDate))}`
      : '';
  const parts = [linked];
  if (date) parts.push(date);
  let html = `<span class="compare__version">${parts.join(' · ')}</span>`;
  if (row.versionNote) html += `<span class="compare__note">${escapeHtml(row.versionNote)}</span>`;
  return html;
}

function renderWins(row) {
  if (!Array.isArray(row.wins) || row.wins.length === 0) {
    return `<span class="compare__none">${row.name === 'Game Hours' ? 'Game Hours is the baseline' : '—'}</span>`;
  }
  const items = row.wins.map((win) => {
    const links = (win.sources || [])
      .filter((source) => safeUrl(source.url))
      .map((source) => `<a href="${escapeHtml(source.url)}">${escapeHtml(source.label)}</a>`)
      .join(' ');
    return `<li>${escapeHtml(win.text)}${links ? ` ${links}` : ''}</li>`;
  });
  return `<ul class="compare__wins">${items.join('')}</ul>`;
}

function renderRow(row, { baseline = false } = {}) {
  const cells = TABLE_COLUMNS.map(
    ([key, label]) =>
      `<td data-label="${escapeHtml(label)}"><span>${escapeHtml(row[key] ?? 'Not listed')}</span></td>`,
  ).join('');
  const wins = `<td data-label="Where the rival wins"><span>${renderWins(row)}</span></td>`;
  return `<tr${baseline ? ' class="compare__row compare__row--home"' : ' class="compare__row"'}>
  <th scope="row" data-label="Tool">
    <span class="compare__name">${escapeHtml(row.name)}</span>
    ${renderVersion(row)}
    ${renderSources(row)}
  </th>
  ${cells}
  ${wins}
</tr>`;
}

function renderFailures(data) {
  const failures = Array.isArray(data.failures) ? data.failures : [];
  if (!failures.length) return '';
  const attempt = data.lastAttempt || failures[0].date;
  const allFailed = data.checked !== attempt;
  const title = allFailed
    ? 'The last refresh could not reach any rival source'
    : 'Some sources could not be checked';
  const intro = allFailed
    ? `The refresh on ${escapeHtml(formatLongDate(attempt))} failed for every source. This page keeps the data checked ${escapeHtml(formatLongDate(data.checked))}.`
    : `The last refresh ran on ${escapeHtml(formatLongDate(attempt))}. These rows keep the data from their last successful check. Every other row was checked on that date.`;
  const items = failures
    .map(
      (failure) =>
        `<li><strong>${escapeHtml(failure.name)}</strong>: ${escapeHtml(failure.reason)}. Last successful check: ${escapeHtml(formatLongDate(failure.checked))}.</li>`,
    )
    .join('');
  return `<section class="compare__notice" role="status" aria-labelledby="compare-notice-title">
  <h2 id="compare-notice-title">${escapeHtml(title)}</h2>
  <p>${intro}</p>
  <ul>${items}</ul>
</section>`;
}

// HTML for the generated part of the comparison page. Pure.
export function renderCompareBlock(data) {
  const checkedAt = data.checkedAt || `${data.checked}T00:00:00Z`;
  const checked = `<p class="compare__checked" id="compare-checked">Facts checked <time datetime="${escapeHtml(checkedAt)}">${escapeHtml(formatChecked(data.checked, checkedAt))}</time>.</p>`;
  const notice = renderFailures(data);
  const baseline = data.baseline ? renderRow(data.baseline, { baseline: true }) : '';
  const rivals = (data.rivals || []).map((rival) => renderRow(rival)).join('\n');
  const headers = ['Tool', ...TABLE_COLUMNS.map(([, label]) => label), 'Where the rival wins']
    .map((label) => `<th scope="col">${escapeHtml(label)}</th>`)
    .join('');
  return `${checked}
${notice ? `${notice}\n` : ''}<h2 id="compare-table-title">Feature table</h2>
<p class="compare__hint">Each row lists the official sources for that rival. The last column gives the claims with a source link beside them.</p>
<table class="compare__table" aria-labelledby="compare-table-title">
<caption class="sr-only">Feature comparison of Game Hours and ${data.rivals.length} other play time trackers</caption>
<thead><tr>${headers}</tr></thead>
<tbody>
${baseline}
${rivals}
</tbody>
</table>`;
}

// Render the page block and the JSON-LD dateModified from the data.
export function renderComparePage(html, data) {
  const start = html.indexOf(COMPARE_START);
  const end = html.indexOf(COMPARE_END);
  if (start === -1 || end === -1 || end < start) {
    throw new Error('compare page is missing the compare:start/compare:end markers');
  }
  if (html.indexOf(COMPARE_START, start + 1) !== -1 || html.indexOf(COMPARE_END, end + 1) !== -1) {
    throw new Error('compare page has more than one compare marker pair');
  }
  let out =
    html.slice(0, start) +
    `${COMPARE_START}\n${renderCompareBlock(data)}\n      ${COMPARE_END}` +
    html.slice(end + COMPARE_END.length);
  const datePattern = /"dateModified": "\d{4}-\d{2}-\d{2}"/g;
  const dateMatches = out.match(datePattern) || [];
  if (dateMatches.length !== 1) throw new Error(`compare page must have one dateModified field, found ${dateMatches.length}`);
  out = out.replace(datePattern, `"dateModified": "${data.checked}"`);
  return out;
}

// Keep the sitemap lastmod for /compare in step with the page commit date.
export function updateCompareSitemap(xml, date) {
  const value = String(date || '');
  if (!/^\d{4}-\d{2}-\d{2}$/.test(value) || isoDate(`${value}T00:00:00Z`) !== value) {
    throw new Error(`bad sitemap date for /compare: ${value}`);
  }
  const pattern = /<url>\s*<loc>https:\/\/gamehours\.pages\.dev\/compare<\/loc>[\s\S]*?<\/url>/;
  const match = xml.match(pattern);
  if (!match) throw new Error('sitemap is missing the /compare URL');
  const block = match[0];
  if (!/<lastmod>[^<]*<\/lastmod>/.test(block)) throw new Error('sitemap /compare URL has no lastmod');
  const updated = block.replace(/<lastmod>[^<]*<\/lastmod>/, `<lastmod>${value}</lastmod>`);
  return xml.replace(block, updated);
}

function writeIfChanged(file, next) {
  const current = readFileSync(file, 'utf8');
  if (current === next) return false;
  writeFileSync(file, next);
  return true;
}

function parseArgs(argv) {
  const options = { renderOnly: false };
  for (const arg of argv) {
    if (arg === '--render-only') options.renderOnly = true;
    else throw new Error(`unknown argument: ${arg}`);
  }
  return options;
}

export async function runCli(argv = process.argv.slice(2), { root = ROOT, env = process.env, fetchImpl = globalThis.fetch, now = new Date() } = {}) {
  const options = parseArgs(argv);
  const dataPath = join(root, DATA_FILE);
  const pagePath = join(root, PAGE_FILE);
  const sitemapPath = join(root, SITEMAP_FILE);
  const data = JSON.parse(readFileSync(dataPath, 'utf8'));
  let nextData = data;
  let sitemapDate = data.checked;
  let summary = '';

  if (!options.renderOnly) {
    const result = await refreshComparison({ data, fetchImpl, now, env });
    nextData = result.data;
    sitemapDate = nextData.lastAttempt;
    const changeText = result.changes.length
      ? result.changes.map((change) => `${change.name}: ${change.from ?? 'none'} -> ${change.to}`).join('; ')
      : 'no version changes';
    summary = `Comparison refresh ${result.checkedAt}: ${result.succeeded}/${nextData.rivals.length} sources checked, ${result.failures.length} failed; ${changeText}.`;
    const lines = [summary];
    for (const failure of result.failures) lines.push(`- Failed: ${failure.name}: ${failure.reason}`);
    for (const change of result.changes) lines.push(`- Changed: ${change.name}: ${change.from ?? 'none'} -> ${change.to}`);
    for (const line of lines) process.stdout.write(`${line}\n`);
    if (env.GITHUB_STEP_SUMMARY) {
      appendFileSync(env.GITHUB_STEP_SUMMARY, `## Comparison refresh\n\n${lines.map((line) => (line.startsWith('- ') ? line : `- ${line}`)).join('\n')}\n\n`);
    }
  } else {
    process.stdout.write(`Comparison page rendered from stored data (checked ${data.checked}).\n`);
  }

  const nextPage = renderComparePage(readFileSync(pagePath, 'utf8'), nextData);
  const nextSitemap = updateCompareSitemap(readFileSync(sitemapPath, 'utf8'), sitemapDate);
  const changed = [];
  if (!options.renderOnly && writeIfChanged(dataPath, `${JSON.stringify(nextData, null, 2)}\n`)) changed.push(DATA_FILE);
  if (writeIfChanged(pagePath, nextPage)) changed.push(PAGE_FILE);
  if (writeIfChanged(sitemapPath, nextSitemap)) changed.push(SITEMAP_FILE);
  process.stdout.write(changed.length ? `Updated: ${changed.join(', ')}\n` : 'No files changed.\n');
  return { data: nextData, changed, summary };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  runCli().catch((error) => {
    console.error(`Comparison refresh failed: ${error.message}`);
    process.exit(1);
  });
}
