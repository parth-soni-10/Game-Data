const KEY = 'gamehours.key';
// Pure play-habit helpers for the dashboard insights and TV mode.
// Every label and number comes from the signed-in recap data; nothing is faked.

const HOUR = 3600;

function num(value) {
  const n = Number(value);
  return Number.isFinite(n) && n > 0 ? n : 0;
}

export function fmtHours(seconds) {
  const total = Math.round(num(seconds));
  const hours = Math.floor(total / 3600);
  const minutes = Math.round((total % 3600) / 60);
  if (hours <= 0) return `${minutes}m`;
  if (minutes <= 0) return `${hours}h`;
  return `${hours}h ${minutes}m`;
}

function gameList(summary) {
  const raw = summary && Array.isArray(summary.games) ? summary.games : [];
  return raw
    .filter((game) => game && typeof game.name === 'string' && game.name.trim() && num(game.seconds) > 0)
    .map((game) => ({ name: game.name.trim(), seconds: num(game.seconds) }))
    .sort((a, b) => b.seconds - a.seconds || a.name.localeCompare(b.name));
}

// A short real play-style summary from the player's own history, with the
// numbers that justify the label. Returns null when there is no history yet.
export function playStyleArchetype(summary) {
  const total = num(summary && summary.totalSeconds);
  if (!summary || total <= 0) return null;
  const games = gameList(summary);
  if (games.length === 0) return null;
  const top = games[0];
  const topShare = top.seconds / total;
  const week = (summary.recap && summary.recap.week) || {};
  const month = (summary.recap && summary.recap.month) || {};
  const sessions = Array.isArray(summary.weekSessions) ? summary.weekSessions : [];
  const weekSeconds = num(week.totalSeconds) || num(summary.weekSeconds);
  const weekCount = sessions.length;
  const avgSession = weekCount > 0 ? weekSeconds / weekCount : 0;
  const longest = sessions.reduce((max, item) => Math.max(max, num(item && item.seconds)), 0);
  const finishedMonth = num(month.finished);
  const monthGames = num(month.gamesPlayed);
  const activeDays = Array.isArray(summary.days)
    ? summary.days.filter((day) => day && num(day.seconds) > 0).length
    : 0;
  const evidence = [
    `${fmtHours(total)} across ${games.length} ${games.length === 1 ? 'game' : 'games'}`,
    `${top.name} is ${Math.round(topShare * 100)}% of all play time`,
  ];
  if (finishedMonth >= 2) {
    return {
      label: 'Finisher',
      summary: `You finish what you start: ${finishedMonth} games marked finished this month.`,
      evidence: [`${finishedMonth} games finished this month`, ...evidence],
    };
  }
  if (longest >= 3 * HOUR || avgSession >= 1.5 * HOUR) {
    const detail = longest >= 3 * HOUR
      ? `Longest session this week: ${fmtHours(longest)}.`
      : `Average session this week: ${fmtHours(avgSession)}.`;
    return {
      label: 'Marathoner',
      summary: `You settle in for long sessions. ${detail}`,
      evidence: [detail.trim(), ...evidence],
    };
  }
  if (topShare >= 0.6) {
    return {
      label: 'Focused',
      summary: `One game holds most of your time: ${top.name} at ${Math.round(topShare * 100)}% of all play time.`,
      evidence: [`${Math.round(topShare * 100)}% of play time on ${top.name}`, evidence[0]],
    };
  }
  if (monthGames >= 5 && topShare < 0.5) {
    return {
      label: 'Sampler',
      summary: `You jump between games: ${monthGames} different games this month and no single game above half your time.`,
      evidence: [`${monthGames} different games this month`, ...evidence],
    };
  }
  if (activeDays >= 4) {
    return {
      label: 'Regular',
      summary: `A steady routine: you played on ${activeDays} of the last 7 days.`,
      evidence: [`Played on ${activeDays} of the last 7 days`, ...evidence],
    };
  }
  return {
    label: 'Explorer',
    summary: `You are building your history: ${fmtHours(total)} across ${games.length} ${games.length === 1 ? 'game' : 'games'}.`,
    evidence,
  };
}

// Weekly and monthly challenges computed from the real recap data. Progress
// is the raw real amount; pct is clamped to 0..100. No participants are faked.
export function buildChallenges(summary) {
  if (!summary || num(summary.totalSeconds) <= 0) return [];
  const week = (summary.recap && summary.recap.week) || {};
  const month = (summary.recap && summary.recap.month) || {};
  const sessions = Array.isArray(summary.weekSessions) ? summary.weekSessions.length : 0;
  const list = [
    {
      id: 'week-hours',
      period: 'This week',
      title: 'Play 10 hours this week',
      kind: 'seconds',
      target: 10 * HOUR,
      progress: num(week.totalSeconds) || num(summary.weekSeconds),
    },
    {
      id: 'week-sessions',
      period: 'This week',
      title: 'Play 5 sessions this week',
      kind: 'count',
      target: 5,
      progress: sessions,
    },
    {
      id: 'week-finish',
      period: 'This week',
      title: 'Finish 1 game this week',
      kind: 'count',
      target: 1,
      progress: num(week.finished),
    },
    {
      id: 'month-hours',
      period: 'This month',
      title: 'Play 25 hours this month',
      kind: 'seconds',
      target: 25 * HOUR,
      progress: num(month.totalSeconds),
    },
    {
      id: 'month-games',
      period: 'This month',
      title: 'Play 3 different games this month',
      kind: 'count',
      target: 3,
      progress: num(month.gamesPlayed),
    },
    {
      id: 'month-finish',
      period: 'This month',
      title: 'Finish 2 games this month',
      kind: 'count',
      target: 2,
      progress: num(month.finished),
    },
  ];
  return list.map((item) => {
    const pct = Math.min(100, Math.max(0, Math.round((item.progress / item.target) * 100)));
    return { ...item, pct, done: item.progress >= item.target };
  });
}

// Active input time next to recorded time. Returns null without history;
// hasData is false (with an honest note in the UI) until active time exists.
export function activeSplit(summary) {
  if (!summary) return null;
  const recorded = num(summary.totalSeconds);
  if (recorded <= 0) return null;
  const active = Math.min(recorded, num(summary.totalActiveSeconds));
  const weekRecorded = num(summary.weekSeconds) || num((summary.recap && summary.recap.week && summary.recap.week.totalSeconds) || 0);
  const weekActive = Math.min(weekRecorded, num(summary.weekActiveSeconds));
  const sessions = Math.max(0, Math.trunc(Number(summary.activeSessionCount) || 0));
  return {
    recordedSeconds: recorded,
    activeSeconds: active,
    weekRecordedSeconds: weekRecorded,
    weekActiveSeconds: weekActive,
    pct: Math.min(100, Math.round((active / recorded) * 100)),
    hasData: active > 0 && sessions > 0,
    sessions,
  };
}

// Slides for the full-screen TV view. Empty when there is no real data.
export function tvSlides(summary) {
  const total = num(summary && summary.totalSeconds);
  if (!summary || total <= 0) return [];
  const games = gameList(summary);
  const slides = [];
  slides.push({
    kicker: 'All-time play time',
    title: fmtHours(total),
    body: `${games.length} ${games.length === 1 ? 'game' : 'games'} played`,
  });
  const week = (summary.recap && summary.recap.week) || {};
  const weekSeconds = num(week.totalSeconds) || num(summary.weekSeconds);
  slides.push({
    kicker: 'This week',
    title: fmtHours(weekSeconds),
    body: `${num(week.gamesPlayed)} ${num(week.gamesPlayed) === 1 ? 'game' : 'games'} · ${num(week.finished)} finished`,
  });
  if (games.length > 0) {
    slides.push({
      kicker: 'Top game',
      title: games[0].name,
      body: `${fmtHours(games[0].seconds)} played all time`,
    });
  }
  const archetype = playStyleArchetype(summary);
  if (archetype) {
    slides.push({
      kicker: 'Play style',
      title: archetype.label,
      body: archetype.summary,
    });
  }
  const challenges = buildChallenges(summary);
  if (challenges.length > 0) {
    const done = challenges.filter((item) => item.done).length;
    const next = challenges.find((item) => !item.done) || challenges[0];
    slides.push({
      kicker: 'Challenges',
      title: `${done} of ${challenges.length} complete`,
      body: next.done
        ? 'Every weekly and monthly challenge is done.'
        : `Next: ${next.title} (${next.pct}%)`,
    });
  }
  if (games.length > 1) {
    slides.push({
      kicker: 'Top games',
      title: games.slice(0, 3).map((game) => game.name).join(' · '),
      body: games.slice(0, 3).map((game) => fmtHours(game.seconds)).join(' · '),
    });
  }
  return slides;
}

// Controller and TV full-screen view for the dashboard.
//
// Works with keyboard (arrows, Enter, Escape, T) and a gamepad (D-pad, A/B,
// Start). The pure helpers are exported for tests; DOM wiring only runs in a
// browser. All numbers come from /api/summary for the signed-in key.


export function nextSlide(current, delta, total) {
  if (!Number.isFinite(total) || total <= 0) return 0;
  const step = Math.trunc(delta);
  return ((Math.trunc(current) + step) % total + total) % total;
}

// Turns one gamepad snapshot into an action name. `previous` is the previous
// button state so a held button does not repeat every animation frame.
export function gamepadAction(pad, previous = {}) {
  if (!pad || !Array.isArray(pad.buttons)) return null;
  const pressed = (index) => {
    const button = pad.buttons[index];
    if (!button) return false;
    return typeof button === 'object' ? button.pressed === true : button > 0.5;
  };
  const fresh = (index) => pressed(index) && !previous[index];
  if (fresh(9)) return 'toggle';
  if (fresh(12) || fresh(14)) return 'prev';
  if (fresh(13) || fresh(15)) return 'next';
  if (fresh(0)) return 'next';
  if (fresh(1)) return 'prev';
  const axisX = Array.isArray(pad.axes) ? Number(pad.axes[0]) || 0 : 0;
  if (axisX < -0.6 && !(previous.axisX < -0.6)) return 'prev';
  if (axisX > 0.6 && !(previous.axisX > 0.6)) return 'next';
  return null;
}

export function tvSlidesFromSummary(summary) {
  return tvSlides(summary);
}

function initTvMode() {
  const overlay = document.getElementById('tv-mode');
  const button = document.getElementById('tv-toggle');
  if (!overlay) return;
  let slides = [];
  let index = 0;
  let open = false;
  let loading = false;

  const canvas = overlay.querySelector('#tv-canvas');
  const kicker = overlay.querySelector('#tv-kicker');
  const title = overlay.querySelector('#tv-title');
  const body = overlay.querySelector('#tv-body');
  const counter = overlay.querySelector('#tv-counter');

  function draw() {
    if (!canvas) return;
    if (loading) {
      kicker.textContent = 'Game Hours';
      title.textContent = 'Loading your real play time…';
      body.textContent = '';
      counter.textContent = '';
      return;
    }
    if (!slides.length) {
      kicker.textContent = 'Game Hours';
      title.textContent = 'No play time yet';
      body.textContent = 'Play a game and open TV mode again.';
      counter.textContent = '';
      return;
    }
    const slide = slides[index];
    kicker.textContent = slide.kicker;
    title.textContent = slide.title;
    body.textContent = slide.body;
    counter.textContent = `${index + 1} / ${slides.length}`;
  }

  async function loadSlides() {
    loading = true;
    draw();
    let key = '';
    try { key = localStorage.getItem(KEY) || ''; } catch (_) { key = ''; }
    try {
      const res = await fetch('/api/summary', {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json' },
        body: JSON.stringify({
          key,
          tzOffset: new Date().getTimezoneOffset(),
          timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone || '',
        }),
      });
      if (!res.ok) throw new Error('summary failed');
      slides = tvSlidesFromSummary(await res.json());
    } catch (_) {
      slides = [];
    }
    loading = false;
    index = 0;
    draw();
  }

  function setOpen(next) {
    open = next;
    overlay.hidden = !open;
    document.body.classList.toggle('tv-open', open);
    if (button) button.setAttribute('aria-pressed', String(open));
    if (open) {
      loadSlides();
      if (canvas && typeof canvas.focus === 'function') canvas.focus();
    }
  }

  function move(delta) {
    if (!slides.length) return;
    index = nextSlide(index, delta, slides.length);
    draw();
  }

  tvOpenHandler = () => setOpen(true);
  if (pendingTvOpen) {
    pendingTvOpen = false;
    setOpen(true);
  }
  if (typeof window !== 'undefined') window.__ghExtrasReady = true;
  if (button) button.addEventListener('click', () => setOpen(!open));
  if (overlay) overlay.addEventListener('click', (event) => {
    if (event.target === overlay || event.target === canvas) move(1);
  });
  document.addEventListener('keydown', (event) => {
    const key = event.key;
    if (key === 't' || key === 'T') {
      if (event.target && /^(INPUT|TEXTAREA|SELECT)$/.test(event.target.tagName)) return;
      event.preventDefault();
      setOpen(!open);
      return;
    }
    if (!open) return;
    if (key === 'Escape' || key === 'Backspace') { event.preventDefault(); setOpen(false); }
    else if (key === 'ArrowRight' || key === 'ArrowDown' || key === ' ' || key === 'Enter') { event.preventDefault(); move(1); }
    else if (key === 'ArrowLeft' || key === 'ArrowUp') { event.preventDefault(); move(-1); }
  });

  let previous = { axisX: 0 };
  function pollGamepads() {
    const pads = typeof navigator.getGamepads === 'function' ? navigator.getGamepads() : [];
    for (const pad of pads) {
      if (!pad) continue;
      const action = gamepadAction(pad, previous);
      if (action === 'toggle') setOpen(!open);
      else if (open && action === 'next') move(1);
      else if (open && action === 'prev') move(-1);
      const state = {};
      (pad.buttons || []).forEach((b, i) => { state[i] = b && b.pressed; });
      const axisX = Number(pad.axes && pad.axes[0]) || 0;
      previous = Object.assign(state, { axisX });
    }
    if (typeof requestAnimationFrame === 'function') requestAnimationFrame(pollGamepads);
  }
  if (typeof navigator !== 'undefined' && typeof navigator.getGamepads === 'function'
    && typeof requestAnimationFrame === 'function') {
    requestAnimationFrame(pollGamepads);
  }
}

if (typeof document !== 'undefined') {
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', initTvMode);
  else initTvMode();
}

// Renders the play-style archetype and weekly/monthly challenges from the
// player's own real recap data. Read-only: it asks /api/summary with the key
// already stored in this browser and writes only textContent.


function text(tag, className, value) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  node.textContent = value;
  return node;
}

function renderArchetype(root, summary) {
  if (!root) return;
  root.textContent = '';
  const archetype = playStyleArchetype(summary);
  if (!archetype) {
    root.append(text('p', 'recap-note', 'Play a session to see your play style from your real history.'));
    return;
  }
  root.append(text('p', 'insight-label', 'Your play style'));
  root.append(text('p', 'insight-title', archetype.label));
  root.append(text('p', 'recap-note', archetype.summary));
  const list = document.createElement('ul');
  list.className = 'insight-evidence';
  for (const item of archetype.evidence) list.append(text('li', '', item));
  root.append(list);
}

function renderChallenges(root, summary) {
  if (!root) return;
  root.textContent = '';
  const challenges = buildChallenges(summary);
  if (challenges.length === 0) {
    root.append(text('p', 'recap-note', 'Play a session to start real weekly and monthly challenges.'));
    return;
  }
  root.append(text('p', 'insight-label', 'Weekly and monthly challenges'));
  for (const item of challenges) {
    const row = document.createElement('div');
    row.className = `challenge${item.done ? ' is-done' : ''}`;
    const head = document.createElement('div');
    head.className = 'challenge__head';
    head.append(text('strong', '', item.title));
    head.append(text('span', 'challenge__status', item.done ? 'Done' : `${item.pct}%`));
    const bar = document.createElement('div');
    bar.className = 'challenge__bar';
    bar.setAttribute('role', 'progressbar');
    bar.setAttribute('aria-label', item.title);
    bar.setAttribute('aria-valuemin', '0');
    bar.setAttribute('aria-valuemax', '100');
    bar.setAttribute('aria-valuenow', String(item.pct));
    const fill = document.createElement('span');
    fill.style.setProperty('--pct', `${item.pct}%`);
    bar.append(fill);
    const detail = item.kind === 'seconds'
      ? `${fmtHours(item.progress)} of ${fmtHours(item.target)}`
      : `${Math.round(item.progress)} of ${item.target}`;
    row.append(head, bar, text('p', 'challenge__detail', `${item.period} · ${detail}`));
    root.append(row);
  }
}

function renderActive(root, summary) {
  if (!root) return;
  root.textContent = '';
  root.append(text('p', 'insight-label', 'Active input time vs recorded time'));
  const split = activeSplit(summary);
  if (!split || !split.hasData) {
    root.append(text('p', 'recap-note', 'Active input time has not been recorded for these sessions yet. New sessions from the updated desktop app fill this in next to recorded time.'));
    return;
  }
  root.append(text('p', 'insight-title', `${fmtHours(split.activeSeconds)} active`));
  root.append(text('p', 'recap-note', `${split.pct}% of ${fmtHours(split.recordedSeconds)} recorded · ${split.sessions} sessions with active input data.`));
  const list = document.createElement('ul');
  list.className = 'insight-evidence';
  list.append(text('li', '', `Recorded: ${fmtHours(split.recordedSeconds)} · Active input: ${fmtHours(split.activeSeconds)}`));
  if (split.weekRecordedSeconds > 0) {
    list.append(text('li', '', `This week: ${fmtHours(split.weekActiveSeconds)} active of ${fmtHours(split.weekRecordedSeconds)} recorded`));
  }
  list.append(text('li', '', 'Active input means keyboard or mouse input within the last minute while the game was open.'));
  root.append(list);
}

// Real shelves and tier list uploaded from the desktop app, with the same
// limits as the server sanitizer. Empty shelves and tiers are kept honest.
export function layoutModel(summary) {
  const cleanName = (value, max = 60) => String(value || '').trim().slice(0, max);
  const shelves = (Array.isArray(summary && summary.shelves) ? summary.shelves : [])
    .map((shelf) => ({
      id: String((shelf && shelf.id) || ''),
      name: cleanName(shelf && shelf.name),
      games: (Array.isArray(shelf && shelf.games) ? shelf.games : [])
        .map((game) => cleanName(game, 200))
        .filter(Boolean),
    }))
    .filter((shelf) => shelf.name);
  const rawTiers = summary && summary.tiers && typeof summary.tiers === 'object'
    ? summary.tiers
    : null;
  const rows = (Array.isArray(rawTiers && rawTiers.rows) ? rawTiers.rows : [])
    .map((row) => ({
      id: String((row && row.id) || ''),
      label: cleanName(row && row.label, 24) || 'Tier',
      games: (Array.isArray(row && row.games) ? row.games : [])
        .map((game) => cleanName(game, 200))
        .filter(Boolean),
    }));
  const unranked = (Array.isArray(rawTiers && rawTiers.unranked) ? rawTiers.unranked : [])
    .map((game) => cleanName(game, 200))
    .filter(Boolean);
  const hasAny = shelves.some((shelf) => shelf.games.length > 0 || shelf.name)
    || rows.some((row) => row.games.length > 0);
  return { shelves, rows, unranked, hasAny };
}

function renderLayout(root, summary) {
  if (!root) return;
  const shelvesRoot = document.getElementById('shelves-view');
  const tiersRoot = document.getElementById('tiers-view');
  const model = layoutModel(summary);
  if (shelvesRoot) {
    shelvesRoot.textContent = '';
    for (const shelf of model.shelves) {
      const block = document.createElement('div');
      block.className = 'shelf';
      const head = document.createElement('div');
      head.className = 'shelf__head';
      head.append(text('strong', 'shelf__name', shelf.name));
      head.append(text('span', 'shelf__count', `${shelf.games.length} ${shelf.games.length === 1 ? 'game' : 'games'}`));
      block.append(head);
      if (shelf.games.length === 0) {
        block.append(text('p', 'recap-note', 'No games on this shelf yet.'));
      } else {
        const list = document.createElement('ul');
        list.className = 'shelf__games';
        for (const game of shelf.games) list.append(text('li', 'shelf__game', game));
        block.append(list);
      }
      shelvesRoot.append(block);
    }
  }
  if (tiersRoot) {
    tiersRoot.textContent = '';
    const ranked = model.rows.filter((row) => row.games.length > 0);
    if (ranked.length === 0) {
      if (model.shelves.length === 0) {
        tiersRoot.append(text('p', 'recap-note', 'No shelves or ranked games yet. Add them in the Library on the desktop app and they will appear here after the next upload.'));
      }
      return;
    }
    for (const row of model.rows) {
      const line = document.createElement('div');
      line.className = 'tier';
      const label = text('span', 'tier__label', row.label);
      line.append(label);
      const games = document.createElement('ul');
      games.className = 'tier__games';
      if (row.games.length === 0) {
        games.append(text('li', 'tier__empty', 'Empty'));
      } else {
        for (const game of row.games) games.append(text('li', 'tier__game', game));
      }
      line.append(games);
      tiersRoot.append(line);
    }
    if (model.unranked.length > 0) {
      const line = document.createElement('div');
      line.className = 'tier tier--unranked';
      line.append(text('span', 'tier__label', '?'));
      const games = document.createElement('ul');
      games.className = 'tier__games';
      for (const game of model.unranked) games.append(text('li', 'tier__game', game));
      line.append(games);
      tiersRoot.append(line);
    }
  }
  root.hidden = false;
}

async function loadInsights() {
  if (typeof document === 'undefined') return;
  const root = document.getElementById('insights-extra');
  if (!root) return;
  const key = (() => {
    try { return localStorage.getItem(KEY) || ''; } catch (_) { return ''; }
  })();
  if (!key) return;
  try {
    const res = await fetch('/api/summary', {
      method: 'POST',
      headers: { 'content-type': 'application/json', accept: 'application/json' },
      body: JSON.stringify({
        key,
        tzOffset: new Date().getTimezoneOffset(),
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone || '',
      }),
    });
    if (!res.ok) return;
    const summary = await res.json();
    renderArchetype(document.getElementById('archetype-panel'), summary);
    renderChallenges(document.getElementById('challenge-panel'), summary);
    renderActive(document.getElementById('active-panel'), summary);
    renderLayout(document.getElementById('shelves-section'), summary);
    root.hidden = false;
  } catch (_) {
    // The insights panel stays with its honest empty note when loading fails.
  }
}

if (typeof document !== 'undefined') {
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => { loadInsights(); });
  } else {
    loadInsights();
  }
}

// Social panel for the dashboard: per-section profile privacy, friends feed
// and opt-in guild leaderboard. Read-only public data only. Uses the key
// already stored in this browser and writes textContent, never HTML.

const PRIVACY_OPTIONS = [
  ['hours', 'Hours and play days', 'Total play time, session count and the play-day heatmap.'],
  ['library', 'Library and recent activity', 'Top games and the recent activity list.'],
  ['wrapped', 'Wrapped and play-day map', 'The play-day map shown with wrapped highlights.'],
  ['feed', 'Friends feed', 'Let people who follow you see your public activity.'],
  ['achievements', 'Achievements', 'Achievement progress where it is shown.'],
];

function el(id) {
  return document.getElementById(id);
}

function note(id, text, ok) {
  const node = el(id);
  if (!node) return;
  node.textContent = text;
  node.hidden = !text;
  if (node.classList) {
    node.classList.toggle('is-error', ok === false);
    node.classList.toggle('is-good', ok === true);
  }
}

function getKey() {
  try { return localStorage.getItem(KEY) || ''; } catch (_) { return ''; }
}

async function post(payload) {
  const res = await fetch('/api/social', {
    method: 'POST',
    headers: { 'content-type': 'application/json', accept: 'application/json' },
    body: JSON.stringify({ key: getKey(), ...payload }),
  });
  let body = null;
  try { body = await res.json(); } catch (_) { body = null; }
  return { res, body };
}

function renderPrivacy(privacy) {
  const root = el('privacy-options');
  if (!root) return;
  root.textContent = '';
  for (const [key, title, description] of PRIVACY_OPTIONS) {
    const row = document.createElement('label');
    row.className = 'privacy-row';
    const input = document.createElement('input');
    input.type = 'checkbox';
    input.id = `privacy-${key}`;
    input.checked = privacy[key] !== false;
    const text = document.createElement('span');
    text.className = 'privacy-row__text';
    const strong = document.createElement('strong');
    strong.textContent = title;
    const small = document.createElement('span');
    small.textContent = description;
    text.append(strong, small);
    row.append(input, text);
    root.append(row);
  }
}

function renderFeed(feed, following) {
  const list = el('friend-feed');
  const empty = el('friend-feed-empty');
  if (!list) return;
  list.textContent = '';
  if (!Array.isArray(feed) || feed.length === 0) {
    if (empty) {
      empty.hidden = false;
      empty.textContent = Array.isArray(following) && following.length > 0
        ? 'The players you follow have no public activity to show right now, or their feed section is private.'
        : 'Follow a public player by username to see their opted-in public activity here.';
    }
    return;
  }
  if (empty) empty.hidden = true;
  for (const item of feed) {
    const li = document.createElement('li');
    li.className = 'friend-feed__item';
    const name = document.createElement('strong');
    name.textContent = item.name;
    li.append(name);
    const recent = Array.isArray(item.recentActivity) ? item.recentActivity[0] : null;
    const detail = document.createElement('span');
    if (recent) {
      const when = new Date(recent.startedAt);
      const date = Number.isFinite(when.getTime()) ? when.toLocaleDateString() : '';
      detail.textContent = `Last played ${recent.game}${date ? ` on ${date}` : ''}`;
    } else if (item.totalSeconds > 0) {
      detail.textContent = `${Math.round(item.totalSeconds / 360) / 10} hours of public play time`;
    } else {
      detail.textContent = 'Public profile sections are limited.';
    }
    li.append(detail);
    if (Array.isArray(item.topGames) && item.topGames.length > 0) {
      const top = document.createElement('span');
      top.className = 'friend-feed__top';
      top.textContent = `Top games: ${item.topGames.map((game) => game.name).join(', ')}`;
      li.append(top);
    }
    list.append(li);
  }
}

function renderGuild(guild, available) {
  const board = el('guild-board');
  const codeBox = el('guild-code-box');
  const leave = el('guild-leave');
  if (!board) return;
  board.textContent = '';
  if (available === false) {
    if (codeBox) codeBox.hidden = true;
    if (leave) leave.hidden = true;
    board.append(Object.assign(document.createElement('p'), {
      className: 'recap-note',
      textContent: 'Guilds are not set up on this server yet. Run web/supabase/social.sql.',
    }));
    return;
  }
  if (!guild) {
    if (codeBox) codeBox.hidden = true;
    if (leave) leave.hidden = true;
    return;
  }
  if (codeBox) codeBox.hidden = false;
  if (leave) leave.hidden = false;
  const code = el('guild-code');
  if (code) code.textContent = guild.joinCode;
  const nameEl = el('guild-current-name');
  if (nameEl) nameEl.textContent = guild.name;
  if (!Array.isArray(guild.members) || guild.members.length === 0) {
    board.append(Object.assign(document.createElement('p'), {
      className: 'recap-note',
      textContent: guild.hiddenMembers > 0
        ? `${guild.hiddenMembers} member(s) keep their profile private.`
        : 'No opted-in members on the board yet.',
    }));
    return;
  }
  const list = document.createElement('ol');
  list.className = 'ranked leaderboard-list';
  for (const member of guild.members) {
    const li = document.createElement('li');
    const name = document.createElement('span');
    name.className = 'ranked__name';
    name.textContent = member.isYou ? `${member.name} (you)` : member.name;
    const seconds = document.createElement('span');
    seconds.className = 'ranked__value';
    seconds.textContent = `${Math.round(member.seconds / 360) / 10} h`;
    li.append(name, seconds);
    list.append(li);
  }
  board.append(list);
  if (guild.hiddenMembers > 0) {
    board.append(Object.assign(document.createElement('p'), {
      className: 'recap-note',
      textContent: `${guild.hiddenMembers} member(s) keep their profile private.`,
    }));
  }
}

async function refreshFeed() {
  const { res, body } = await post({ action: 'feed' });
  if (!res.ok || !body || !body.ok) {
    note('follow-note', 'Could not load the friend feed.', false);
    return;
  }
  if (body.available === false) note('follow-note', body.note || '', false);
  renderFeed(body.feed, body.following);
}

async function refreshGuild() {
  const { res, body } = await post({ action: 'guild_get' });
  if (!res.ok || !body || !body.ok) {
    renderGuild(null, false);
    return;
  }
  renderGuild(body.guild, body.available);
}

function wire() {
  const privacyRoot = el('privacy-options');
  if (!privacyRoot) return;
  const followForm = el('follow-form');
  const guildForm = el('guild-form');
  const guildJoinForm = el('guild-join-form');

  (async () => {
    try {
      const { res, body } = await post({ action: 'privacy_get' });
      if (res.ok && body && body.ok) renderPrivacy(body.privacy || {});
      await Promise.all([refreshFeed(), refreshGuild()]);
    } catch (_) {
      note('privacy-note', 'Could not load privacy settings.', false);
    }
  })();

  const save = el('save-privacy');
  if (save) save.addEventListener('click', async () => {
    const privacy = {};
    for (const [key] of PRIVACY_OPTIONS) {
      const input = el(`privacy-${key}`);
      privacy[key] = input ? input.checked : true;
    }
    note('privacy-note', 'Saving…', null);
    try {
      const { res, body } = await post({ action: 'privacy_set', privacy });
      if (res.ok && body && body.ok) {
        renderPrivacy(body.privacy);
        note('privacy-note', 'Privacy settings saved. The server hides the sections you turned off.', true);
      } else {
        note('privacy-note', (body && body.note) || 'Could not save privacy settings.', false);
      }
    } catch (_) {
      note('privacy-note', 'Could not save privacy settings.', false);
    }
  });

  if (followForm) followForm.addEventListener('submit', async (event) => {
    event.preventDefault();
    const input = el('follow-username');
    const username = input ? input.value.trim() : '';
    if (!username) return;
    note('follow-note', 'Following…', null);
    try {
      const { res, body } = await post({ action: 'follow', username });
      if (res.ok && body && body.ok) {
        note('follow-note', `Now following ${body.following}.`, true);
        if (input) input.value = '';
        await refreshFeed();
      } else {
        note('follow-note', (body && body.message) || 'Only opted-in public players can be followed.', false);
      }
    } catch (_) {
      note('follow-note', 'Could not follow that player.', false);
    }
  });

  if (guildForm) guildForm.addEventListener('submit', async (event) => {
    event.preventDefault();
    const input = el('guild-name');
    const name = input ? input.value.trim() : '';
    if (!name) return;
    note('guild-note', 'Creating guild…', null);
    try {
      const { res, body } = await post({ action: 'guild_create', name });
      if (res.ok && body && body.ok) {
        note('guild-note', `Guild "${body.guild.name}" created. Share code ${body.guild.joinCode}.`, true);
        if (input) input.value = '';
        renderGuild(body.guild, true);
      } else {
        note('guild-note', (body && body.message) || 'Could not create the guild.', false);
        if (body && body.guild) renderGuild(body.guild, true);
      }
    } catch (_) {
      note('guild-note', 'Could not create the guild.', false);
    }
  });

  if (guildJoinForm) guildJoinForm.addEventListener('submit', async (event) => {
    event.preventDefault();
    const input = el('guild-code-input');
    const code = input ? input.value.trim() : '';
    if (!code) return;
    note('guild-note', 'Joining guild…', null);
    try {
      const { res, body } = await post({ action: 'guild_join', code });
      if (res.ok && body && body.ok) {
        note('guild-note', `Joined ${body.guild.name}.`, true);
        if (input) input.value = '';
        renderGuild(body.guild, true);
      } else {
        note('guild-note', body && body.error === 'guild_not_found'
          ? 'No guild uses that join code.'
          : 'Could not join that guild.', false);
      }
    } catch (_) {
      note('guild-note', 'Could not join that guild.', false);
    }
  });

  const leave = el('guild-leave');
  if (leave) leave.addEventListener('click', async () => {
    try {
      const { res, body } = await post({ action: 'guild_leave' });
      if (res.ok && body && body.ok) {
        note('guild-note', 'Left the guild.', true);
        renderGuild(null, true);
      } else {
        note('guild-note', 'Could not leave the guild.', false);
      }
    } catch (_) {
      note('guild-note', 'Could not leave the guild.', false);
    }
  });
}

if (typeof document !== 'undefined') {
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', wire);
  else wire();
}

// ---------- lazy-loaded extras wiring ----------
let pendingTvOpen = false;
let tvOpenHandler = null;

export function openTvMode() {
  if (tvOpenHandler) tvOpenHandler();
  else pendingTvOpen = true;
}

function injectExtrasCss() {
  if (typeof document === 'undefined' || !document.head) return;
  if (document.querySelector && document.querySelector('link[href="/css/extras.css"]')) return;
  const link = document.createElement('link');
  link.rel = 'stylesheet';
  link.href = '/css/extras.css';
  document.head.append(link);
}
injectExtrasCss();
