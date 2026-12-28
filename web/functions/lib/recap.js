// Pure recap calculations shared by the browser API and the Node tests.
// Every number comes from recorded sessions and optional session entries.
// Missing ratings and finished marks are never replaced with defaults.

const DAY_MS = 86400000;
const MONTH_NAMES = [
  'January', 'February', 'March', 'April', 'May', 'June',
  'July', 'August', 'September', 'October', 'November', 'December',
];
const MONTH_SHORT = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];
const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
const STEAM_ICON_BASE = 'https://cdn.cloudflare.steamstatic.com/steam/apps';

function pad2(n) {
  return String(n).padStart(2, '0');
}

function dayNumber(date) {
  return Math.floor(Date.UTC(date.getUTCFullYear(), date.getUTCMonth(), date.getUTCDate()) / DAY_MS);
}

function dateFromNumber(num) {
  return new Date(num * DAY_MS);
}

function dateText(num) {
  const d = dateFromNumber(num);
  return `${d.getUTCFullYear()}-${pad2(d.getUTCMonth() + 1)}-${pad2(d.getUTCDate())}`;
}

function daysInMonth(year, month) {
  return new Date(Date.UTC(year, month + 1, 0)).getUTCDate();
}

function localDate(ms, tzOffset) {
  return new Date(ms - tzOffset * 60000);
}

const ZONE_FORMATTERS = new Map();

function validTimeZone(value) {
  if (typeof value !== 'string' || !value.trim()) return '';
  const zone = value.trim();
  try {
    new Intl.DateTimeFormat('en-US', { timeZone: zone });
    return zone;
  } catch {
    return '';
  }
}

function zoneFormatter(timeZone) {
  let formatter = ZONE_FORMATTERS.get(timeZone);
  if (!formatter) {
    formatter = new Intl.DateTimeFormat('en-US', {
      timeZone,
      hourCycle: 'h23',
      year: 'numeric',
      month: '2-digit',
      day: '2-digit',
      hour: '2-digit',
      minute: '2-digit',
      second: '2-digit',
    });
    ZONE_FORMATTERS.set(timeZone, formatter);
  }
  return formatter;
}

function zonedParts(ms, timeZone) {
  const parts = {};
  for (const part of zoneFormatter(timeZone).formatToParts(new Date(ms))) parts[part.type] = part.value;
  return {
    year: Number(parts.year),
    month: Number(parts.month),
    day: Number(parts.day),
    hour: Number(parts.hour) % 24,
    minute: Number(parts.minute),
    second: Number(parts.second),
  };
}

function zoneDay(ms, timeZone) {
  const p = zonedParts(ms, timeZone);
  return Math.floor(Date.UTC(p.year, p.month - 1, p.day) / DAY_MS);
}

function zoneOffset(ms, timeZone) {
  const p = zonedParts(ms, timeZone);
  const asUtc = Date.UTC(p.year, p.month - 1, p.day, p.hour, p.minute, p.second);
  return Math.round((Math.floor(ms / 1000) * 1000 - asUtc) / 60000);
}

function dayStartMs(dayNum, tz) {
  if (!tz.timeZone) return dayNum * DAY_MS + tz.tzOffset * 60000;
  const utcMidnight = dayNum * DAY_MS;
  const offset = zoneOffset(utcMidnight, tz.timeZone);
  let start = utcMidnight + offset * 60000;
  const refined = zoneOffset(start, tz.timeZone);
  if (refined !== offset) start = utcMidnight + refined * 60000;
  return start;
}

function localDayNumber(ms, tz) {
  if (tz.timeZone) return zoneDay(ms, tz.timeZone);
  return dayNumber(localDate(ms, tz.tzOffset));
}

function makeTz(tzOffset, timeZone) {
  return { tzOffset, timeZone: validTimeZone(timeZone) };
}

export function cleanRating(raw) {
  const value = Number(raw);
  if (!Number.isFinite(value)) return null;
  const rounded = Math.round(value);
  return rounded >= 1 && rounded <= 5 ? rounded : null;
}

function sessionSeconds(row) {
  const raw = Number(row.seconds);
  if (row.seconds !== null && row.seconds !== undefined && Number.isFinite(raw) && raw >= 0) {
    return Math.round(raw);
  }
  const start = Date.parse(row.started_at ?? row.startedAt);
  const end = Date.parse(row.ended_at ?? row.endedAt);
  if (Number.isFinite(start) && Number.isFinite(end) && end > start) {
    return Math.round((end - start) / 1000);
  }
  return 0;
}

function safeImageUrl(value, allowData) {
  const text = typeof value === 'string' ? value.trim() : '';
  if (!text) return '';
  if (/^https:\/\//i.test(text)) return text;
  if (allowData && /^data:image\/(?:jpeg|png|webp);base64,[a-z0-9+/=]+$/i.test(text)) return text;
  return '';
}

// A Steam cover already names the numeric app id; its small capsule works as
// an icon even for old rows saved before the icon column existed.
export function steamIconFromPoster(value) {
  const text = typeof value === 'string' ? value.trim() : '';
  const match = text.match(/^https:\/\/cdn(?:\.cloudflare|\.akamai)\.steamstatic\.com\/steam\/apps\/(\d+)\//i);
  return match ? `${STEAM_ICON_BASE}/${match[1]}/capsule_231x87.jpg` : '';
}

export function steamAppIdFromUrl(value) {
  const text = safeImageUrl(value, true);
  const match = text.match(/^https:\/\/cdn(?:\.cloudflare|\.akamai)\.steamstatic\.com\/steam\/apps\/(\d+)\//i);
  if (!match) return null;
  const id = Number(match[1]);
  return Number.isInteger(id) && id > 0 ? id : null;
}

function steamIdOrNull(value) {
  if (value === null || value === undefined || value === '') return null;
  const id = Number(value);
  return Number.isInteger(id) && id > 0 ? id : null;
}

function storeUrlOrEmpty(value) {
  const text = typeof value === 'string' ? value.trim() : '';
  return /^https:\/\/[^\s]+$/i.test(text) ? text : '';
}

// Real store link only: an explicit https store URL saved on the game, or a
// real Steam app id saved on the game or already present in its Steam cover
// URL. No id and no URL means no link; nothing is guessed from the name.
export function gameStoreInfo(row, posterUrl, iconUrl) {
  const steamAppId = steamIdOrNull(row && (row.steam_app_id ?? row.steamAppId ?? row.appid ?? row.appId))
    || steamAppIdFromUrl(posterUrl)
    || steamAppIdFromUrl(iconUrl);
  const explicit = storeUrlOrEmpty(row && (row.store_url ?? row.storeUrl));
  const storeUrl = explicit || (steamAppId ? `https://store.steampowered.com/app/${steamAppId}/` : '');
  return { steamAppId, storeUrl };
}

const GAME_STATUSES = new Set(['backlog', 'playing', 'on_hold', 'finished', 'completed', 'dropped']);

function gameMeta(row) {
  const status = String((row && row.status) || '').trim().toLowerCase();
  const date = (value) => {
    const text = String(value || '').trim();
    return /^\d{4}-\d{2}-\d{2}$/.test(text) ? text : '';
  };
  const rawHalf = Number(row && (row.half_stars ?? row.halfStars));
  return {
    status: GAME_STATUSES.has(status) ? status : '',
    startedOn: date(row && (row.started_on ?? row.startedOn)),
    finishedOn: date(row && (row.finished_on ?? row.finishedOn)),
    halfStars: Number.isFinite(rawHalf) ? Math.max(0, Math.min(10, Math.round(rawHalf))) : 0,
    verdict: String((row && row.verdict) || '').trim().slice(0, 120),
    notes: String((row && row.notes) || '').trim().slice(0, 2000),
  };
}

function gameFromRow(row) {
  const posterUrl = safeImageUrl(row.poster_url ?? row.posterUrl, true);
  const iconUrl = safeImageUrl(row.icon_url ?? row.iconUrl, true) || steamIconFromPoster(posterUrl);
  const store = gameStoreInfo(row, posterUrl, iconUrl);
  return {
    id: row.id === null || row.id === undefined ? '' : String(row.id),
    name: String(row.name || 'Unnamed game'),
    source: String(row.source || ''),
    posterUrl,
    artworkUrl: safeImageUrl(row.artwork_url ?? row.artworkUrl, false),
    iconUrl,
    igdbId: Number.isFinite(Number(row.igdb_id ?? row.igdbId)) ? Number(row.igdb_id ?? row.igdbId) : null,
    storeUrl: store.storeUrl,
    steamAppId: store.steamAppId,
    ...gameMeta(row),
  };
}

function shiftPeriod(kind, anchor, delta) {
  if (kind === 'week') return anchor + 7 * delta;
  const d = dateFromNumber(anchor);
  if (kind === 'year') {
    const year = d.getUTCFullYear() + delta;
    const day = Math.min(d.getUTCDate(), daysInMonth(year, d.getUTCMonth()));
    return Math.floor(Date.UTC(year, d.getUTCMonth(), day) / DAY_MS);
  }
  const index = d.getUTCFullYear() * 12 + d.getUTCMonth() + delta;
  const year = Math.floor(index / 12);
  const month = ((index % 12) + 12) % 12;
  const day = Math.min(d.getUTCDate(), daysInMonth(year, month));
  return Math.floor(Date.UTC(year, month, day) / DAY_MS);
}

export function periodBounds(kind, anchor) {
  const d = dateFromNumber(anchor);
  if (kind === 'week') {
    const weekday = d.getUTCDay();
    const start = anchor - ((weekday + 6) % 7);
    const end = start + 6;
    return { start, end, anchor: start, label: weekLabel(start, end) };
  }
  if (kind === 'year') {
    const start = Math.floor(Date.UTC(d.getUTCFullYear(), 0, 1) / DAY_MS);
    const end = Math.floor(Date.UTC(d.getUTCFullYear(), 11, 31) / DAY_MS);
    return { start, end, anchor: start, label: String(d.getUTCFullYear()) };
  }
  const start = Math.floor(Date.UTC(d.getUTCFullYear(), d.getUTCMonth(), 1) / DAY_MS);
  const end = Math.floor(Date.UTC(d.getUTCFullYear(), d.getUTCMonth() + 1, 0) / DAY_MS);
  return {
    start,
    end,
    anchor: start,
    label: `${MONTH_NAMES[d.getUTCMonth()]} ${d.getUTCFullYear()}`,
  };
}

function weekLabel(start, end) {
  const a = dateFromNumber(start);
  const b = dateFromNumber(end);
  const aYear = a.getUTCFullYear();
  const bYear = b.getUTCFullYear();
  if (aYear !== bYear) {
    return `${MONTH_SHORT[a.getUTCMonth()]} ${a.getUTCDate()}, ${aYear} – ${MONTH_SHORT[b.getUTCMonth()]} ${b.getUTCDate()}, ${bYear}`;
  }
  if (a.getUTCMonth() !== b.getUTCMonth()) {
    return `${MONTH_SHORT[a.getUTCMonth()]} ${a.getUTCDate()} – ${MONTH_SHORT[b.getUTCMonth()]} ${b.getUTCDate()}, ${bYear}`;
  }
  return `${MONTH_SHORT[a.getUTCMonth()]} ${a.getUTCDate()} – ${b.getUTCDate()}, ${bYear}`;
}

function previousLabel(kind, start) {
  const d = dateFromNumber(start);
  if (kind === 'week') return 'last week';
  if (kind === 'year') return String(d.getUTCFullYear() - 1);
  const month = (d.getUTCMonth() + 11) % 12;
  return MONTH_NAMES[month];
}

function splitByLocalDay(startMs, seconds, tz) {
  const chunks = [];
  let cursor = Math.floor(startMs / 1000) * 1000;
  let remainingMs = seconds * 1000;
  for (let guard = 0; remainingMs > 0 && guard < 4000; guard += 1) {
    const day = localDayNumber(cursor, tz);
    let boundary = dayStartMs(day + 1, tz);
    if (!(boundary > cursor)) boundary = cursor + DAY_MS;
    const take = Math.min(remainingMs, boundary - cursor);
    if (take <= 0) break;
    chunks.push({ day, seconds: take / 1000 });
    cursor += take;
    remainingMs -= take;
  }
  return chunks;
}

function normalizedSessions(sessions) {
  const out = [];
  for (const row of Array.isArray(sessions) ? sessions : []) {
    if (!row || typeof row !== 'object') continue;
    const start = Date.parse(row.started_at ?? row.startedAt);
    if (!Number.isFinite(start)) continue;
    const seconds = sessionSeconds(row);
    if (seconds <= 0) continue;
    const gameId = row.game_id ?? row.gameId;
    out.push({
      gameKey: gameId === null || gameId === undefined ? '' : String(gameId),
      start,
      end: start + seconds * 1000,
      seconds,
      rating: cleanRating(row.rating),
      finished: row.finished === true || row.finished === 'true',
    });
  }
  return out;
}

function totalInRange(list, start, end, tz) {
  const startMs = dayStartMs(start, tz);
  const endMs = dayStartMs(end + 1, tz);
  let total = 0;
  for (const session of list) {
    if (session.start >= endMs || session.end <= startMs) continue;
    for (const chunk of splitByLocalDay(session.start, session.seconds, tz)) {
      if (chunk.day >= start && chunk.day <= end) total += chunk.seconds;
    }
  }
  return total;
}

function buildBuckets(kind, start, end) {
  if (kind === 'year') {
    const d = dateFromNumber(start);
    const out = [];
    for (let month = 0; month < 12; month += 1) {
      const from = Math.floor(Date.UTC(d.getUTCFullYear(), month, 1) / DAY_MS);
      const to = Math.floor(Date.UTC(d.getUTCFullYear(), month + 1, 0) / DAY_MS);
      out.push({
        date: dateText(from),
        label: MONTH_SHORT[month],
        from,
        to,
        seconds: 0,
      });
    }
    return out;
  }
  const out = [];
  for (let day = start; day <= end; day += 1) {
    out.push({ date: dateText(day), label: `${MONTH_SHORT[dateFromNumber(day).getUTCMonth()]} ${dateFromNumber(day).getUTCDate()}`, from: day, to: day, seconds: 0 });
  }
  return out;
}

export function buildRecapPeriod(games, sessions, kind, anchor, tzOffset, nowMs, timeZone = '') {
  const tz = makeTz(tzOffset, timeZone);
  const bounds = periodBounds(kind, anchor);
  const { start, end } = bounds;
  const cache = normalizedSessions(sessions);
  const buckets = buildBuckets(kind, start, end);
  const startMs = dayStartMs(start, tz);
  const endMs = dayStartMs(end + 1, tz);

  const byGame = new Map();
  for (const game of Array.isArray(games) ? games : []) {
    if (!game || typeof game !== 'object') continue;
    const item = gameFromRow(game);
    byGame.set(item.id, { ...item, seconds: 0 });
  }

  let totalSeconds = 0;
  let ratingSum = 0;
  let ratedCount = 0;
  let sessionCount = 0;
  const finished = new Set();
  // Local day number -> seconds played on that day inside this period. Used
  // for the longest run of days in a row that have real play time.
  const playByDay = new Map();

  for (const session of cache) {
    if (session.start >= endMs || session.end <= startMs) continue;
    let sessionGame = null;
    for (const chunk of splitByLocalDay(session.start, session.seconds, tz)) {
      let bucket = null;
      if (kind === 'year') {
        const dayDate = dateFromNumber(chunk.day);
        bucket = buckets[dayDate.getUTCMonth()];
        if (chunk.day < start || chunk.day > end) bucket = null;
      } else if (chunk.day >= start && chunk.day <= end) {
        bucket = buckets[chunk.day - start];
      }
      if (!bucket) continue;
      bucket.seconds += chunk.seconds;
      totalSeconds += chunk.seconds;
      playByDay.set(chunk.day, (playByDay.get(chunk.day) || 0) + chunk.seconds);
      if (!sessionGame) {
        let game = byGame.get(session.gameKey);
        if (!game) {
          game = {
            id: session.gameKey,
            name: 'Removed game',
            source: '',
            posterUrl: '',
            artworkUrl: '',
            iconUrl: '',
            igdbId: null,
            status: '',
            startedOn: '',
            finishedOn: '',
            halfStars: 0,
            verdict: '',
            notes: '',
            seconds: 0,
          };
          byGame.set(session.gameKey, game);
        }
        sessionGame = game;
      }
      sessionGame.seconds += chunk.seconds;
    }
    if (!sessionGame) continue;
    sessionCount += 1;

    const gameKey = session.gameKey || sessionGame.name;
    if (session.rating !== null) {
      ratingSum += session.rating;
      ratedCount += 1;
    }
    if (session.finished) finished.add(gameKey);
  }

  const gameList = [...byGame.values()]
    .filter((game) => game.seconds > 0)
    .sort((a, b) => b.seconds - a.seconds || a.name.localeCompare(b.name));

  let busiest = null;
  for (const bucket of buckets) {
    if (bucket.seconds > 0 && (!busiest || bucket.seconds > busiest.seconds)) {
      busiest = { index: buckets.indexOf(bucket), label: bucket.label, date: bucket.date, seconds: bucket.seconds };
    }
  }

  // Longest run of consecutive local days with play time in this period.
  let longestStreak = 0;
  let streakStart = '';
  let streakEnd = '';
  let run = 0;
  let previousDay = null;
  for (const day of [...playByDay.keys()].sort((a, b) => a - b)) {
    run = previousDay !== null && day === previousDay + 1 ? run + 1 : 1;
    if (run > longestStreak) {
      longestStreak = run;
      streakStart = dateText(day - run + 1);
      streakEnd = dateText(day);
    }
    previousDay = day;
  }

  const prevBounds = periodBounds(kind, shiftPeriod(kind, bounds.anchor, -1));
  const previousSeconds = totalInRange(cache, prevBounds.start, prevBounds.end, tz);
  const changePercent = previousSeconds > 0
    ? Math.round(((totalSeconds - previousSeconds) / previousSeconds) * 100)
    : null;

  const top = gameList[0];
  const avg = ratedCount > 0 ? Math.round((ratingSum / ratedCount) * 10) / 10 : null;

  return {
    kind,
    label: bounds.label,
    startDate: dateText(start),
    endDate: dateText(end),
    previousLabel: previousLabel(kind, start),
    totalSeconds,
    gamesPlayed: gameList.length,
    sessionCount,
    longestStreak,
    streakStart,
    streakEnd,
    finished: finished.size,
    averageRating: avg,
    ratedCount,
    changePercent,
    previousSeconds,
    buckets: buckets.map((bucket) => ({ date: bucket.date, label: bucket.label, seconds: bucket.seconds })),
    busiest,
    games: gameList.map((game) => ({
      name: game.name,
      source: game.source,
      seconds: game.seconds,
      posterUrl: game.posterUrl,
      artworkUrl: game.artworkUrl,
      iconUrl: game.iconUrl,
      igdbId: game.igdbId,
      storeUrl: game.storeUrl,
      steamAppId: game.steamAppId,
      status: game.status || '',
      startedOn: game.startedOn || '',
      finishedOn: game.finishedOn || '',
      halfStars: game.halfStars || 0,
      verdict: game.verdict || '',
      notes: game.notes || '',
    })),
    heroArtUrl: top ? top.artworkUrl || top.posterUrl : '',
    heroPosterUrl: top ? top.posterUrl || top.artworkUrl : '',
    hasSessions: totalSeconds > 0,
  };
}

export function buildRecap(games, sessions, tzOffset, nowMs, anchorDate, timeZone = '') {
  const tz = makeTz(tzOffset, timeZone);
  let anchor = localDayNumber(Number.isFinite(nowMs) ? nowMs : Date.now(), tz);
  if (typeof anchorDate === 'string') {
    const match = anchorDate.trim().match(/^(\d{4})-(\d{2})-(\d{2})$/);
    if (match) {
      const year = Number(match[1]);
      const month = Number(match[2]);
      const day = Number(match[3]);
      const value = Date.UTC(year, month - 1, day);
      const check = new Date(value);
      if (
        year >= 2000 && year <= 2200 &&
        check.getUTCFullYear() === year &&
        check.getUTCMonth() === month - 1 &&
        check.getUTCDate() === day
      ) {
        anchor = Math.floor(value / DAY_MS);
      }
    }
  }
  return {
    anchor: dateText(anchor),
    week: buildRecapPeriod(games, sessions, 'week', anchor, tzOffset, nowMs, tz.timeZone),
    month: buildRecapPeriod(games, sessions, 'month', anchor, tzOffset, nowMs, tz.timeZone),
    year: buildRecapPeriod(games, sessions, 'year', anchor, tzOffset, nowMs, tz.timeZone),
  };
}

export function shiftAnchorDate(kind, anchorDate, delta) {
  const match = String(anchorDate || '').match(/^(\d{4})-(\d{2})-(\d{2})$/);
  const base = match
    ? Math.floor(Date.UTC(Number(match[1]), Number(match[2]) - 1, Number(match[3])) / DAY_MS)
    : dayNumber(new Date());
  return dateText(shiftPeriod(kind, base, delta));
}

export { WEEKDAYS, MONTH_NAMES };
