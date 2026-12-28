// Pure data for the 2026 wrapped film. Every number comes from one signed-in
// user's real sessions through the yearly recap in /api/summary, or from a
// share link the user made themselves. Missing values are left out (null),
// never replaced with zero. No DOM and no network call in this file, so the
// Node tests can check it directly.

export const WRAPPED_YEAR = 2026;
export const WRAPPED_DURATION = 32;

const MONTHS = [
  'January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December',
];
const MAX_NAME = 40;
const MAX_GAME = 80;
const MAX_MONTH = 20;

function whole(value) {
  const n = Number(value);
  if (!Number.isFinite(n) || n <= 0) return 0;
  return Math.round(n);
}

function count(value) {
  const n = Number(value);
  if (!Number.isFinite(n) || n <= 0) return 0;
  return Math.trunc(n);
}

function text(value, max) {
  return String(value === null || value === undefined ? '' : value)
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, max);
}

// "Player" is the app's neutral fallback name, not a person's name.
function personName(value) {
  const name = text(value, MAX_NAME);
  return /^player(?:-[0-9a-f]{6})?$/i.test(name) ? '' : name;
}

function monthName(date, short) {
  const match = String(date || '').match(/^(\d{4})-(\d{2})-\d{2}$/);
  if (match) {
    const index = Number(match[2]) - 1;
    if (index >= 0 && index < 12) return MONTHS[index];
  }
  const raw = text(short, MAX_MONTH);
  if (!raw) return '';
  const found = MONTHS.find((month) => month.toLowerCase().startsWith(raw.toLowerCase()));
  return found || raw;
}

// Big counted total as [value, unit] parts: 412h 30m, 45m or 38s.
export function totalParts(totalSeconds) {
  const total = whole(totalSeconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) return [{ value: h, unit: 'h' }, { value: m, unit: 'm' }];
  if (m > 0) return [{ value: m, unit: 'm' }];
  return [{ value: s, unit: 's' }];
}

// Short real duration used in the sentence and the text transcript.
export function shortDuration(totalSeconds) {
  const total = whole(totalSeconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) return `${h}h ${String(m).padStart(2, '0')}m`;
  if (m > 0) return `${m}m`;
  return `${s}s`;
}

// Keep only real, sane wrapped values. A missing or zero stat becomes null so
// the film and the page leave it out instead of showing 0.
export function sanitizeWrapped(raw) {
  if (!raw || typeof raw !== 'object') return null;
  const year = Number(raw.year !== undefined ? raw.year : raw.y);
  if (!Number.isInteger(year) || year < 2020 || year > 2100) return null;
  const totalSeconds = whole(raw.totalSeconds !== undefined ? raw.totalSeconds : raw.t);
  if (totalSeconds <= 0) return null;

  const out = {
    preview: raw.preview === true,
    year,
    name: personName(raw.name !== undefined ? raw.name : raw.n),
    totalSeconds,
    topGame: null,
    gamesPlayed: null,
    sessions: null,
    longestStreak: null,
    busiest: null,
  };
  const gameName = text(raw.g !== undefined ? raw.g : raw.topGame && raw.topGame.name, MAX_GAME);
  const gameSeconds = whole(raw.gs !== undefined ? raw.gs : raw.topGame && raw.topGame.seconds);
  if (gameName && gameSeconds > 0) out.topGame = { name: gameName, seconds: gameSeconds };

  const gamesPlayed = count(raw.gp !== undefined ? raw.gp : raw.gamesPlayed);
  if (gamesPlayed > 0) out.gamesPlayed = gamesPlayed;

  const sessions = count(raw.se !== undefined ? raw.se : raw.sessions);
  if (sessions > 0) out.sessions = sessions;

  const longestStreak = count(raw.ls !== undefined ? raw.ls : raw.longestStreak);
  if (longestStreak > 0) out.longestStreak = longestStreak;

  const month = text(raw.bm !== undefined ? raw.bm : raw.busiest && raw.busiest.month, MAX_MONTH);
  const monthSeconds = whole(raw.bs !== undefined ? raw.bs : raw.busiest && raw.busiest.seconds);
  if (month && monthSeconds > 0) out.busiest = { month, seconds: monthSeconds };

  return out;
}

// One real yearly recap -> wrapped state. `ok` carries the data, `empty` means
// the user has no 2026 play time yet, and `unavailable` means the recap is not
// for 2026 (so no wrapped can be claimed).
export function wrappedFromSummary(summary) {
  const year = summary && summary.recap && summary.recap.year;
  if (!year || (year.kind && year.kind !== 'year')) return { state: 'unavailable', year: WRAPPED_YEAR };
  const label = String(year.label || '').trim();
  if (label !== String(WRAPPED_YEAR)) return { state: 'unavailable', year: WRAPPED_YEAR };
  if (year.startDate && year.startDate !== `${WRAPPED_YEAR}-01-01`) return { state: 'unavailable', year: WRAPPED_YEAR };
  if (year.endDate && year.endDate !== `${WRAPPED_YEAR}-12-31`) return { state: 'unavailable', year: WRAPPED_YEAR };

  const name = personName(summary.profile && summary.profile.name);
  const totalSeconds = whole(year.totalSeconds);
  if (!year.hasSessions || totalSeconds <= 0) return { state: 'empty', year: WRAPPED_YEAR, name };

  const games = Array.isArray(year.games) ? year.games : [];
  const top = games.find((game) => game && whole(game.seconds) > 0 && text(game.name, MAX_GAME));
  const buckets = Array.isArray(year.buckets) ? year.buckets : [];
  let best = null;
  for (const bucket of buckets) {
    if (!bucket || whole(bucket.seconds) <= 0) continue;
    if (!best || whole(bucket.seconds) > whole(best.seconds)) best = bucket;
  }
  const busiest = best
    ? { month: monthName(best.date, best.label), seconds: whole(best.seconds) }
    : (year.busiest && whole(year.busiest.seconds) > 0
      ? { month: monthName(year.busiest.date, year.busiest.label), seconds: whole(year.busiest.seconds) }
      : null);

  const data = sanitizeWrapped({
    year: WRAPPED_YEAR,
    name,
    totalSeconds,
    topGame: top ? { name: top.name, seconds: top.seconds } : null,
    gamesPlayed: year.gamesPlayed,
    sessions: year.sessionCount,
    longestStreak: year.longestStreak,
    busiest,
  });
  if (!data) return { state: 'empty', year: WRAPPED_YEAR, name };
  return { state: 'ok', data };
}

// Clearly marked preview for visitors with no key. Sample numbers only for
// the public preview; a signed-in wrapped never uses this.
export function wrappedPreview() {
  return {
    preview: true,
    year: WRAPPED_YEAR,
    name: '',
    totalSeconds: 412 * 3600 + 30 * 60,
    topGame: { name: 'Hades II', seconds: 96 * 3600 + 12 * 60 },
    gamesPlayed: 23,
    sessions: 318,
    longestStreak: 41,
    busiest: { month: 'March', seconds: 62 * 3600 + 10 * 60 },
  };
}

// The plain sentence, split into plain and highlighted parts so the film can
// mark the top game without building HTML.
export function sentenceParts(data) {
  const game = data && data.topGame && data.topGame.name;
  const month = data && data.busiest && data.busiest.month;
  const monthTime = data && data.busiest ? shortDuration(data.busiest.seconds) : '';
  if (game && month) {
    return [
      { text: 'You kept coming back to ' },
      { text: game, highlight: true },
      { text: `, and ${month} was your busiest month at ${monthTime}.` },
    ];
  }
  if (game) {
    return [
      { text: 'You kept coming back to ' },
      { text: game, highlight: true },
      { text: '.' },
    ];
  }
  if (month) return [{ text: `${month} was your busiest month at ${monthTime}.` }];
  return [{ text: `You put ${shortDuration(data ? data.totalSeconds : 0)} into ${data ? data.year : WRAPPED_YEAR}.` }];
}

export function sentenceText(data) {
  return sentenceParts(data).map((part) => part.text).join('');
}

// Three-stat row: only stats with a real value, in the fixed order.
export function wrappedStats(data) {
  const stats = [];
  if (data && data.gamesPlayed) stats.push({ key: 'games', value: String(data.gamesPlayed), label: 'GAMES PLAYED', spoken: 'Games played' });
  if (data && data.sessions) stats.push({ key: 'sessions', value: String(data.sessions), label: 'SESSIONS', spoken: 'Sessions' });
  if (data && data.longestStreak) stats.push({ key: 'streak', value: String(data.longestStreak), label: 'DAYS IN A ROW', spoken: 'Longest streak, days in a row' });
  return stats.slice(0, 3);
}

function listJoin(items) {
  return items.join(' · ');
}

// Plain text version for screen readers, share text and the page transcript.
export function wrappedText(data) {
  if (!data) return '';
  const lines = [];
  lines.push(`${data.name ? `${data.name}'s` : 'Your'} ${data.year} wrapped`);
  lines.push(`Total play time: ${shortDuration(data.totalSeconds)}`);
  lines.push(sentenceText(data));
  const facts = [];
  if (data.topGame) facts.push(`Top game: ${data.topGame.name} (${shortDuration(data.topGame.seconds)})`);
  if (data.gamesPlayed) facts.push(`Games played: ${data.gamesPlayed}`);
  if (data.sessions) facts.push(`Sessions: ${data.sessions}`);
  if (data.longestStreak) facts.push(`Longest streak: ${data.longestStreak} ${data.longestStreak === 1 ? 'day' : 'days'} in a row`);
  if (data.busiest) facts.push(`Busiest month: ${data.busiest.month} (${shortDuration(data.busiest.seconds)})`);
  lines.push(listJoin(facts));
  lines.push('gamehours.pages.dev');
  return lines.join('\n');
}

// One-line share text for navigator.share.
export function wrappedShareText(data, url) {
  if (!data) return '';
  const stats = wrappedStats(data).map((stat) => `${stat.spoken.toLowerCase()}: ${stat.value}`).join(', ');
  const total = shortDuration(data.totalSeconds);
  const who = data.name ? `${data.name}'s` : 'My';
  const line = `${who} ${data.year} wrapped on Game Hours: ${total}${stats ? `, ${stats}` : ''}.`;
  return url ? `${line} ${url}` : line;
}

// ---------- share link ----------

function bytesToBase64Url(bytes) {
  let binary = '';
  for (const byte of bytes) binary += String.fromCharCode(byte);
  return btoa(binary).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
}

function base64UrlToBytes(value) {
  const clean = String(value || '').trim();
  if (!/^[A-Za-z0-9_-]+$/.test(clean)) return null;
  const padded = clean.replace(/-/g, '+').replace(/_/g, '/') + '='.repeat((4 - (clean.length % 4)) % 4);
  try {
    const binary = atob(padded);
    const bytes = new Uint8Array(binary.length);
    for (let i = 0; i < binary.length; i += 1) bytes[i] = binary.charCodeAt(i);
    return bytes;
  } catch (_) {
    return null;
  }
}

// A share link carries the wrapped numbers in the URL fragment after the #,
// so the server never sees them and nothing is published until the user
// shares the link. Only the sanitized real fields are packed.
export function encodeWrappedShare(data) {
  const clean = sanitizeWrapped(data);
  if (!clean) return '';
  const pack = { v: 1, y: clean.year, n: clean.name, t: clean.totalSeconds };
  if (clean.topGame) {
    pack.g = clean.topGame.name;
    pack.gs = clean.topGame.seconds;
  }
  if (clean.gamesPlayed) pack.gp = clean.gamesPlayed;
  if (clean.sessions) pack.se = clean.sessions;
  if (clean.longestStreak) pack.ls = clean.longestStreak;
  if (clean.busiest) {
    pack.bm = clean.busiest.month;
    pack.bs = clean.busiest.seconds;
  }
  try {
    return bytesToBase64Url(new TextEncoder().encode(JSON.stringify(pack)));
  } catch (_) {
    return '';
  }
}

export function decodeWrappedShare(code) {
  const value = String(code || '').trim();
  if (!value || value.length > 2048) return null;
  const bytes = base64UrlToBytes(value);
  if (!bytes) return null;
  try {
    const raw = JSON.parse(new TextDecoder().decode(bytes));
    if (!raw || raw.v !== 1) return null;
    return sanitizeWrapped(raw);
  } catch (_) {
    return null;
  }
}

export function wrappedShareUrl(data, base = 'https://gamehours.pages.dev') {
  const code = encodeWrappedShare(data);
  if (!code) return '';
  return `${String(base).replace(/\/+$/, '')}/wrapped#s=${code}`;
}

export function wrappedFileBase(data) {
  const year = data && Number.isInteger(data.year) ? data.year : WRAPPED_YEAR;
  return `gamehours-wrapped-${year}`;
}
