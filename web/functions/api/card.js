// GET /api/card?name=<public username or Player-xxxxxx>
//
// Small SVG cards for a GitHub README or profile page:
//   default            player card (total play time and top game)
//   &kind=week         last seven UTC days card
//   &kind=beat&game=X  beat-it card for one finished public game
//   &kind=top10        top 10 games grid card
// They read only the opted-in public profile from /api/profile's same database
// function, plus the public library for the beat/top 10 cards. Private profiles
// and unknown names get a neutral card with no stats. Every card links back to
// the public profile on gamehours.pages.dev; the downloads counter lives on its
// own endpoint and is untouched.

import { loadPublicProfile } from './profile.js';
import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const NAME_MAX = 60;
const SITE = 'https://gamehours.pages.dev';
const cardLimiter = createRateLimiter(120);
const MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

export function resetCardLimits() {
  cardLimiter.reset();
}

export function escapeXml(value) {
  return String(value ?? '')
    .replace(/&/g, '&amp;')
    .replace(/</g, '&lt;')
    .replace(/>/g, '&gt;')
    .replace(/"/g, '&quot;')
    .replace(/'/g, '&apos;');
}

function fitText(value, maxUnits) {
  const text = String(value ?? '').trim();
  const weight = (ch) => {
    const code = ch.codePointAt(0) || 0;
    if (code > 0x7f) return 1.3;
    if (ch === ' ') return 0.45;
    if ('WM@#%&'.includes(ch)) return 1.7;
    if (ch >= 'A' && ch <= 'Z') return 0.95;
    if (ch >= '0' && ch <= '9') return 0.78;
    if (". ,:;'!|il".includes(ch)) return 0.42;
    return 0.78;
  };
  let used = 0;
  let out = '';
  for (const ch of text) {
    const units = weight(ch);
    if (used + units > maxUnits) return `${out.trimEnd()}…`;
    out += ch;
    used += units;
  }
  return text;
}

export function formatCardTime(seconds) {
  const total = Math.max(0, Math.round(Number(seconds) || 0));
  if (total < 60) return total > 0 ? '<1m' : '0m';
  const minutes = Math.round(total / 60);
  const hours = Math.floor(minutes / 60);
  const rest = minutes % 60;
  if (hours <= 0) return `${rest}m`;
  return rest > 0 ? `${hours}h ${rest}m` : `${hours}h`;
}

function shortDate(iso) {
  const date = new Date(iso);
  if (Number.isNaN(date.getTime())) return '';
  return `${date.getUTCDate()} ${MONTHS[date.getUTCMonth()]} ${date.getUTCFullYear()}`;
}

function svgDocument(body, title) {
  const height = Number.isFinite(Number(body.height)) && Number(body.height) >= 200 && Number(body.height) <= 800
    ? Math.round(Number(body.height))
    : 240;
  const panelHeight = height - 24;
  return `<svg xmlns="http://www.w3.org/2000/svg" width="600" height="${height}" viewBox="0 0 600 ${height}" role="img" aria-label="${escapeXml(title)}">
  <style>
    .bg { fill: #f4f1e8; }
    .panel { fill: #fffdf7; stroke: #d8d4c3; }
    .tile { fill: #fffdf7; stroke: #d8d4c3; }
    .ink { fill: #1c2215; }
    .muted { fill: #535b46; }
    .accent { fill: #55701a; }
    .rule { stroke: #d8d4c3; }
    .brand { font: 600 14px 'Space Grotesk', 'Segoe UI', sans-serif; letter-spacing: 0.04em; }
    .name { font: 600 28px 'Space Grotesk', 'Segoe UI', sans-serif; letter-spacing: -0.02em; }
    .label { font: 500 12px 'IBM Plex Mono', Consolas, monospace; letter-spacing: 0.06em; }
    .value { font: 600 20px 'Space Grotesk', 'Segoe UI', sans-serif; }
    .small { font: 500 12px 'IBM Plex Mono', Consolas, monospace; }
    .top { font: 600 15px 'Space Grotesk', 'Segoe UI', sans-serif; }
    @media (prefers-color-scheme: dark) {
      .bg { fill: #12150e; }
      .panel { fill: #1c2215; stroke: #3a4330; }
      .tile { fill: #1c2215; stroke: #3a4330; }
      .ink { fill: #f4f1e8; }
      .muted { fill: #a9af98; }
      .accent { fill: #c6ee4a; }
      .rule { stroke: #3a4330; }
    }
  </style>
  <rect class="bg" width="600" height="${height}" rx="18"/>
  <rect class="panel" x="12" y="12" width="576" height="${panelHeight}" rx="14"/>
  <a href="https://gamehours.pages.dev/profile?name=${encodeURIComponent(body.profileName || '')}" target="_blank" rel="noopener">
    ${body.content}
  </a>
</svg>`;
}

export function renderBeatCard(profile, gameName) {
  if (!profile) return renderPlayerCard(null);
  const name = String(profile.displayName || 'Player').slice(0, 60);
  const wanted = String(gameName || '').trim().toLowerCase();
  const finished = Array.isArray(profile.finishedGames) ? profile.finishedGames : [];
  const game = wanted
    ? finished.find((row) => row && String(row.name || '').trim().toLowerCase() === wanted)
    : null;
  if (!game) {
    return svgDocument({
      profileName: name,
      content: `
    <text class="brand accent" x="34" y="44">GAME HOURS · BEAT-IT CARD</text>
    <text class="name ink" x="34" y="88">No finished game</text>
    <text class="small muted" x="34" y="124">No finished game with that name is public on this profile.</text>
    <text class="small muted" x="34" y="148">Only real finished games with a public library show a beat-it card.</text>
    <text class="small accent" x="34" y="202">gamehours.pages.dev/profile</text>`,
    }, `Game Hours beat-it card, no finished game found for ${name}`);
  }
  const gameTitle = fitText(game.name || 'Finished game', 32);
  const status = String(game.status || '').toLowerCase() === 'completed' ? 'COMPLETED' : 'BEATEN';
  const date = shortDate(game.finishedOn) || 'Date not set';
  const played = Number(game.seconds) > 0 ? formatCardTime(game.seconds) : 'No play time';
  const half = Math.max(0, Math.min(10, Math.round(Number(game.halfStars) || 0)));
  const rating = half > 0 ? `${(half / 2).toFixed(1)} / 5` : 'No rating';
  const verdict = fitText(game.verdict || '', 46);
  return svgDocument({
    profileName: name,
    content: `
    <text class="brand accent" x="34" y="44">GAME HOURS · ${status} · BEAT-IT CARD</text>
    <text class="name ink" x="34" y="86">${escapeXml(gameTitle)}</text>
    <line class="rule" x1="34" y1="102" x2="566" y2="102" stroke-width="1"/>
    <text class="label muted" x="34" y="128">PLAY TIME</text>
    <text class="value ink" x="34" y="154">${escapeXml(played)}</text>
    <text class="label muted" x="190" y="128">FINISHED</text>
    <text class="value ink" x="190" y="154">${escapeXml(date)}</text>
    <text class="label muted" x="382" y="128">RATING</text>
    <text class="value ink" x="382" y="154">${escapeXml(rating)}</text>
    ${verdict ? `<text class="top ink" x="34" y="184">${escapeXml(`“${verdict}”`)}</text>` : ''}
    <text class="small muted" x="34" y="210">Beat by ${escapeXml(name.slice(0, 10))} · Played on Game Hours</text>
    <text class="small accent" x="566" y="210" text-anchor="end">gamehours.pages.dev/profile</text>`,
  }, `Game Hours beat-it card for ${name}: ${game.name}`);
}

export function renderTopGridCard(profile) {
  if (!profile) return renderPlayerCard(null);
  const name = fitText(profile.displayName || 'Player', 32);
  const games = (Array.isArray(profile.topGames) ? profile.topGames : [])
    .filter((game) => game && String(game.name || '').trim() && Number(game.seconds) > 0)
    .slice(0, 10);
  if (!games.length) {
    return svgDocument({
      profileName: name,
      content: `
    <text class="brand accent" x="34" y="44">GAME HOURS · TOP 10</text>
    <text class="name ink" x="34" y="88">No top games yet</text>
    <text class="small muted" x="34" y="124">No public play time yet to build a top 10 grid card.</text>
    <text class="small muted" x="34" y="148">Play time uploaded to an opted-in public profile fills this grid.</text>
    <text class="small accent" x="34" y="202">gamehours.pages.dev/profile</text>`,
    }, `Game Hours top 10 grid card, no play time yet for ${name}`);
  }
  const rows = Math.ceil(games.length / 2);
  const height = 106 + rows * 58 + 34;
  const tiles = games.map((game, index) => {
    const col = index % 2;
    const row = Math.floor(index / 2);
    const x = col === 0 ? 28 : 304;
    const y = 106 + row * 58;
    const title = fitText(game.name || 'Unnamed game', 22);
    return `    <rect class="tile" x="${x}" y="${y}" width="268" height="50" rx="9"/>
    <text class="small accent" x="${x + 14}" y="${y + 32}">${index + 1}</text>
    <text class="top ink" x="${x + 38}" y="${y + 22}">${escapeXml(title)}</text>
    <text class="small muted" x="${x + 38}" y="${y + 39}">${escapeXml(formatCardTime(game.seconds))}</text>`;
  }).join('\n');
  const count = `${games.length} ${games.length === 1 ? 'game' : 'games'}`;
  return svgDocument({
    height,
    profileName: name,
    content: `
    <text class="brand accent" x="34" y="44">GAME HOURS · TOP 10</text>
    <text class="name ink" x="34" y="80">${escapeXml(name)}</text>
    <line class="rule" x1="34" y1="94" x2="566" y2="94" stroke-width="1"/>
${tiles}
    <text class="small muted" x="34" y="${height - 22}">${escapeXml(count)} by play time · Played on Game Hours</text>
    <text class="small accent" x="566" y="${height - 22}" text-anchor="end">gamehours.pages.dev/profile</text>`,
  }, `Game Hours top 10 grid card for ${name}`);
}

export function renderWeekCard(profile) {
  if (!profile) return renderPlayerCard(null);
  const name = String(profile.displayName || 'Player').slice(0, 60);
  const week = formatCardTime(profile.weekSeconds);
  const today = new Date();
  const end = Date.UTC(today.getUTCFullYear(), today.getUTCMonth(), today.getUTCDate());
  const start = end - 6 * 86400000;
  const seen = new Set();
  for (const day of Array.isArray(profile.playDays) ? profile.playDays : []) {
    const date = typeof (day && day.date) === 'string' ? day.date.trim() : '';
    const ms = Date.parse(date + 'T00:00:00Z');
    if (/^\d{4}-\d{2}-\d{2}$/.test(date) && Number.isFinite(ms) && ms >= start && ms <= end && (Number(day && day.seconds) || 0) > 0) seen.add(date);
  }
  const days = seen.size;
  const total = formatCardTime(profile.totalSeconds);
  return svgDocument({
    profileName: name,
    content: `
    <text class="brand accent" x="34" y="44">GAME HOURS · THIS WEEK</text>
    <text class="name ink" x="34" y="84">${escapeXml(name)}</text>
    <line class="rule" x1="34" y1="102" x2="566" y2="102" stroke-width="1"/>
    <text class="label muted" x="34" y="128">PLAYED THIS WEEK</text>
    <text class="value ink" x="34" y="154">${escapeXml(week)}</text>
    <text class="label muted" x="212" y="128">ALL TIME</text>
    <text class="value ink" x="212" y="154">${escapeXml(total)}</text>
    <text class="small muted" x="34" y="202">${days ? `${days} ${days === 1 ? 'day' : 'days'} with play time in the last 7 days · ` : ''}Played on Game Hours</text>
    <text class="small accent" x="566" y="202" text-anchor="end">gamehours.pages.dev/profile</text>`,
  }, `Game Hours weekly card for ${name}`);
}

export function renderPlayerCard(profile) {
  if (!profile) {
    return svgDocument({
      profileName: '',
      content: `
    <text class="brand accent" x="34" y="44">GAME HOURS</text>
    <text class="name ink" x="34" y="92">Player card</text>
    <text class="small muted" x="34" y="124">Private profile or player not found.</text>
    <text class="small muted" x="34" y="148">Only opted-in public profiles show play time on a card.</text>
    <text class="small accent" x="34" y="202">gamehours.pages.dev/profile</text>`,
    }, 'Game Hours player card, private or unknown profile');
  }
  const name = String(profile.displayName || 'Player').slice(0, 60);
  const total = formatCardTime(profile.totalSeconds);
  const top = Array.isArray(profile.topGames) && profile.topGames[0] ? profile.topGames[0] : null;
  const topLine = top
    ? `${String(top.name).slice(0, 48)} · ${formatCardTime(top.seconds)}`
    : 'No play time recorded yet';
  const last = Array.isArray(profile.recentActivity) && profile.recentActivity[0]
    ? shortDate(profile.recentActivity[0].startedAt)
    : '';
  return svgDocument({
    profileName: name,
    content: `
    <text class="brand accent" x="34" y="44">GAME HOURS</text>
    <text class="name ink" x="34" y="84">${escapeXml(name)}</text>
    <line class="rule" x1="34" y1="102" x2="566" y2="102" stroke-width="1"/>
    <text class="label muted" x="34" y="128">TOTAL PLAY TIME</text>
    <text class="value ink" x="34" y="154">${escapeXml(total)}</text>
    <text class="label muted" x="212" y="128">TOP GAME</text>
    <text class="value top ink" x="212" y="151">${escapeXml(topLine.slice(0, 33))}</text>
    <text class="small muted" x="34" y="202">${last ? `Last played ${escapeXml(last)} · ` : ''}Played on Game Hours</text>
    <text class="small accent" x="566" y="202" text-anchor="end">gamehours.pages.dev/profile</text>`,
  }, `Game Hours player card for ${name}`);
}

function svgResponse(svg, status = 200, cache = 'public, max-age=300') {
  return new Response(svg, {
    status,
    headers: {
      'content-type': 'image/svg+xml; charset=utf-8',
      'cache-control': cache,
      'x-content-type-options': 'nosniff',
      'content-security-policy': "default-src 'none'; style-src 'sha256-0HpU6hwjnNFebUghl1hl98MS1eNqwkq90OfdtOMtNqk='",
    },
  });
}

function errorResponse(status, message) {
  return new Response(JSON.stringify({ error: message }), {
    status,
    headers: { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store', 'x-content-type-options': 'nosniff' },
  });
}

export async function onRequest(context) {
  const { request, env } = context;
  const method = String(request && request.method ? request.method : 'GET').toUpperCase();
  if (method !== 'GET' && method !== 'HEAD') {
    return errorResponse(405, 'method_not_allowed');
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) return errorResponse(503, 'unavailable');
  const limit = cardLimiter.take(clientAddress(request));
  if (!limit.allowed) {
    return new Response(JSON.stringify({ error: 'rate_limited' }), {
      status: 429,
      headers: { 'content-type': 'application/json; charset=utf-8', 'cache-control': 'no-store', 'retry-after': String(limit.retryAfter) },
    });
  }
  let name = '';
  let kind = 'player';
  let game = '';
  try {
    const params = new URL(request.url).searchParams;
    name = String(params.get('name') || '').trim();
    kind = String(params.get('kind') || 'player').trim().toLowerCase() || 'player';
    game = String(params.get('game') || '').trim();
  } catch (_) {
    name = '';
    kind = 'player';
    game = '';
  }
  if (!name || name.length > NAME_MAX) return errorResponse(400, 'bad_request');
  if (!['player', 'week', 'beat', 'top10'].includes(kind)) return errorResponse(400, 'bad_request');
  if (kind === 'beat' && (!game || game.length > 200)) return errorResponse(400, 'bad_request');
  const result = await loadPublicProfile(env, name, { includeLibrary: kind === 'beat' || kind === 'top10' });
  if (!result) return errorResponse(502, 'unavailable');
  const profile = result.public === true ? result.profile : null;
  let svg;
  let cache = profile ? 'public, max-age=300' : 'no-store';
  if (kind === 'beat') {
    svg = renderBeatCard(profile, game);
    const wanted = game.toLowerCase();
    const found = Boolean(profile && Array.isArray(profile.finishedGames)
      && profile.finishedGames.some((row) => row && String(row.name || '').trim().toLowerCase() === wanted));
    if (!found) cache = 'no-store';
  } else if (kind === 'top10') {
    svg = renderTopGridCard(profile);
  } else if (kind === 'week') {
    svg = renderWeekCard(profile);
  } else {
    svg = renderPlayerCard(profile);
  }
  const response = svgResponse(svg, 200, cache);
  if (method === 'HEAD') {
    return new Response(null, { status: response.status, headers: response.headers });
  }
  return response;
}
