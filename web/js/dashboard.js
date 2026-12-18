// Recap dashboard: read only. Reads the key from localStorage, asks
// /api/summary for the numbers and draws loading, error, empty and data states.
// Each game in the manage list can mark an app as not a game (POST /api/app-rule)
// or delete it behind one confirm. Game names and profile names are set with
// textContent, never as HTML.

import { weekExportName, weekExportText } from './week-export.js';

(() => {
  'use strict';

  const STORAGE_KEY = 'gamehours.key';
  const THEME_KEY = 'gamehours.theme';
  const TIMEOUT_MS = 15000;
  const NS = 'http://www.w3.org/2000/svg';
  const MOODS = ['funny', 'scary', 'cozy', 'tense', 'emotional'];
  const MONTHS = [
    'January', 'February', 'March', 'April', 'May', 'June',
    'July', 'August', 'September', 'October', 'November', 'December',
  ];
  const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
  const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)');

  const els = {
    loading: document.getElementById('state-loading'),
    loadingTitle: document.getElementById('loading-title'),
    error: document.getElementById('state-error'),
    errorTitle: document.getElementById('error-title'),
    errorText: document.getElementById('error-text'),
    retry: document.getElementById('retry'),
    empty: document.getElementById('state-empty'),
    emptyTitle: document.getElementById('empty-title'),
    again: document.getElementById('again'),
    view: document.getElementById('recap-view'),
    controls: document.getElementById('recap-controls'),
    tabs: [...document.querySelectorAll('[data-period]')],
    prev: document.getElementById('period-prev'),
    next: document.getElementById('period-next'),
    hero: document.getElementById('recap-hero'),
    art: document.getElementById('hero-art'),
    periodLabel: document.getElementById('recap-period-label'),
    subtitle: document.getElementById('recap-subtitle'),
    heading: document.getElementById('recap-heading'),
    total: document.getElementById('recap-total'),
    exact: document.getElementById('recap-exact'),
    games: document.getElementById('stat-games'),
    finished: document.getElementById('stat-finished'),
    rating: document.getElementById('stat-rating'),
    ratingNote: document.getElementById('stat-rating-note'),
    moods: document.getElementById('stat-moods'),
    mood: document.getElementById('mood-headline'),
    change: document.getElementById('period-change'),
    who: document.getElementById('profile-name'),
    content: document.getElementById('recap-content'),
    periodEmpty: document.getElementById('period-empty'),
    againPeriod: document.getElementById('again-period'),
    bars: document.getElementById('recap-bars'),
    barsNote: document.getElementById('bars-note'),
    busiest: document.getElementById('busiest-label'),
    gameCount: document.getElementById('game-count'),
    gamesChip: document.getElementById('games-chip'),
    manageChip: document.getElementById('manage-chip'),
    posterGrid: document.getElementById('recap-games'),
    gameList: document.getElementById('games'),
    gamesTitle: document.getElementById('games-title'),
    truncatedNote: document.getElementById('truncated-note'),
    moodChart: document.getElementById('mood-chart'),
    moodLegend: document.getElementById('mood-legend'),
    moodNote: document.getElementById('mood-note'),
    fiveStar: document.getElementById('five-star'),
    starsNote: document.getElementById('stars-note'),
    signOut: document.getElementById('sign-out'),
    exportWeek: document.getElementById('export-week'),
    actionNote: document.getElementById('action-note'),
    accountRoot: document.getElementById('account'),
    accountButton: document.getElementById('account-button'),
    accountMenu: document.getElementById('account-menu'),
    confirmDialog: document.getElementById('confirm-dialog'),
    confirmTitle: document.getElementById('confirm-title'),
    confirmMessage: document.getElementById('confirm-message'),
    confirmPanel: document.getElementById('confirm-panel'),
    confirmOk: document.getElementById('confirm-ok'),
    confirmCancel: document.getElementById('confirm-cancel'),
    confirmClose: document.getElementById('confirm-close'),
    confirmBackdrop: document.getElementById('confirm-backdrop'),
    themeToggle: document.getElementById('theme-toggle'),
    heroKindChip: document.getElementById('hero-kind-chip'),
    shareBar: document.getElementById('share-bar'),
    shareLegend: document.getElementById('share-legend'),
    glancePeriod: document.getElementById('glance-period'),
    glanceChip: document.getElementById('glance-chip'),
    statBusiest: document.getElementById('stat-busiest'),
    statTopGame: document.getElementById('stat-top-game'),
    statTopGameTime: document.getElementById('stat-top-game-time'),
    statTotal: document.getElementById('stat-total'),
    statTotalNote: document.getElementById('stat-total-note'),
    statGamesNote: document.getElementById('stat-games-note'),
    kpiSpark: document.getElementById('kpi-spark'),
    topGames: document.getElementById('top-games'),
    rankedNote: document.getElementById('ranked-note'),
    sideWeekTotal: document.getElementById('side-week-total'),
    sideWeekRange: document.getElementById('side-week-range'),
    sideWeekBars: document.getElementById('side-week-bars'),
    sideAvatar: document.getElementById('side-avatar'),
    sideName: document.getElementById('side-name'),
    navRhythmCount: document.getElementById('nav-rhythm-count'),
    navGamesCount: document.getElementById('nav-games-count'),
    navMoodCount: document.getElementById('nav-mood-count'),
    navStarCount: document.getElementById('nav-star-count'),
    navManageCount: document.getElementById('nav-manage-count'),
    leaderboard: document.getElementById('leaderboard'),
    usernameForm: document.getElementById('username-form'),
    usernameInput: document.getElementById('leaderboard-username'),
    saveUsername: document.getElementById('save-username'),
    accountNote: document.getElementById('leaderboard-account-note'),
    optIn: document.getElementById('leaderboard-opt-in'),
    current: document.getElementById('leaderboard-current'),
    leaderboardGames: document.getElementById('leaderboard-games'),
    leaderboardUsers: document.getElementById('leaderboard-users'),
    leaderboardGamesEmpty: document.getElementById('leaderboard-games-empty'),
    leaderboardUsersEmpty: document.getElementById('leaderboard-users-empty'),
    leaderboardStatus: document.getElementById('leaderboard-status'),
  };
  const retryLabel = els.retry.querySelector('.btn__text');

  let kind = 'month';
  let anchor = '';
  let data = null;
  let busy = false;
  let requestId = 0;

  function focusEl(el) {
    if (el && typeof el.focus === 'function') el.focus();
  }

  function setText(el, text) {
    if (el) el.textContent = text;
  }

  function div(className) {
    const node = document.createElement('div');
    node.className = className;
    return node;
  }

  function span(className, text) {
    const node = document.createElement('span');
    node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function makeIcon(sprite, name) {
    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('class', 'icon');
    svg.setAttribute('aria-hidden', 'true');
    svg.setAttribute('focusable', 'false');
    const use = document.createElementNS(NS, 'use');
    use.setAttribute('href', `/assets/icons/${sprite}.svg#${name}`);
    svg.appendChild(use);
    return svg;
  }

  function svgEl(tag, attrs) {
    const node = document.createElementNS(NS, tag);
    if (attrs) {
      for (const [key, value] of Object.entries(attrs)) node.setAttribute(key, String(value));
    }
    return node;
  }

  function labelNode(text) {
    const node = document.createElement('span');
    node.textContent = text;
    return node;
  }

  // ---------- theme ----------

  const themeRoot = document.documentElement;
  const darkQuery = (() => {
    try {
      return window.matchMedia('(prefers-color-scheme: dark)');
    } catch (_) {
      return null;
    }
  })();

  function storedTheme() {
    try {
      const value = localStorage.getItem(THEME_KEY);
      return value === 'light' || value === 'dark' ? value : '';
    } catch (_) {
      return '';
    }
  }

  function resolvedTheme() {
    const saved = storedTheme();
    if (saved) return saved;
    return darkQuery && darkQuery.matches ? 'dark' : 'light';
  }

  function applyTheme(theme) {
    const next = theme === 'dark' ? 'dark' : 'light';
    try {
      themeRoot.dataset.theme = next;
      if (themeRoot.classList) {
        themeRoot.classList.toggle('theme-dark', next === 'dark');
        themeRoot.classList.toggle('theme-light', next === 'light');
      }
    } catch (_) {
      // Nothing to apply on a minimal DOM.
    }
    if (els.themeToggle) {
      els.themeToggle.setAttribute(
        'aria-label',
        next === 'dark' ? 'Switch to light theme' : 'Switch to dark theme',
      );
      if (els.themeToggle.classList) els.themeToggle.classList.toggle('is-dark', next === 'dark');
    }
    const metas = typeof document.querySelectorAll === 'function'
      ? [...document.querySelectorAll('meta[name="theme-color"]')]
      : [];
    for (const meta of metas) {
      if (meta && typeof meta.setAttribute === 'function') {
        meta.setAttribute('content', next === 'dark' ? '#0a0a09' : '#f1f1ee');
      }
    }
  }

  applyTheme(resolvedTheme());

  if (els.themeToggle) {
    els.themeToggle.addEventListener('click', () => {
      const next = resolvedTheme() === 'dark' ? 'light' : 'dark';
      try {
        localStorage.setItem(THEME_KEY, next);
      } catch (_) {
        // Private mode: the switch still applies for this visit.
      }
      applyTheme(next);
    });
  }
  if (darkQuery && typeof darkQuery.addEventListener === 'function') {
    darkQuery.addEventListener('change', () => {
      if (!storedTheme()) applyTheme(resolvedTheme());
    });
  }

  // ---------- sidebar nav ----------

  const navLinks = typeof document.querySelectorAll === 'function'
    ? [...document.querySelectorAll('[data-nav]')]
    : [];
  function setActiveNav(active) {
    for (const other of navLinks) {
      if (!other) continue;
      const on = other === active;
      if (other.classList) other.classList.toggle('is-active', on);
      if (on && typeof other.setAttribute === 'function') other.setAttribute('aria-current', 'true');
      else if (typeof other.removeAttribute === 'function') other.removeAttribute('aria-current');
    }
  }
  function syncNavFromHash() {
    let current = navLinks[0];
    try {
      const hash = decodeURIComponent(location.hash || '');
      const match = navLinks.find((link) => link.getAttribute('href') === hash);
      if (match) current = match;
    } catch (_) {
      // Keep the first row when the hash is not a section anchor.
    }
    setActiveNav(current);
  }
  for (const link of navLinks) {
    link.addEventListener('click', () => setActiveNav(link));
  }
  if (typeof window.addEventListener === 'function') {
    window.addEventListener('hashchange', syncNavFromHash);
  }
  syncNavFromHash();

  // ---------- account menu ----------

  function menuItems() {
    if (!els.accountMenu || typeof els.accountMenu.querySelectorAll !== 'function') return [];
    return [...els.accountMenu.querySelectorAll('[role="menuitem"]')];
  }

  function accountOpen() {
    return Boolean(els.accountMenu && !els.accountMenu.hidden);
  }

  function closeAccountMenu(restoreFocus = false) {
    if (!els.accountMenu || els.accountMenu.hidden) return;
    els.accountMenu.hidden = true;
    if (els.accountButton) els.accountButton.setAttribute('aria-expanded', 'false');
    if (restoreFocus) focusEl(els.accountButton);
  }

  function openAccountMenu(focus = 'first') {
    if (!els.accountMenu || !els.accountButton) return;
    els.accountMenu.hidden = false;
    els.accountButton.setAttribute('aria-expanded', 'true');
    const items = menuItems();
    if (!items.length) return;
    focusEl(focus === 'last' ? items[items.length - 1] : items[0]);
  }

  if (els.accountButton && els.accountMenu) {
    els.accountButton.addEventListener('click', () => {
      if (accountOpen()) closeAccountMenu();
      else openAccountMenu('first');
    });
    els.accountButton.addEventListener('keydown', (event) => {
      if (event.key === 'ArrowDown') {
        event.preventDefault();
        openAccountMenu('first');
      } else if (event.key === 'ArrowUp') {
        event.preventDefault();
        openAccountMenu('last');
      } else if (event.key === 'Escape') {
        closeAccountMenu(true);
      }
    });
    els.accountMenu.addEventListener('keydown', (event) => {
      const items = menuItems();
      if (!items.length) return;
      const index = items.indexOf(document.activeElement);
      if (event.key === 'ArrowDown') {
        event.preventDefault();
        focusEl(items[(index + 1) % items.length]);
      } else if (event.key === 'ArrowUp') {
        event.preventDefault();
        focusEl(items[(index - 1 + items.length) % items.length]);
      } else if (event.key === 'Home') {
        event.preventDefault();
        focusEl(items[0]);
      } else if (event.key === 'End') {
        event.preventDefault();
        focusEl(items[items.length - 1]);
      } else if (event.key === 'Escape') {
        event.preventDefault();
        closeAccountMenu(true);
      } else if (event.key === 'Tab') {
        closeAccountMenu();
      }
    });
    els.accountMenu.addEventListener('click', (event) => {
      const target = event && event.target;
      if (target && typeof target.closest === 'function' && target.closest('[role="menuitem"]')) {
        closeAccountMenu();
      }
    });
    if (typeof document.addEventListener === 'function') {
      document.addEventListener('click', (event) => {
        if (!accountOpen()) return;
        const target = event && event.target;
        if (els.accountRoot && typeof els.accountRoot.contains === 'function' && target && els.accountRoot.contains(target)) return;
        closeAccountMenu();
      });
    }
  }

  // ---------- confirm dialog ----------

  let pendingConfirm = null;
  let confirmReturnFocus = null;

  function dialogFocusables() {
    if (!els.confirmPanel || typeof els.confirmPanel.querySelectorAll !== 'function') return [];
    return [...els.confirmPanel.querySelectorAll('button, a[href], input, select, textarea, [tabindex]')]
      .filter((item) => {
        if (item.disabled || item.hidden) return false;
        if (typeof item.tabIndex === 'number' && item.tabIndex < 0) return false;
        if (typeof item.getClientRects === 'function' && item.getClientRects().length === 0) return false;
        return true;
      });
  }

  function setBackgroundInert(inert) {
    if (typeof document.querySelector !== 'function') return;
    for (const selector of ['.skip', '.recap-canvas', '.recap-footer']) {
      const node = document.querySelector(selector);
      if (node) node.inert = inert;
    }
  }

  function openConfirm(action, game, trigger) {
    if (!els.confirmDialog) return;
    const name = String((game && game.name) || 'this app');
    pendingConfirm = { action, game, trigger };
    confirmReturnFocus = trigger || document.activeElement;
    els.confirmDialog.dataset.action = action;
    els.confirmTitle.textContent = action === 'delete' ? `Delete ${name} from your library?` : `Hide ${name}?`;
    els.confirmMessage.textContent = action === 'delete'
      ? `Delete ${name} from your web profile now? The desktop app keeps its local copy and can upload it again at the next launch. Use Delete from library in the desktop app to remove both.`
      : `Hide ${name} on your dashboard and desktop app? You can undo this in the desktop app under Settings.`;
    els.confirmOk.textContent = action === 'delete' ? 'Delete from library' : 'Hide app';
    els.confirmOk.className = action === 'delete'
      ? 'recap-button recap-button--danger'
      : 'recap-button recap-button--primary';
    els.confirmDialog.hidden = false;
    if (document.body && document.body.classList) document.body.classList.add('recap-dialog-open');
    setBackgroundInert(true);
    closeAccountMenu();
    focusEl(els.confirmCancel || els.confirmOk);
  }

  function closeConfirm(restore = true) {
    if (!els.confirmDialog || els.confirmDialog.hidden) return;
    els.confirmDialog.hidden = true;
    if (document.body && document.body.classList) document.body.classList.remove('recap-dialog-open');
    setBackgroundInert(false);
    pendingConfirm = null;
    const target = confirmReturnFocus;
    confirmReturnFocus = null;
    if (restore && target && target.isConnected !== false) focusEl(target);
  }

  if (els.confirmDialog && els.confirmOk && els.confirmCancel) {
    els.confirmCancel.addEventListener('click', () => closeConfirm(true));
    if (els.confirmClose) els.confirmClose.addEventListener('click', () => closeConfirm(true));
    if (els.confirmBackdrop) els.confirmBackdrop.addEventListener('click', () => closeConfirm(true));
    els.confirmOk.addEventListener('click', () => {
      const pending = pendingConfirm;
      closeConfirm(false);
      if (pending) sendRule(pending.action, pending.game, pending.trigger);
    });
    els.confirmDialog.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') {
        event.preventDefault();
        closeConfirm(true);
        return;
      }
      if (event.key !== 'Tab') return;
      const items = dialogFocusables();
      if (items.length < 2) return;
      const first = items[0];
      const last = items[items.length - 1];
      if (event.shiftKey && document.activeElement === first) {
        event.preventDefault();
        focusEl(last);
      } else if (!event.shiftKey && document.activeElement === last) {
        event.preventDefault();
        focusEl(first);
      }
    });
  }

  function getKey() {
    try {
      return localStorage.getItem(STORAGE_KEY);
    } catch (_) {
      return null;
    }
  }

  function clearKey() {
    try {
      localStorage.removeItem(STORAGE_KEY);
    } catch (_) {
      // Nothing to clear.
    }
  }

  if (els.signOut) {
    els.signOut.addEventListener('click', () => {
      closeAccountMenu();
      clearKey();
      location.assign('/login');
    });
  }

  // ---------- formatting ----------

  function clampSeconds(seconds) {
    return Math.max(0, Math.round(Number(seconds) || 0));
  }

  function formatBig(seconds) {
    const total = clampSeconds(seconds);
    const hours = Math.floor(total / 3600);
    if (hours > 0) return `${hours}h`;
    const minutes = Math.floor(total / 60);
    if (minutes > 0) return `${minutes}m`;
    return `${total}s`;
  }

  function formatDuration(seconds) {
    const total = clampSeconds(seconds);
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const s = total % 60;
    if (h > 0) return `${h}h ${String(m).padStart(2, '0')}m`;
    if (m > 0) return `${m}m`;
    return `${s}s`;
  }

  function formatFull(seconds) {
    const total = clampSeconds(seconds);
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const s = total % 60;
    const parts = [];
    if (h > 0) parts.push(`${h}h`);
    if (h > 0 || m > 0) parts.push(`${String(m).padStart(2, '0')}m`);
    parts.push(`${String(s).padStart(2, '0')}s`);
    return parts.join(' ');
  }

  function initials(name) {
    const words = String(name || '').trim().split(/\s+/).filter(Boolean);
    const letters = words.slice(0, 2).map((word) => Array.from(word)[0] || '').join('');
    return (letters || '?').toUpperCase();
  }

  function safeImage(value) {
    const text = typeof value === 'string' ? value.trim() : '';
    if (/^https:\/\//i.test(text)) return text;
    if (/^data:image\/(?:jpeg|png|webp);base64,[a-z0-9+/=]+$/i.test(text)) return text;
    return '';
  }

  function parseDay(iso) {
    const parts = String(iso || '').split('-').map(Number);
    return new Date(parts[0] || 1970, (parts[1] || 1) - 1, parts[2] || 1);
  }

  function shiftDate(iso, step, delta) {
    const d = parseDay(iso);
    if (step === 'week') d.setDate(d.getDate() + delta * 7);
    else if (step === 'year') d.setFullYear(d.getFullYear() + delta);
    else {
      const day = d.getDate();
      d.setDate(1);
      d.setMonth(d.getMonth() + delta);
      const last = new Date(d.getFullYear(), d.getMonth() + 1, 0).getDate();
      d.setDate(Math.min(day, last));
    }
    const y = d.getFullYear();
    const m = String(d.getMonth() + 1).padStart(2, '0');
    const day = String(d.getDate()).padStart(2, '0');
    return `${y}-${m}-${day}`;
  }

  function currentPeriod() {
    return (data && data.recap && data.recap[kind]) || null;
  }

  // ---------- drawing ----------

  function makePoster(name, posterUrl, label) {
    const box = document.createElement('div');
    box.className = 'poster-tile__art';
    const src = safeImage(posterUrl);
    if (src) {
      const img = document.createElement('img');
      img.src = src;
      img.alt = '';
      img.loading = 'lazy';
      img.decoding = 'async';
      img.addEventListener('error', () => {
        img.remove();
        box.classList.add('is-placeholder');
        const fallback = document.createElement('span');
        fallback.className = 'poster-placeholder';
        fallback.textContent = initials(name);
        box.prepend(fallback);
      });
      box.appendChild(img);
    } else {
      box.classList.add('is-placeholder');
      const fallback = document.createElement('span');
      fallback.className = 'poster-placeholder';
      fallback.textContent = initials(name);
      box.appendChild(fallback);
    }
    const time = document.createElement('span');
    time.className = 'poster-tile__time';
    time.textContent = label;
    box.appendChild(time);
    return box;
  }

  function niceAxisMax(seconds) {
    const max = Math.max(0, Math.round(Number(seconds) || 0));
    if (max <= 0) return 60;
    if (max <= 60) return Math.ceil(max / 5) * 5;
    if (max <= 3600) return Math.ceil(max / 60) * 60;
    return Math.ceil(max / 3600) * 3600;
  }

  function bucketDayLabel(bucket, periodKind) {
    const d = parseDay(bucket.date);
    if (periodKind === 'year') return MONTHS[d.getMonth()].slice(0, 3);
    if (periodKind === 'week') return `${WEEKDAYS[d.getDay()].slice(0, 3)} ${d.getDate()}`;
    return String(d.getDate());
  }

  function bucketFullLabel(bucket, periodKind) {
    const d = parseDay(bucket.date);
    if (periodKind === 'year') return MONTHS[d.getMonth()];
    if (periodKind === 'week') return `${WEEKDAYS[d.getDay()]} ${d.getDate()}`;
    return `${MONTHS[d.getMonth()]} ${d.getDate()}, ${d.getFullYear()}`;
  }

  function smoothPath(points) {
    if (!points.length) return '';
    if (points.length === 1) return `M${points[0].x.toFixed(1)} ${points[0].y.toFixed(1)}`;
    const clampY = (y) => Math.max(0, Math.min(100, y));
    let d = `M${points[0].x.toFixed(1)} ${points[0].y.toFixed(1)}`;
    for (let i = 0; i < points.length - 1; i += 1) {
      const p0 = points[i - 1] || points[i];
      const p1 = points[i];
      const p2 = points[i + 1];
      const p3 = points[i + 2] || p2;
      const c1x = p1.x + (p2.x - p0.x) / 6;
      const c1y = clampY(p1.y + (p2.y - p0.y) / 6);
      const c2x = p2.x - (p3.x - p1.x) / 6;
      const c2y = clampY(p2.y - (p3.y - p1.y) / 6);
      d += ` C${c1x.toFixed(1)} ${c1y.toFixed(1)} ${c2x.toFixed(1)} ${c2y.toFixed(1)} ${p2.x.toFixed(1)} ${p2.y.toFixed(1)}`;
    }
    return d;
  }

  function renderBars(period) {
    const buckets = Array.isArray(period.buckets) ? period.buckets : [];
    const count = Math.max(1, buckets.length);
    const peak = Math.max(0, ...buckets.map((b) => Number(b.seconds) || 0));
    const axisMax = niceAxisMax(peak);
    const kindName = period.kind === 'year' ? 'month' : 'day';

    if (els.bars) {
      els.bars.textContent = '';
      els.bars.setAttribute(
        'aria-label',
        `Time played by ${kindName}. ${
          period.busiest
            ? `Busiest: ${period.busiest.label}, ${formatDuration(period.busiest.seconds)}.`
            : 'No time recorded.'
        }`,
      );
    }
    if (els.busiest) {
      els.busiest.textContent = period.busiest
        ? `Peak · ${period.busiest.label} · ${formatDuration(period.busiest.seconds)}`
        : 'No play time in this period';
    }
    if (els.barsNote) {
      els.barsNote.textContent = peak > 0
        ? `${period.kind === 'year' ? 'Months' : 'Days'} with play time, scaled to the busiest one. Hover or tap a point for the exact time.`
        : 'No play time recorded in this period yet.';
    }
    if (!els.bars) return;

    const chart = div('rhythm');
    const yAxis = div('rhythm__y');
    yAxis.setAttribute('aria-hidden', 'true');
    [1, 0.5, 0].forEach((fraction) => {
      const tick = span('rhythm__tick', formatDuration(Math.round(axisMax * fraction)));
      tick.style.setProperty('bottom', `${fraction * 100}%`);
      yAxis.appendChild(tick);
    });

    const plot = div('rhythm__plot');
    plot.style.setProperty('--count', String(count));

    const svg = svgEl('svg', {
      class: 'rhythm__svg',
      viewBox: '0 0 1000 100',
      preserveAspectRatio: 'none',
      'aria-hidden': 'true',
      focusable: 'false',
    });
    const defs = svgEl('defs');
    const grad = svgEl('linearGradient', { id: 'rhythm-fill', x1: '0', y1: '0', x2: '0', y2: '1' });
    grad.appendChild(svgEl('stop', { offset: '0%', 'stop-color': 'var(--recap-accent)', 'stop-opacity': '0.26' }));
    grad.appendChild(svgEl('stop', { offset: '100%', 'stop-color': 'var(--recap-accent)', 'stop-opacity': '0.02' }));
    defs.appendChild(grad);
    svg.appendChild(defs);
    [0, 50, 100].forEach((y) => {
      svg.appendChild(svgEl('line', {
        x1: '0', x2: '1000', y1: y, y2: y,
        class: y === 100 ? 'rhythm__grid rhythm__grid--base' : 'rhythm__grid',
        'vector-effect': 'non-scaling-stroke',
      }));
    });

    const points = buckets.map((bucket, index) => {
      const seconds = Number(bucket.seconds) || 0;
      const pct = count === 1 ? 50 : 3 + (index / (count - 1)) * 94;
      const y = 98 - (Math.min(axisMax, seconds) / axisMax) * 92;
      return { x: pct * 10, y, seconds, pct };
    });

    if (points.length && peak > 0) {
      const line = smoothPath(points);
      const area = svgEl('path', {
        d: `${line} L${points[points.length - 1].x.toFixed(1)} 100 L${points[0].x.toFixed(1)} 100 Z`,
        class: 'rhythm__area',
        fill: 'url(#rhythm-fill)',
      });
      svg.appendChild(area);
      svg.appendChild(svgEl('path', {
        d: line,
        class: 'rhythm__line',
        'vector-effect': 'non-scaling-stroke',
      }));
    }
    plot.appendChild(svg);

    // Labels under the plot.
    const labels = div('rhythm__xlabels');
    labels.setAttribute('aria-hidden', 'true');
    const busiestIndex = period.busiest ? Number(period.busiest.index) : -1;
    const lastIndex = buckets.length - 1;
    const step = count <= 12 ? 1 : count <= 16 ? 2 : 5;
    const lastRegular = Math.floor((lastIndex - 4) / 5) * 5 + 4;
    const showLast = lastIndex === 0 || lastRegular < 0 || lastIndex - lastRegular >= 2;
    buckets.forEach((bucket, index) => {
      const show = count <= 12
        || index === 0
        || (index === lastIndex && showLast)
        || (index + 1) % step === 0 && (count <= 16 || (index + 1) % 5 === 0)
        || index === busiestIndex;
      if (!show) return;
      if (busiestIndex >= 0 && index !== busiestIndex && Math.abs(index - busiestIndex) <= 1) return;
      const pct = points[index] ? points[index].pct : 50;
      const label = span('rhythm__xlabel', bucketDayLabel(bucket, period.kind));
      if (index === busiestIndex) label.classList.add('is-busiest');
      if (index === 0 && count > 1) label.classList.add('is-start');
      if (index === lastIndex && count > 1) label.classList.add('is-end');
      label.style.setProperty('left', `${pct}%`);
      labels.appendChild(label);
    });
    plot.appendChild(labels);

    // Busiest marker + today dot + busiest dot.
    if (period.busiest && busiestIndex >= 0 && busiestIndex < count && peak > 0) {
      const pct = points[busiestIndex] ? points[busiestIndex].pct : 50;
      const marker = div('rhythm__marker');
      marker.style.setProperty('left', `${pct}%`);
      if (pct < 12) marker.dataset.edge = 'start';
      else if (pct > 88) marker.dataset.edge = 'end';
      marker.setAttribute('aria-hidden', 'true');
      const markerLabel = span('rhythm__marker-pill', period.busiest.label);
      marker.appendChild(markerLabel);
      plot.appendChild(marker);

      const point = points[busiestIndex];
      const dot = span('rhythm__dot rhythm__dot--busiest');
      dot.style.setProperty('left', `${pct}%`);
      dot.style.setProperty('top', `${point.y}%`);
      dot.setAttribute('aria-hidden', 'true');
      plot.appendChild(dot);
    }

    // Cursor + tooltip.
    const cursor = div('rhythm__cursor');
    cursor.hidden = true;
    plot.appendChild(cursor);
    const tip = div('rhythm__tip');
    tip.hidden = true;
    const tipDate = span('rhythm__tip-date', '');
    const tipValue = span('rhythm__tip-value', '');
    tip.append(tipDate, tipValue);
    plot.appendChild(tip);

    function showTip(index) {
      const bucket = buckets[index];
      if (!bucket) return;
      const seconds = Number(bucket.seconds) || 0;
      const pct = points[index] ? points[index].pct : 50;
      const tipPct = Math.max(14, Math.min(86, pct));
      tipDate.textContent = bucketFullLabel(bucket, period.kind);
      tipValue.textContent = formatDuration(seconds);
      tip.style.setProperty('--x', `${tipPct}%`);
      tip.hidden = false;
      cursor.style.setProperty('--x', `${pct}%`);
      cursor.hidden = false;
    }
    function hideTip() {
      tip.hidden = true;
      cursor.hidden = true;
    }

    const zones = div('rhythm__zones');
    buckets.forEach((bucket, index) => {
      const seconds = Number(bucket.seconds) || 0;
      const zone = span('rhythm__zone');
      zone.style.setProperty('left', `${(index / count) * 100}%`);
      zone.style.setProperty('width', `${(1 / count) * 100}%`);
      zone.setAttribute('title', `${bucketFullLabel(bucket, period.kind)}: ${formatDuration(seconds)}`);
      zone.addEventListener('pointerenter', () => showTip(index));
      zone.addEventListener('click', () => showTip(index));
      zones.appendChild(zone);
    });
    zones.addEventListener('pointerleave', hideTip);
    plot.appendChild(zones);

    chart.append(yAxis, plot);
    els.bars.appendChild(chart);
  }

  function renderKpis(period) {
    const total = clampSeconds(period.totalSeconds);
    setText(els.statTotal, formatBig(total));
    if (els.statGamesNote) {
      const name = period.kind === 'week' ? 'this week' : period.kind === 'year' ? 'this year' : 'this month';
      els.statGamesNote.textContent = `in ${name}`;
    }
    if (els.statTotalNote) {
      const prev = clampSeconds(period.previousSeconds);
      const pct = Number(period.changePercent) || 0;
      if (prev === 0) {
        els.statTotalNote.textContent = `No play time ${period.previousLabel}`;
      } else if (pct === 0) {
        els.statTotalNote.textContent = `Same as ${period.previousLabel}`;
      } else if (pct > 0) {
        els.statTotalNote.textContent = `+${pct}% vs ${period.previousLabel}`;
      } else {
        els.statTotalNote.textContent = `${pct}% vs ${period.previousLabel}`;
      }
      els.statTotalNote.dataset.tone = prev === 0 || pct === 0 ? 'neutral' : pct > 0 ? 'good' : 'bad';
    }
    if (!els.kpiSpark) return;
    els.kpiSpark.textContent = '';
    const buckets = Array.isArray(period.buckets) ? period.buckets : [];
    const max = Math.max(0, ...buckets.map((b) => Number(b.seconds) || 0));
    const shown = buckets.length > 14 ? buckets.slice(buckets.length - 14) : buckets;
    const spark = div('spark');
    spark.setAttribute('aria-hidden', 'true');
    shown.forEach((bucket, index) => {
      const seconds = Number(bucket.seconds) || 0;
      const pct = max > 0 ? Math.max(8, Math.min(100, (seconds / max) * 100)) : 8;
      const bar = span('spark__bar');
      if (seconds === 0) bar.classList.add('is-zero');
      if (index === shown.length - 1) bar.classList.add('is-last');
      bar.style.setProperty('--h', `${pct.toFixed(1)}%`);
      spark.appendChild(bar);
    });
    els.kpiSpark.appendChild(spark);
  }

  function renderGlance(period) {
    setText(els.glancePeriod, period.label || '');
    const gamesPlayed = Number(period.gamesPlayed) || 0;
    setText(els.glanceChip, `${gamesPlayed} ${gamesPlayed === 1 ? 'game' : 'games'}`);
    if (els.glanceChip) {
      els.glanceChip.classList.toggle('recap-chip--good', gamesPlayed > 0);
      els.glanceChip.classList.toggle('recap-chip--muted', gamesPlayed === 0);
    }
    if (els.statBusiest) {
      els.statBusiest.textContent = period.busiest
        ? `${period.busiest.label} · ${formatDuration(period.busiest.seconds)}`
        : 'No play time yet';
    }
    const top = Array.isArray(period.games) && period.games.length ? period.games[0] : null;
    const total = clampSeconds(period.totalSeconds);
    if (els.statTopGame) els.statTopGame.textContent = top ? String(top.name || 'Unnamed game') : '—';
    if (els.statTopGameTime) {
      els.statTopGameTime.textContent = top && total > 0
        ? `${formatDuration(top.seconds)} · ${Math.round((Number(top.seconds) / total) * 100)}%`
        : '';
    }
    if (els.heroKindChip) {
      els.heroKindChip.textContent = period.kind === 'week' ? 'Weekly' : period.kind === 'year' ? 'Yearly' : 'Monthly';
    }
    if (els.subtitle) {
      els.subtitle.textContent = `${gamesPlayed} ${gamesPlayed === 1 ? 'game' : 'games'} · ${formatDuration(period.totalSeconds)} played`;
    }
  }

  function renderShare(period) {
    if (!els.shareBar || !els.shareLegend) return;
    els.shareBar.textContent = '';
    els.shareLegend.textContent = '';
    const games = Array.isArray(period.games) ? period.games : [];
    const total = clampSeconds(period.totalSeconds);
    if (!games.length || total <= 0) {
      els.shareBar.hidden = true;
      els.shareLegend.hidden = true;
      return;
    }
    els.shareBar.hidden = false;
    els.shareLegend.hidden = false;
    const top = games.slice(0, 4);
    const rest = games.slice(4).reduce((sum, game) => sum + (Number(game.seconds) || 0), 0);
    const parts = top.map((game, index) => ({
      name: String(game.name || 'Unnamed game'),
      seconds: Number(game.seconds) || 0,
      index,
    }));
    if (rest > 0) parts.push({ name: 'Other games', seconds: rest, index: 4 });
    for (const part of parts) {
      const pct = Math.max(0, Math.min(100, (part.seconds / total) * 100));
      const seg = span(`share__seg share__seg--${part.index}`);
      seg.style.setProperty('--w', `${pct.toFixed(2)}%`);
      seg.setAttribute('title', `${part.name}: ${formatDuration(part.seconds)} (${Math.round(pct)}%)`);
      els.shareBar.appendChild(seg);

      const li = document.createElement('li');
      li.className = 'share__legend-item';
      const dot = span(`share__dot share__dot--${part.index}`);
      dot.setAttribute('aria-hidden', 'true');
      const name = span('share__name', part.name);
      const value = span('share__value', `${Math.round(pct)}%`);
      li.append(dot, name, value);
      els.shareLegend.appendChild(li);
    }
  }

  function renderRanked(period) {
    if (!els.topGames) return;
    els.topGames.textContent = '';
    const games = (Array.isArray(period.games) ? period.games : []).slice(0, 6);
    if (els.rankedNote) {
      els.rankedNote.textContent = games.length
        ? `Top ${games.length} by time in this period`
        : 'No games played yet';
    }
    const top = games.length ? Number(games[0].seconds) || 0 : 0;
    const total = clampSeconds(period.totalSeconds);
    games.forEach((game, index) => {
      const li = document.createElement('li');
      li.className = 'ranked__item';
      const row = div('ranked__row');
      row.append(
        span('ranked__name', String(game.name || 'Unnamed game')),
        span('ranked__value', formatDuration(game.seconds)),
      );
      const track = div('ranked__track');
      const fill = span('ranked__fill');
      const width = top > 0 ? Math.max(4, Math.min(100, ((Number(game.seconds) || 0) / top) * 100)) : 0;
      fill.style.setProperty('--w', `${width.toFixed(1)}%`);
      track.appendChild(fill);
      li.append(row, track);
      const share = total > 0 ? Math.round(((Number(game.seconds) || 0) / total) * 100) : 0;
      li.setAttribute('aria-label', `${index + 1}. ${game.name}: ${formatDuration(game.seconds)}, ${share}% of play time`);
      els.topGames.appendChild(li);
    });
    if (!games.length) {
      const li = document.createElement('li');
      li.className = 'empty-note';
      li.textContent = 'Play a game to see your top titles here.';
      els.topGames.appendChild(li);
    }
  }

  function renderGames(period) {
    const games = Array.isArray(period.games) ? period.games : [];
    setText(els.gameCount, String(games.length));
    setText(els.gamesChip, `${games.length} ${games.length === 1 ? 'title' : 'titles'}`);
    setText(els.navGamesCount, String(games.length));
    if (els.posterGrid) {
      els.posterGrid.textContent = '';
      games.forEach((game, index) => {
        const name = String(game.name || 'Unnamed game');
        const li = document.createElement('li');
        li.className = 'poster-tile';
        li.style.setProperty('--i', String(index));
        li.setAttribute('aria-label', `${name}: ${formatDuration(game.seconds)}`);
        li.appendChild(makePoster(name, game.posterUrl, formatDuration(game.seconds)));
        const caption = document.createElement('p');
        caption.className = 'poster-tile__name';
        caption.textContent = name;
        caption.title = name;
        li.appendChild(caption);
        if (game.source) {
          const source = document.createElement('p');
          source.className = 'poster-tile__source';
          source.textContent = String(game.source);
          li.appendChild(source);
        }
        els.posterGrid.appendChild(li);
      });
    }
  }

  function renderManageGames(games) {
    if (!els.gameList) return;
    els.gameList.textContent = '';
    setText(els.navManageCount, String(games.length));
    setText(els.manageChip, `${games.length} ${games.length === 1 ? 'game' : 'games'}`);
    games.forEach((game, index) => {
      const name = String(game.name || 'Unnamed game');
      const source = String(game.source || '');
      const seconds = Number(game.seconds) || 0;
      const week = (Array.isArray(game.days) ? game.days : []).reduce(
        (sum, value) => sum + (Number(value) || 0),
        0,
      );
      const li = document.createElement('li');
      li.className = 'game';
      li.style.setProperty('--i', String(index));

      const main = document.createElement('div');
      main.className = 'game__main';
      const avatar = span('game__avatar', initials(name));
      avatar.setAttribute('aria-hidden', 'true');
      const text = span('game__text');
      const nameEl = document.createElement('span');
      nameEl.className = 'game__name';
      nameEl.textContent = name;
      nameEl.title = name;
      text.appendChild(nameEl);
      if (source) {
        const sourceEl = document.createElement('span');
        sourceEl.className = 'game__source';
        sourceEl.textContent = source;
        text.appendChild(sourceEl);
      }
      main.append(avatar, text);
      li.appendChild(main);

      const hours = document.createElement('span');
      hours.className = 'game__hours';
      hours.textContent = formatDuration(seconds);
      li.appendChild(hours);

      const weekEl = document.createElement('span');
      weekEl.className = 'game__week';
      weekEl.textContent = formatDuration(week);
      li.appendChild(weekEl);

      const spoken = document.createElement('span');
      spoken.className = 'sr-only';
      spoken.id = `game-summary-${index}`;
      spoken.textContent = `${name}${source ? `, ${source}` : ''}: ${formatDuration(seconds)} in total, ${formatDuration(week)} in the last 7 days.`;
      li.appendChild(spoken);

      const actions = document.createElement('div');
      actions.className = 'game__actions';
      const ignoreButton = document.createElement('button');
      ignoreButton.type = 'button';
      ignoreButton.className = 'game__action';
      ignoreButton.appendChild(makeIcon('hugeicons', 'eye-off'));
      ignoreButton.appendChild(labelNode('This is not a game'));
      ignoreButton.setAttribute('aria-describedby', spoken.id);
      ignoreButton.addEventListener('click', () => openConfirm('ignore', game, ignoreButton));
      actions.appendChild(ignoreButton);
      const deleteButton = document.createElement('button');
      deleteButton.type = 'button';
      deleteButton.className = 'game__action game__action--danger';
      deleteButton.appendChild(makeIcon('hugeicons', 'trash'));
      deleteButton.appendChild(labelNode('Delete from library'));
      deleteButton.setAttribute('aria-describedby', spoken.id);
      deleteButton.addEventListener('click', () => openConfirm('delete', game, deleteButton));
      actions.appendChild(deleteButton);
      li.appendChild(actions);
      els.gameList.appendChild(li);
    });
  }

  function polar(cx, cy, radius, index, count) {
    const angle = ((-90 + (360 / count) * index) * Math.PI) / 180;
    return [cx + radius * Math.cos(angle), cy + radius * Math.sin(angle)];
  }

  function renderMood(period) {
    const breakdown = Array.isArray(period.moodBreakdown) ? period.moodBreakdown : [];
    const values = MOODS.map((mood) => {
      const found = breakdown.find((item) => item.mood === mood);
      return { mood, percent: found ? Number(found.percent) || 0 : 0, count: found ? Number(found.count) || 0 : 0 };
    });
    const maxValue = Math.max(0, ...values.map((v) => v.percent));
    const scaleMax = maxValue <= 20 && maxValue > 0 ? 20 : 100;

    if (els.moodChart) {
      els.moodChart.textContent = '';
      const svg = document.createElementNS(NS, 'svg');
      svg.setAttribute('viewBox', '0 0 300 260');
      svg.setAttribute('class', 'radar-svg');
      svg.setAttribute('aria-hidden', 'true');
      svg.setAttribute('focusable', 'false');
      const cx = 150;
      const cy = 130;
      const radius = 84;
      const levels = 4;
      for (let level = levels; level >= 1; level -= 1) {
        const ring = document.createElementNS(NS, 'polygon');
        ring.setAttribute('points', values.map((_, i) => polar(cx, cy, (radius * level) / levels, i, values.length).map((n) => n.toFixed(1)).join(',')).join(' '));
        ring.setAttribute('class', 'radar-ring');
        svg.appendChild(ring);
      }
      values.forEach((_, i) => {
        const [x, y] = polar(cx, cy, radius, i, values.length);
        const line = document.createElementNS(NS, 'line');
        line.setAttribute('x1', String(cx));
        line.setAttribute('y1', String(cy));
        line.setAttribute('x2', x.toFixed(1));
        line.setAttribute('y2', y.toFixed(1));
        line.setAttribute('class', 'radar-axis');
        svg.appendChild(line);
      });
      const points = values.map((value, i) => {
        const r = (radius * Math.min(scaleMax, value.percent)) / scaleMax;
        return polar(cx, cy, r, i, values.length).map((n) => n.toFixed(1)).join(',');
      });
      const shape = document.createElementNS(NS, 'polygon');
      shape.setAttribute('points', points.join(' '));
      shape.setAttribute('class', 'radar-shape');
      svg.appendChild(shape);
      values.forEach((value, i) => {
        const r = (radius * Math.min(scaleMax, value.percent)) / scaleMax;
        const [x, y] = polar(cx, cy, r, i, values.length);
        const dot = document.createElementNS(NS, 'circle');
        dot.setAttribute('cx', x.toFixed(1));
        dot.setAttribute('cy', y.toFixed(1));
        dot.setAttribute('r', '3.4');
        dot.setAttribute('class', 'radar-dot');
        svg.appendChild(dot);
      });
      els.moodChart.appendChild(svg);
    }

    if (els.moodLegend) {
      els.moodLegend.textContent = '';
      values.forEach((value) => {
        const li = document.createElement('li');
        li.className = 'ranked__item';
        const label = value.mood.charAt(0).toUpperCase() + value.mood.slice(1);
        const row = div('ranked__row');
        row.append(span('ranked__name', label), span('ranked__value', `${value.percent}%`));
        const track = div('ranked__track');
        const fill = span('ranked__fill');
        fill.style.setProperty('--w', `${Math.max(2, Math.min(100, value.percent)).toFixed(1)}%`);
        track.appendChild(fill);
        li.append(row, track);
        li.setAttribute('aria-label', `${label}: ${value.percent}% of tagged sessions`);
        els.moodLegend.appendChild(li);
      });
    }

    setText(els.navMoodCount, String(Number(period.taggedSessions) || 0));
    if (els.moodNote) {
      els.moodNote.textContent = period.taggedSessions > 0
        ? `${period.taggedSessions} tagged ${period.taggedSessions === 1 ? 'session' : 'sessions'}. Multi-tag sessions count in each mood.`
        : 'Tag a session after you play to see how it felt.';
    }
  }

  function renderFiveStar(period) {
    if (!els.fiveStar) return;
    const games = Array.isArray(period.fiveStarGames) ? period.fiveStarGames : [];
    els.fiveStar.textContent = '';
    setText(els.navStarCount, String(games.length));
    if (games.length === 0) {
      const li = document.createElement('li');
      li.className = 'empty-note';
      li.textContent = `No five-star sessions in this ${period.kind === 'week' ? 'week' : period.kind === 'year' ? 'year' : 'month'} yet.`;
      els.fiveStar.appendChild(li);
      setText(els.starsNote, 'Rate a session 5 stars in the desktop app and the game appears here.');
      return;
    }
    games.forEach((game) => {
      const name = String(game.name || 'Unnamed game');
      const li = document.createElement('li');
      li.className = 'five-star__card';
      li.appendChild(makePoster(name, game.posterUrl, '5 stars'));
      const caption = document.createElement('p');
      caption.textContent = name;
      li.appendChild(caption);
      els.fiveStar.appendChild(li);
    });
    setText(els.starsNote, 'Games with at least one 5-star session in this period.');
  }

  function renderWeekSide(summaryData) {
    const days = Array.isArray(summaryData.days) ? summaryData.days : [];
    const weekSeconds = clampSeconds(summaryData.weekSeconds);
    setText(els.sideWeekTotal, formatDuration(weekSeconds));
    if (els.sideWeekRange && days.length) {
      const first = parseDay(days[0].date);
      const last = parseDay(days[days.length - 1].date);
      const firstLabel = `${MONTHS[first.getMonth()].slice(0, 3)} ${first.getDate()}`;
      const lastLabel = first.getMonth() === last.getMonth()
        ? String(last.getDate())
        : `${MONTHS[last.getMonth()].slice(0, 3)} ${last.getDate()}`;
      els.sideWeekRange.textContent = `${firstLabel} – ${lastLabel}`;
    }
    const rawName = String((summaryData.profile && summaryData.profile.name) || '').trim();
    const name = rawName === 'Player' ? '' : rawName;
    setText(els.sideName, name || 'Played on Game Hours');
    setText(els.sideAvatar, name ? initials(name) : 'GH');
    if (!els.sideWeekBars) return;
    els.sideWeekBars.textContent = '';
    const max = Math.max(0, ...days.map((day) => Number(day.seconds) || 0));
    const today = String(summaryData.today || '');
    const bars = div('weekbars');
    days.forEach((day) => {
      const seconds = Number(day.seconds) || 0;
      const d = parseDay(day.date);
      const pct = max > 0 && seconds > 0 ? Math.max(8, Math.min(100, (seconds / max) * 100)) : 0;
      const col = div('weekbars__col');
      if (day.date === today) col.classList.add('is-today');
      col.setAttribute('title', `${WEEKDAYS[d.getDay()]} ${d.getDate()}: ${formatDuration(seconds)}`);
      const track = div('weekbars__track');
      const bar = span('weekbars__bar');
      if (seconds === 0) bar.classList.add('is-zero');
      bar.style.setProperty('--h', `${pct.toFixed(1)}%`);
      track.appendChild(bar);
      const letter = span('weekbars__day', WEEKDAYS[d.getDay()].slice(0, 1));
      col.append(track, letter);
      bars.appendChild(col);
    });
    els.sideWeekBars.appendChild(bars);
    els.sideWeekBars.setAttribute(
      'aria-label',
      `Daily play time this week: ${days.map((day) => formatDuration(day.seconds)).join(', ')}. Total ${formatDuration(weekSeconds)}.`,
    );
  }

  function renderChange(period) {
    const current = clampSeconds(period.totalSeconds);
    const previous = clampSeconds(period.previousSeconds);
    const label = String(period.previousLabel || 'the previous period');
    let text = '';
    let tone = 'neutral';
    if (previous === 0) {
      text = current > 0 ? `No play time ${label}` : `No play time ${label} to compare`;
    } else {
      const pct = Number(period.changePercent) || 0;
      if (pct === 0) text = `Same as ${label}`;
      else if (pct > 0) text = `Up ${pct}% on ${label}`;
      else text = `Down ${Math.abs(pct)}% on ${label}`;
      tone = pct === 0 ? 'neutral' : pct > 0 ? 'good' : 'bad';
    }
    if (els.change) {
      els.change.textContent = text;
      els.change.dataset.tone = tone;
    }
  }

  function renderHero(period) {
    const art = safeImage(period.heroArtUrl) || safeImage(period.heroPosterUrl);
    if (els.hero && els.art) {
      els.hero.classList.toggle('has-art', Boolean(art));
      if (art) {
        els.art.src = art;
        els.art.hidden = false;
        els.art.onerror = () => {
          const fallback = safeImage(period.heroPosterUrl);
          if (fallback && els.art.src !== fallback) {
            els.art.src = fallback;
          } else {
            els.art.hidden = true;
            els.hero.classList.remove('has-art');
          }
        };
      } else {
        els.art.removeAttribute('src');
        els.art.hidden = true;
      }
    }
    setText(els.periodLabel, period.label || '');
    setText(els.total, formatBig(period.totalSeconds));
    setText(els.exact, formatFull(period.totalSeconds));
    if (els.heading) {
      els.heading.setAttribute('aria-label', `Total play time: ${formatFull(period.totalSeconds)}`);
    }
    setText(els.games, String(period.gamesPlayed || 0));
    setText(els.finished, String(period.finished || 0));
    if (els.rating) {
      els.rating.textContent = period.averageRating === null || period.averageRating === undefined
        ? '—'
        : Number(period.averageRating).toFixed(1);
      els.rating.title = period.ratedCount > 0
        ? `Average of ${period.ratedCount} rated ${period.ratedCount === 1 ? 'session' : 'sessions'}`
        : 'No rated sessions in this period';
    }
    if (els.moods) els.moods.textContent = String(period.taggedSessions || 0);
    if (els.ratingNote) {
      els.ratingNote.textContent = period.ratedCount > 0 ? 'out of 5' : 'no ratings yet';
    }
    setText(els.mood, period.moodHeadline || '');
    renderChange(period);
    const rawName = String((data.profile && data.profile.name) || '').trim();
    const name = rawName === 'Player' ? '' : rawName;
    setText(els.who, name ? `Played by ${name}` : 'Played on Game Hours');
  }

  function setActiveTabs() {
    els.tabs.forEach((tab) => {
      const selected = tab.dataset.period === kind;
      tab.classList.toggle('is-active', selected);
      tab.setAttribute('aria-pressed', selected ? 'true' : 'false');
    });
    if (els.content && typeof els.content.setAttribute === 'function') {
      els.content.setAttribute('aria-busy', 'false');
      els.content.removeAttribute('aria-busy');
    }
  }

  function render() {
    const period = currentPeriod();
    if (!period) return;
    setActiveTabs();
    renderWeekSide(data);
    renderHero(period);
    renderKpis(period);
    renderGlance(period);
    renderShare(period);
    renderRanked(period);
    if (els.truncatedNote) els.truncatedNote.hidden = !data.truncated;
    renderManageGames(Array.isArray(data.games) ? data.games : []);
    els.content.hidden = !period.hasSessions;
    els.periodEmpty.hidden = Boolean(period.hasSessions);
    if (period.hasSessions) {
      renderBars(period);
      renderGames(period);
      renderMood(period);
      renderFiveStar(period);
    } else {
      if (els.bars) {
        els.bars.textContent = '';
        els.bars.setAttribute('aria-label', 'No time played in this period.');
      }
      setText(els.busiest, 'No play time in this period');
      setText(els.gameCount, '0');
      setText(els.navGamesCount, '0');
      setText(els.navMoodCount, String(Number(period.taggedSessions) || 0));
      setText(els.navStarCount, String((period.fiveStarGames || []).length));
      if (els.posterGrid) els.posterGrid.textContent = '';
      if (els.topGames) els.topGames.textContent = '';
    }
    if (els.navRhythmCount) {
      const active = (Array.isArray(period.buckets) ? period.buckets : [])
        .filter((bucket) => (Number(bucket.seconds) || 0) > 0).length;
      els.navRhythmCount.textContent = String(active);
    }
  }

  let actionBusy = false;

  async function sendRule(action, game, button) {
    if (actionBusy) return;
    const key = getKey();
    if (!key) {
      location.replace('/login');
      return;
    }
    actionBusy = true;
    if (els.actionNote) {
      els.actionNote.hidden = true;
      els.actionNote.classList.remove('is-ok');
    }
    if (button) button.disabled = true;
    try {
      const res = await fetch('/api/app-rule', {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json' },
        body: JSON.stringify({
          key,
          action,
          name: String(game.name || ''),
          exe: String(game.exe || ''),
          pathPattern: String(game.pathPattern || ''),
        }),
      });
      if (res.status === 401) {
        clearKey();
        location.assign('/login');
        return;
      }
      if (!res.ok) throw new Error(`status ${res.status}`);
      const loaded = await load({ force: true, keepPeriod: true });
      if (loaded && !els.view.hidden) {
        els.actionNote.classList.add('is-ok');
        els.actionNote.textContent =
          action === 'delete'
            ? `Deleted ${String(game.name || 'the app')} from your web profile. The desktop app keeps its local copy.`
            : `Hidden ${String(game.name || 'the app')} on your dashboard and desktop app. You can undo this in the desktop app under Settings.`;
        els.actionNote.hidden = false;
        focusEl(els.gamesTitle);
      } else if (loaded && !els.empty.hidden) {
        focusEl(els.emptyTitle);
      }
    } catch (_) {
      if (els.actionNote) {
        els.actionNote.classList.remove('is-ok');
        els.actionNote.textContent =
          action === 'delete'
            ? 'Could not delete the app. Try again.'
            : 'Could not save the rule. Try again.';
        els.actionNote.hidden = false;
        if (typeof els.actionNote.scrollIntoView === 'function') {
          els.actionNote.scrollIntoView({ block: 'nearest' });
        }
        focusEl(els.actionNote);
      }
    } finally {
      actionBusy = false;
      if (button && button.isConnected) button.disabled = false;
    }
  }

  // ---------- leaderboard ----------

  let account = null;
  let accountBusy = false;

  function setNote(el, text, ok) {
    if (!el) return;
    el.textContent = text || '';
    el.hidden = !text;
    if (el.classList) {
      el.classList.toggle('is-ok', Boolean(text) && ok === true);
      el.classList.toggle('is-error', Boolean(text) && ok !== true);
    }
  }

  function accountErrorText(status, body, fallback) {
    const code = body && body.error;
    if (code === 'reserved_username') return 'That username is reserved. Pick another.';
    if (code === 'invalid_username') return 'Use 3 to 20 letters, numbers or underscore.';
    if (code === 'username_taken' || status === 409) return 'That username is already taken.';
    if (body && typeof body.message === 'string' && body.message.trim()) return body.message;
    return fallback;
  }

  function applyAccount(next) {
    account = next || { username: '', displayName: '', leaderboardOptIn: false };
    if (els.usernameInput && document.activeElement !== els.usernameInput) {
      els.usernameInput.value = String(account.username || '');
    }
    if (els.optIn) els.optIn.checked = account.leaderboardOptIn === true;
    if (els.current) {
      els.current.textContent = account.leaderboardOptIn === true
        ? `Shown on the public leaderboard as ${account.displayName || 'Player'}.`
        : 'Not on the public leaderboard. Your name stays private.';
    }
  }

  function signedOut() {
    clearKey();
    location.assign('/login');
  }

  function leaderboardList(listEl, rows, nameKey, emptyEl) {
    if (!listEl) return;
    listEl.textContent = '';
    const entries = Array.isArray(rows) ? rows : [];
    const top = entries.length ? Number(entries[0].seconds) || 0 : 0;
    entries.forEach((row, index) => {
      const name = String((row && row[nameKey]) || '').trim();
      if (!name) return;
      const seconds = clampSeconds(row.seconds);
      const li = document.createElement('li');
      li.className = 'ranked__item leaderboard-item';
      const line = div('ranked__row');
      line.append(
        span('leaderboard-rank', String(Number(row.rank) || index + 1)),
        span('ranked__name', name),
        span('ranked__value', formatDuration(seconds)),
      );
      const track = div('ranked__track');
      const fill = span('ranked__fill');
      const width = top > 0 ? Math.max(4, Math.min(100, (seconds / top) * 100)) : 0;
      fill.style.setProperty('--w', `${width.toFixed(1)}%`);
      track.appendChild(fill);
      li.append(line, track);
      li.setAttribute('aria-label', `${index + 1}. ${name}: ${formatDuration(seconds)}`);
      listEl.appendChild(li);
    });
    if (emptyEl) emptyEl.hidden = entries.length > 0;
  }

  function renderLeaderboard(next) {
    const games = Array.isArray(next && next.games) ? next.games : [];
    const players = Array.isArray(next && next.players) ? next.players : [];
    leaderboardList(els.leaderboardGames, games, 'name', els.leaderboardGamesEmpty);
    leaderboardList(els.leaderboardUsers, players, 'username', els.leaderboardUsersEmpty);
    if (els.leaderboardStatus) {
      els.leaderboardStatus.hidden = true;
      els.leaderboardStatus.textContent = '';
    }
  }

  async function loadLeaderboard() {
    const key = getKey();
    if (!key) return;
    let accountRes = null;
    let boardRes = null;
    try {
      [accountRes, boardRes] = await Promise.all([
        fetch('/api/account', {
          method: 'POST',
          headers: { 'content-type': 'application/json', accept: 'application/json' },
          body: JSON.stringify({ key }),
        }).catch(() => null),
        fetch('/api/leaderboard', {
          method: 'GET',
          headers: { accept: 'application/json' },
        }).catch(() => null),
      ]);
    } catch (_) {
      accountRes = null;
      boardRes = null;
    }
    if (accountRes && accountRes.ok) {
      try {
        const payload = await accountRes.json();
        if (payload && payload.account) applyAccount(payload.account);
      } catch (_) {
        // Keep the last shown account state.
      }
    } else if (els.accountNote && !els.accountNote.textContent) {
      setNote(els.accountNote, 'Leaderboard settings could not be loaded right now.', false);
    }
    if (boardRes && boardRes.ok) {
      try {
        renderLeaderboard(await boardRes.json());
      } catch (_) {
        if (els.leaderboardStatus) {
          els.leaderboardStatus.hidden = false;
          els.leaderboardStatus.textContent = 'Could not load the leaderboard right now.';
        }
      }
    } else if (els.leaderboardStatus) {
      els.leaderboardStatus.hidden = false;
      els.leaderboardStatus.textContent = 'Could not load the leaderboard right now.';
    }
  }

  function showLeaderboard() {
    if (els.leaderboard) els.leaderboard.hidden = false;
    loadLeaderboard();
  }

  function setAccountBusy(busy) {
    accountBusy = busy;
    if (els.saveUsername) els.saveUsername.disabled = busy;
    if (els.optIn) els.optIn.disabled = busy;
    if (els.usernameInput) els.usernameInput.readOnly = busy;
  }

  async function accountPost(payload) {
    const key = getKey();
    if (!key) {
      location.replace('/login');
      return null;
    }
    const res = await fetch('/api/account', {
      method: 'POST',
      headers: { 'content-type': 'application/json', accept: 'application/json' },
      body: JSON.stringify({ key, ...payload }),
    });
    let body = {};
    try {
      body = await res.json();
    } catch (_) {
      body = {};
    }
    return { res, body };
  }

  async function saveUsername(event) {
    if (event && event.preventDefault) event.preventDefault();
    if (accountBusy) return;
    const username = els.usernameInput ? String(els.usernameInput.value || '').trim() : '';
    setAccountBusy(true);
    setNote(els.accountNote, '', true);
    try {
      // Read-only availability lookup first. It excludes this account's own name.
      const check = await accountPost({ action: 'check', username });
      if (!check) return;
      if (check.res.status === 401) {
        signedOut();
        return;
      }
      if (!check.res.ok) {
        setNote(els.accountNote, accountErrorText(check.res.status, check.body, 'Use 3 to 20 letters, numbers or underscore.'), false);
        return;
      }
      if (check.body && check.body.available === false) {
        setNote(els.accountNote, 'That username is already taken.', false);
        focusEl(els.usernameInput);
        return;
      }
      const saved = await accountPost({ action: 'username', username });
      if (!saved) return;
      if (saved.res.status === 401) {
        signedOut();
        return;
      }
      if (saved.res.status === 409 || (saved.body && saved.body.error === 'username_taken')) {
        setNote(els.accountNote, 'That username is already taken.', false);
        focusEl(els.usernameInput);
        return;
      }
      if (!saved.res.ok || !saved.body || !saved.body.account) {
        setNote(els.accountNote, accountErrorText(saved.res.status, saved.body, 'Could not save the username. Try again.'), false);
        return;
      }
      applyAccount(saved.body.account);
      if (els.usernameInput) els.usernameInput.value = saved.body.account.username || username;
      setNote(els.accountNote, `Username saved as ${saved.body.account.displayName}.`, true);
      loadLeaderboard();
    } catch (_) {
      setNote(els.accountNote, 'Could not save the username. Try again.', false);
    } finally {
      setAccountBusy(false);
    }
  }

  async function toggleLeaderboardOptIn() {
    if (accountBusy) return;
    const wanted = Boolean(els.optIn && els.optIn.checked);
    setAccountBusy(true);
    setNote(els.accountNote, '', true);
    try {
      const saved = await accountPost({ action: 'leaderboard', leaderboardOptIn: wanted });
      if (!saved) return;
      if (saved.res.status === 401) {
        signedOut();
        return;
      }
      if (!saved.res.ok || !saved.body || !saved.body.account) {
        if (els.optIn) els.optIn.checked = !wanted;
        setNote(els.accountNote, 'Could not update the leaderboard setting. Try again.', false);
        return;
      }
      applyAccount(saved.body.account);
      setNote(
        els.accountNote,
        wanted
          ? 'You are on the public leaderboard.'
          : 'You are off the public leaderboard. Your name is hidden.',
        true,
      );
      loadLeaderboard();
    } catch (_) {
      if (els.optIn) els.optIn.checked = !wanted;
      setNote(els.accountNote, 'Could not update the leaderboard setting. Try again.', false);
    } finally {
      setAccountBusy(false);
    }
  }

  // ---------- states and loading ----------

  function showState(state) {
    els.loading.hidden = state !== 'loading';
    els.error.hidden = state !== 'error';
    els.empty.hidden = state !== 'empty';
    els.view.hidden = state !== 'data';
    els.controls.hidden = state !== 'data';
    if (els.leaderboard && state !== 'data' && state !== 'empty') els.leaderboard.hidden = true;
  }

  function showError(title, text, mode) {
    els.errorTitle.textContent = title;
    els.errorText.textContent = text;
    retryLabel.textContent = mode === 'login' ? 'Sign in again' : 'Try again';
    els.retry.dataset.mode = mode || 'retry';
    showState('error');
    focusEl(els.errorTitle);
  }

  async function load(options = {}) {
    if (busy && !options.force) return false;
    const key = getKey();
    if (!key) {
      location.replace('/login');
      return false;
    }
    const request = ++requestId;
    busy = true;
    els.retry.disabled = true;
    els.again.disabled = true;
    els.againPeriod.disabled = true;
    if (!data || options.showLoading) showState('loading');
    if (data && els.content && typeof els.content.setAttribute === 'function') {
      els.content.setAttribute('aria-busy', 'true');
    }

    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), TIMEOUT_MS);
    try {
      const payload = {
        key,
        tzOffset: new Date().getTimezoneOffset(),
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone || '',
      };
      if (anchor) payload.anchor = anchor;
      const res = await fetch('/api/summary', {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json' },
        body: JSON.stringify(payload),
        signal: controller.signal,
      });
      if (request !== requestId) return;

      if (res.status === 401) {
        clearKey();
        showError('That key did not work.', 'The key in this browser is no longer valid. Sign in again.', 'login');
        return false;
      }
      if (!res.ok) throw new Error(`status ${res.status}`);

      const next = await res.json();
      if (request !== requestId) return;
      const total = Number(next && next.totalSeconds) || 0;
      if (!(total > 0)) {
        data = null;
        renderWeekSide(next || {});
        showState('empty');
        showLeaderboard();
        focusEl(els.emptyTitle);
        return true;
      }
      data = next;
      if (!options.keepPeriod && data.recap && data.recap.anchor) {
        // First load or a period change starts at the current date.
        anchor = data.recap.anchor;
      }
      render();
      showState('data');
      showLeaderboard();
      return true;
    } catch (_) {
      if (request !== requestId) return false;
      showError('Could not load your recap.', 'Check your connection, then try again.', 'retry');
      return false;
    } finally {
      clearTimeout(timer);
      if (request === requestId) {
        busy = false;
        els.retry.disabled = false;
        els.again.disabled = false;
        els.againPeriod.disabled = false;
        if (els.content && typeof els.content.removeAttribute === 'function') {
          els.content.removeAttribute('aria-busy');
        }
      }
    }
  }

  async function goTo(nextAnchor) {
    anchor = nextAnchor;
    await load({ force: true, keepPeriod: true });
  }

  els.tabs.forEach((tab, index) => {
    tab.addEventListener('click', () => {
      const chosen = tab.dataset.period;
      if (!['week', 'month', 'year'].includes(chosen) || chosen === kind) return;
      kind = chosen;
      setActiveTabs();
      // Switching period goes to the period that holds today, like the desktop app.
      const today = (data && data.today) || anchor;
      goTo(today);
    });
    tab.addEventListener('keydown', (event) => {
      let nextIndex = null;
      if (event.key === 'ArrowRight' || event.key === 'ArrowDown') nextIndex = (index + 1) % els.tabs.length;
      else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') nextIndex = (index - 1 + els.tabs.length) % els.tabs.length;
      else if (event.key === 'Home') nextIndex = 0;
      else if (event.key === 'End') nextIndex = els.tabs.length - 1;
      if (nextIndex === null) return;
      event.preventDefault();
      const target = els.tabs[nextIndex];
      focusEl(target);
      if (target.dataset.period !== kind) target.click();
    });
  });
  els.prev.addEventListener('click', () => {
    if (anchor) goTo(shiftDate(anchor, kind, -1));
  });
  els.next.addEventListener('click', () => {
    if (anchor) goTo(shiftDate(anchor, kind, 1));
  });

  els.retry.addEventListener('click', () => {
    if (els.retry.dataset.mode === 'login') {
      location.assign('/login');
      return;
    }
    load({ force: true, showLoading: !data });
  });
  els.again.addEventListener('click', () => load({ force: true }));
  els.againPeriod.addEventListener('click', () => load({ force: true }));
  els.exportWeek.addEventListener('click', () => {
    if (!data) return;
    const blob = new Blob([weekExportText(data)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = weekExportName(data);
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  });

  const applyReduceMotion = () => {
    const root = document.documentElement;
    if (!root || !root.classList) return;
    if (!('requestAnimationFrame' in window) || reduceMotion.matches) root.classList.add('reduce-motion');
    else root.classList.remove('reduce-motion');
  };
  if (typeof reduceMotion.addEventListener === 'function') {
    reduceMotion.addEventListener('change', applyReduceMotion);
  }
  applyReduceMotion();

  if (els.usernameForm) {
    els.usernameForm.addEventListener('submit', saveUsername);
  }
  if (els.optIn) {
    els.optIn.addEventListener('change', toggleLeaderboardOptIn);
  }

  load({ showLoading: true });
})();
