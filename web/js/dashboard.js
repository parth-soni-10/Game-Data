// Recap dashboard: read only. Reads the key from localStorage, asks
// /api/summary for the numbers and draws loading, error, empty and data states.
// Each game in the manage list can mark an app as not a game (POST /api/app-rule)
// or delete it behind one confirm. Game names and profile names are set with
// textContent, never as HTML.

import { weekExportName, weekExportText } from './week-export.js';
import { clampSeconds, formatDuration, formatFull } from './duration.js';
import { recapImageData, recapImageName, drawRecapImage } from './recap-image.js';
import { gameStoreUrl } from './store-links.js';
import { appendGameMeta, renderPlayHeatmap } from './dashboard-meta.js';

(() => {
  'use strict';

  const STORAGE_KEY = 'gamehours.key';
  const THEME_KEY = 'gamehours.theme';
  const TIMEOUT_MS = 15000;
  const NS = 'http://www.w3.org/2000/svg';
  const MONTHS = [
    'January', 'February', 'March', 'April', 'May', 'June',
    'July', 'August', 'September', 'October', 'November', 'December',
  ];
  const WEEKDAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
  const STALE_AFTER_MS = 24 * 60 * 60 * 1000;
  const POSTER_CACHE_KEY = 'gamehours.poster-cache.v1';
  const POSTER_CACHE_VERSION = 2;
  const POSTER_NOISE = new Set([
    'repack', 'repacks', 'fitgirl', 'dodi', 'codex', 'plaza', 'skidrow',
    'empress', 'razor1911', 'reloaded', 'prophet', 'cpy', 'goldberg', 'steamemu',
    'onlinefix', 'crack', 'cracked', 'elamigos', 'tenoke', 'masquerade', 'hoodlum',
    'rune', 'goggames', 'multi', 'uncut',
  ]);
  const POSTER_EDITION = new Set([
    'definitive', 'deluxe', 'ultimate', 'complete', 'gold', 'premium', 'standard',
    'enhanced', 'remastered', 'goty', 'game', 'of', 'the', 'year', 'collection',
    'bundle', 'directors', 'cut', 'special', 'edition', 'latest', 'proper', 'rip',
  ]);
  const POSTER_CACHE_MS = 7 * 24 * 60 * 60 * 1000;
  const POSTER_MISS_MS = 24 * 60 * 60 * 1000;
  const POSTER_CACHE_LIMIT = 300;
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
    main: document.getElementById('main'),
    pageTitle: document.getElementById('recap-page-title'),
    view: document.getElementById('recap-view'),
    controls: document.getElementById('recap-controls'),
    tabs: [...document.querySelectorAll('[data-period]')],
    tabsGroup: typeof document.querySelector === 'function' ? document.querySelector('.recap-tabs') : null,
    prev: document.getElementById('period-prev'),
    next: document.getElementById('period-next'),
    hero: document.getElementById('recap-hero'),
    art: document.getElementById('hero-art'),
    periodLabel: document.getElementById('recap-period-label'),
    subtitle: document.getElementById('recap-subtitle'),
    heading: document.getElementById('recap-heading'),
    total: document.getElementById('recap-total'),
    games: document.getElementById('stat-games'),
    finished: document.getElementById('stat-finished'),
    rating: document.getElementById('stat-rating'),
    ratingNote: document.getElementById('stat-rating-note'),
    change: document.getElementById('period-change'),
    who: document.getElementById('profile-name'),
    freshness: document.getElementById('recap-freshness'),
    lastUpdated: document.getElementById('last-updated'),
    staleNote: document.getElementById('stale-note'),
    emptyFreshness: document.getElementById('empty-freshness'),
    emptyLastUpdated: document.getElementById('empty-last-updated'),
    emptyStaleNote: document.getElementById('empty-stale-note'),
    content: document.getElementById('recap-content'),
    periodEmpty: document.getElementById('period-empty'),
    againPeriod: document.getElementById('again-period'),
    bars: document.getElementById('recap-bars'),
    barsNote: document.getElementById('bars-note'),
    busiest: document.getElementById('busiest-label'),
    playHeatmap: document.getElementById('play-heatmap'),
    heatmapNote: document.getElementById('play-heatmap-note'),
    heatmapEmpty: document.getElementById('play-heatmap-empty'),
    gameCount: document.getElementById('game-count'),
    gameCountWord: document.getElementById('game-count-word'),
    posterGrid: document.getElementById('recap-games'),
    gameList: document.getElementById('games'),
    gameEmpty: document.getElementById('games-empty'),
    hideZeroGames: document.getElementById('hide-zero-games'),
    gamesTitle: document.getElementById('games-title'),
    truncatedNote: document.getElementById('truncated-note'),
    signOut: document.getElementById('sign-out'),
    exportWeek: document.getElementById('export-week'),
    shareRecap: document.getElementById('share-recap'),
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
    shareBar: document.getElementById('share-bar'),
    shareLegend: document.getElementById('share-legend'),
    glancePeriod: document.getElementById('glance-period'),
    statBusiest: document.getElementById('stat-busiest'),
    statTopGame: document.getElementById('stat-top-game'),
    statTopGameTime: document.getElementById('stat-top-game-time'),
    statTotal: document.getElementById('stat-total'),
    statTotalNote: document.getElementById('stat-total-note'),
    statGamesNote: document.getElementById('stat-games-note'),
    kpiSpark: document.getElementById('kpi-spark'),
    topGames: document.getElementById('top-games'),
    rankedNote: document.getElementById('ranked-note'),
    sideWeekCard: document.getElementById('side-week-card'),
    sideWeekTotal: document.getElementById('side-week-total'),
    sideWeekRange: document.getElementById('side-week-range'),
    sideWeekBars: document.getElementById('side-week-bars'),
    mobileWeek: document.getElementById('mobile-week'),
    mobileWeekTotal: document.getElementById('mobile-week-total'),
    mobileWeekRange: document.getElementById('mobile-week-range'),
    mobileWeekBars: document.getElementById('mobile-week-bars'),
    mobileGoal: document.getElementById('mobile-goal'),
    mobileGoalStatus: document.getElementById('mobile-goal-status'),
    mobileGoalBar: document.getElementById('mobile-goal-bar'),
    mobileGoalFill: document.getElementById('mobile-goal-fill'),
    mobileGoalNote: document.getElementById('mobile-goal-note'),
    sideGoal: document.getElementById('side-goal'),
    sideGoalStatus: document.getElementById('side-goal-status'),
    sideGoalBar: document.getElementById('side-goal-bar'),
    sideGoalFill: document.getElementById('side-goal-fill'),
    sideGoalNote: document.getElementById('side-goal-note'),
    goalCard: document.getElementById('goal-card'),
    goalStatus: document.getElementById('goal-status'),
    goalBar: document.getElementById('goal-bar'),
    goalFill: document.getElementById('goal-fill'),
    goalNote: document.getElementById('goal-note'),
    sideAvatar: document.getElementById('side-avatar'),
    sideName: document.getElementById('side-name'),
    mobilebarChip: document.getElementById('mobilebar-page'),
    navRhythmCount: document.getElementById('nav-rhythm-count'),
    navGamesCount: document.getElementById('nav-games-count'),
    navManageCount: document.getElementById('nav-manage-count'),
    leaderboard: document.getElementById('leaderboard'),
    usernameForm: document.getElementById('username-form'),
    usernameInput: document.getElementById('leaderboard-username'),
    saveUsername: document.getElementById('save-username'),
    accountNote: document.getElementById('leaderboard-account-note'),
    lockNote: document.getElementById('leaderboard-lock-note'),
    optIn: document.getElementById('leaderboard-opt-in'),
    current: document.getElementById('leaderboard-current'),
    leaderboardGames: document.getElementById('leaderboard-games'),
    leaderboardUsers: document.getElementById('leaderboard-users'),
    leaderboardGamesEmpty: document.getElementById('leaderboard-games-empty'),
    leaderboardUsersEmpty: document.getElementById('leaderboard-users-empty'),
    leaderboardStatus: document.getElementById('leaderboard-status'),
    friends: document.getElementById('friends'),
    exportAccount: document.getElementById('export-account'),
    deleteAccount: document.getElementById('delete-account'),
    cancelDeleteAccount: document.getElementById('cancel-delete-account'),
    deleteAccountNote: document.getElementById('delete-account-note'),
    accountDataNote: document.getElementById('account-data-note'),
  };
  const retryLabel = els.retry.querySelector('.btn__text');

  let kind = initialPeriod();
  let anchor = '';
  let data = null;
  let busy = false;
  let requestId = 0;
  let hideZeroPlaytime = false;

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

  // KPI count-up: each number runs once, when it first scrolls into view.
  // Reduced motion, hidden pages and the test DOM keep the final value.
  const canCount = typeof window !== 'undefined'
    && 'IntersectionObserver' in window
    && 'requestAnimationFrame' in window;
  const counted = new WeakSet();
  const pendingCounts = new WeakMap();
  let countObserver = null;

  function animateNumber(el, to, format) {
    if (!el) return;
    const target = Number(to);
    const finalText = format(Number.isFinite(target) ? target : 0);
    if (!Number.isFinite(target) || target <= 0 || reduceMotion.matches || !canCount || counted.has(el)) {
      el.textContent = finalText;
      return;
    }
    const existing = pendingCounts.get(el);
    if (existing) {
      existing.to = target;
      existing.format = format;
      if (existing.state === 'pending') el.textContent = format(0);
      return;
    }
    const entry = { to: target, format, state: 'pending' };
    pendingCounts.set(el, entry);
    el.textContent = format(0);
    if (!countObserver) {
      countObserver = new IntersectionObserver((entries) => {
        for (const item of entries) {
          if (!item.isIntersecting) continue;
          const targetEl = item.target;
          const current = pendingCounts.get(targetEl);
          countObserver.unobserve(targetEl);
          if (!current || current.state !== 'pending') continue;
          current.state = 'running';
          const showFinal = () => {
            targetEl.textContent = current.format(current.to);
            counted.add(targetEl);
            pendingCounts.delete(targetEl);
          };
          if (reduceMotion.matches) {
            showFinal();
            continue;
          }
          const started = performance.now();
          const duration = 620;
          const step = (now) => {
            if (reduceMotion.matches) {
              showFinal();
              return;
            }
            const t = Math.min(1, (now - started) / duration);
            const eased = 1 - Math.pow(1 - t, 3);
            targetEl.textContent = current.format(current.to * eased);
            if (t < 1) requestAnimationFrame(step);
            else showFinal();
          };
          requestAnimationFrame(step);
        }
      }, { threshold: 0.2 });
    }
    countObserver.observe(el);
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
        meta.setAttribute('content', next === 'dark' ? '#09100d' : '#f1f1ee');
      }
    }
  }

  applyTheme(resolvedTheme());

  // Theme changes wipe out from the toggle as a circle where View Transitions
  // are supported. Other browsers switch at once, and reduced motion never wipes.
  let themeSwitchInFlight = false;
  function switchTheme(event) {
    if (themeSwitchInFlight) return;
    const next = resolvedTheme() === 'dark' ? 'light' : 'dark';
    const commit = () => {
      try {
        localStorage.setItem(THEME_KEY, next);
      } catch (_) {
        // Private mode: the switch still applies for this visit.
      }
      applyTheme(next);
    };
    if (typeof document.startViewTransition !== 'function' || reduceMotion.matches || !themeRoot || !themeRoot.style) {
      commit();
      return;
    }
    let x = (Number(window.innerWidth) || 0) / 2;
    let y = (Number(window.innerHeight) || 0) / 2;
    const rect = els.themeToggle && typeof els.themeToggle.getBoundingClientRect === 'function'
      ? els.themeToggle.getBoundingClientRect()
      : null;
    if (event && typeof event.clientX === 'number' && (event.clientX || event.clientY)) {
      x = event.clientX;
      y = event.clientY;
    } else if (rect) {
      x = rect.left + rect.width / 2;
      y = rect.top + rect.height / 2;
    }
    const width = Number(window.innerWidth) || 0;
    const height = Number(window.innerHeight) || 0;
    const radius = Math.hypot(Math.max(x, width - x), Math.max(y, height - y));
    themeRoot.style.setProperty('--theme-x', `${x}px`);
    themeRoot.style.setProperty('--theme-y', `${y}px`);
    themeRoot.style.setProperty('--theme-r', `${radius}px`);
    themeSwitchInFlight = true;
    if (themeRoot.classList) themeRoot.classList.add('theme-wipe', 'theme-switching');
    const finish = () => {
      themeSwitchInFlight = false;
      if (themeRoot.classList) themeRoot.classList.remove('theme-wipe', 'theme-switching');
    };
    let transition;
    try {
      transition = document.startViewTransition(commit);
    } catch (_) {
      commit();
      finish();
      return;
    }
    if (transition && transition.finished && typeof transition.finished.then === 'function') {
      transition.finished.then(finish, finish);
    } else {
      setTimeout(finish, 320);
    }
  }

  if (els.themeToggle) {
    els.themeToggle.addEventListener('click', switchTheme);
  }
  if (darkQuery && typeof darkQuery.addEventListener === 'function') {
    darkQuery.addEventListener('change', () => {
      if (!storedTheme()) applyTheme(resolvedTheme());
    });
  }

  // ---------- pages and sidebar nav ----------

  const PAGES = ['recap', 'overview', 'rhythm', 'games', 'insights', 'leaderboard', 'friends', 'manage'];
  const PAGE_TITLES = {
    recap: 'Your recap',
    overview: 'Overview',
    rhythm: 'Rhythm',
    games: 'Games',
    insights: 'Insights',
    leaderboard: 'Leaderboard',
    friends: 'Friends',
    manage: 'Manage games',
  };
  // Old sidebar links used hash fragments. Map each one to its own page URL.
  const LEGACY_HASHES = {
    '#recap': 'recap',
    '#overview': 'overview',
    '#rhythm': 'rhythm',
    '#library': 'games',
    '#games': 'games',
    '#insights': 'insights',
    '#leaderboard': 'leaderboard',
    '#friends': 'friends',
    '#manage': 'manage',
  };
  const navLinks = typeof document.querySelectorAll === 'function'
    ? [...document.querySelectorAll('[data-nav]')]
    : [];
  let currentPage = 'recap';

  function pageFromPath(pathname) {
    const clean = String(pathname || '').replace(/\/+$/, '');
    if (clean === '/dashboard') return 'recap';
    const match = clean.match(/^\/dashboard\/([a-z]+)$/);
    return match && PAGES.includes(match[1]) ? match[1] : '';
  }

  function pageUrl(page) {
    return kind === 'month' ? `/dashboard/${page}` : `/dashboard/${page}?period=${kind}`;
  }

  function initialPeriod() {
    const m = typeof location !== 'undefined' && typeof location.search === 'string'
      ? location.search.match(/[?&]period=(week|month|year)(?:&|$)/)
      : null;
    return m ? m[1] : 'month';
  }

  function syncPeriodUrl() {
    try {
      if (typeof location === 'undefined' || typeof location.href !== 'string') return;
      const h = window.history;
      if (!h || typeof h.replaceState !== 'function') return;
      const u = new URL(location.href);
      if (kind === 'month') u.searchParams.delete('period'); else u.searchParams.set('period', kind);
      h.replaceState(h.state, '', u.pathname + u.search + u.hash);
    } catch (_) {}
  }

  function legacyHashPage(hash) {
    const key = String(hash || '').toLowerCase();
    return Object.prototype.hasOwnProperty.call(LEGACY_HASHES, key) ? LEGACY_HASHES[key] : '';
  }

  function setActiveNav(page) {
    for (const other of navLinks) {
      if (!other) continue;
      // The sidebar and the compact phone nav both carry the same links, so
      // the active state follows the page, not one copy of the link.
      const linkPage = typeof other.getAttribute === 'function' ? other.getAttribute('data-nav') : '';
      const on = linkPage === page;
      if (other.classList) other.classList.toggle('is-active', on);
      if (on && typeof other.setAttribute === 'function') other.setAttribute('aria-current', 'true');
      else if (typeof other.removeAttribute === 'function') other.removeAttribute('aria-current');
    }
  }

  function pageNeedsLeaderboard(page) {
    return page === 'insights' || page === 'leaderboard';
  }

  function pageNeedsFriends(page) {
    return page === 'friends';
  }

  function readyForLeaderboard() {
    return Boolean((els.view && !els.view.hidden) || (els.empty && !els.empty.hidden));
  }

  function withViewTransition(update) {
    if (typeof document.startViewTransition === 'function' && !reduceMotion.matches) {
      document.startViewTransition(() => { update(); });
    } else {
      update();
    }
  }

  function applyPage(page) {
    const next = PAGES.includes(page) ? page : 'recap';
    currentPage = next;
    if (els.main && els.main.dataset) els.main.dataset.page = next;
    const heading = PAGE_TITLES[next];
    setText(els.pageTitle, heading);
    setText(els.mobilebarChip, heading);
    try {
      document.title = `${heading}: Game Hours`;
    } catch (_) {
      // Title updates are optional on a minimal DOM.
    }
    setActiveNav(next);
    if (els.content) {
      const period = currentPeriod();
      if (next === 'manage') els.content.hidden = false;
      else if (period) els.content.hidden = !period.hasSessions;
    }
    if (els.leaderboard) {
      if (!pageNeedsLeaderboard(next)) els.leaderboard.hidden = true;
      else if (readyForLeaderboard()) showLeaderboard();
    }
    if (els.friends) {
      if (!pageNeedsFriends(next)) {
        els.friends.hidden = true;
        if (window.GHFriends && typeof window.GHFriends.hide === 'function') window.GHFriends.hide();
      } else if (readyForLeaderboard()) {
        showFriends();
      }
    }
  }

  function writeHistory(page, method) {
    try {
      const historyApi = window.history;
      if (!historyApi || typeof historyApi[method] !== 'function') return;
      historyApi[method]({ page }, '', pageUrl(page));
    } catch (_) {
      // The page still changes when history is blocked.
    }
  }

  function syncFromLocation() {
    const hashPage = legacyHashPage(location.hash);
    if (hashPage) {
      applyPage(hashPage);
      writeHistory(hashPage, 'replaceState');
      return;
    }
    const pathPage = pageFromPath(location.pathname);
    if (pathPage) {
      applyPage(pathPage);
      return;
    }
    applyPage('recap');
    writeHistory('recap', 'replaceState');
  }

  for (const link of navLinks) {
    if (!link || typeof link.addEventListener !== 'function') continue;
    link.addEventListener('click', (event) => {
      if (event && event.defaultPrevented) return;
      if (event && (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey)) return;
      if (event && event.button !== undefined && event.button !== 0) return;
      const page = typeof link.getAttribute === 'function' ? link.getAttribute('data-nav') : '';
      if (!PAGES.includes(page)) return;
      if (event && typeof event.preventDefault === 'function') event.preventDefault();
      writeHistory(page, 'pushState');
      withViewTransition(() => applyPage(page));
    });
  }
  if (typeof window.addEventListener === 'function') {
    window.addEventListener('popstate', () => withViewTransition(syncFromLocation));
    window.addEventListener('hashchange', () => {
      if (legacyHashPage(location.hash)) withViewTransition(syncFromLocation);
    });
  }
  syncFromLocation();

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

  const STEAM_ICON_BASE = 'https://cdn.cloudflare.steamstatic.com/steam/apps';

  function steamIconFromPoster(value) {
    const text = safeImage(value);
    const match = text.match(/^https:\/\/cdn(?:\.cloudflare|\.akamai)\.steamstatic\.com\/steam\/apps\/(\d+)\//i);
    return match ? `${STEAM_ICON_BASE}/${match[1]}/capsule_231x87.jpg` : '';
  }

  function gameIconUrl(game) {
    return safeImage(game && game.iconUrl) || steamIconFromPoster(game && game.posterUrl);
  }

  function attachFallbackIcon(node, iconUrl, iconClass, hideClass) {
    const src = safeImage(iconUrl);
    if (!src || !node) return;
    const img = document.createElement('img');
    img.className = iconClass;
    img.alt = '';
    img.loading = 'lazy';
    img.decoding = 'async';
    img.hidden = true;
    img.addEventListener('load', () => {
      img.hidden = false;
      node.classList.add(hideClass);
    });
    img.addEventListener('error', () => {
      img.hidden = true;
      node.classList.remove(hideClass);
    });
    img.src = src;
    node.appendChild(img);
  }

  function makeGameAvatar(name, iconUrl) {
    const avatar = span('game__avatar', initials(name));
    avatar.setAttribute('aria-hidden', 'true');
    attachFallbackIcon(avatar, iconUrl, 'game__avatar__icon', 'has-icon');
    return avatar;
  }

  let posterCache = loadPosterCache();
  const posterInflight = new Map();
  let keyHashCache = '';
  let keyHashPromise = null;

  function posterVersionWord(word) {
    const body = word.startsWith('v') ? word.slice(1) : word;
    return /[0-9]/.test(body) && /^[0-9._-]+$/.test(body) && body.includes('.');
  }

  function posterTitleKey(value) {
    const text = String(value || '').normalize('NFKC')
      .replace(/\bv?\d+(?:[._]\d+)+\b|\bv\d+\b/gi, ' ');
    const words = [];
    let current = '';
    for (const ch of text) {
      if (ch === '™' || ch === '®' || ch === '©' || ch === "'" || ch === '’') continue;
      if (/[\p{L}\p{N}+#]/u.test(ch)) current += ch.toLowerCase();
      else if (current) {
        words.push(current);
        current = '';
      }
    }
    if (current) words.push(current);
    const cleaned = words
      .filter((word) => !POSTER_NOISE.has(word) && !posterVersionWord(word))
      .join(' ');
    return cleaned.startsWith('the ') ? cleaned.slice(4) : cleaned;
  }

  function posterStripEdition(normalized) {
    const words = normalized.split(' ').filter(Boolean);
    while (words.length > 0 && POSTER_EDITION.has(words[words.length - 1])) words.pop();
    return words.join(' ');
  }

  function loadPosterCache() {
    try {
      const raw = localStorage.getItem(POSTER_CACHE_KEY);
      const parsed = raw ? JSON.parse(raw) : null;
      if (parsed && typeof parsed === 'object' && !Array.isArray(parsed)) return parsed;
    } catch (_) {
      // Storage blocked or damaged: keep a memory cache for this visit.
    }
    return {};
  }

  function savePosterCache() {
    try {
      const keys = Object.keys(posterCache);
      if (keys.length > POSTER_CACHE_LIMIT) {
        keys.sort((a, b) => (Number(posterCache[a] && posterCache[a].at) || 0) - (Number(posterCache[b] && posterCache[b].at) || 0));
        for (const key of keys.slice(0, keys.length - POSTER_CACHE_LIMIT)) delete posterCache[key];
      }
      localStorage.setItem(POSTER_CACHE_KEY, JSON.stringify(posterCache));
    } catch (_) {
      // Storage blocked: the memory cache still stops repeat lookups.
    }
  }

  function posterCacheGet(name) {
    const key = posterTitleKey(name);
    if (!key) return null;
    const entry = posterCache[key];
    if (!entry || typeof entry !== 'object') return null;
    // Cache entries from before the app-sent cover matching carry no version.
    // Drop them, so an old placeholder miss is looked up again.
    if (Number(entry.v) !== POSTER_CACHE_VERSION) {
      delete posterCache[key];
      savePosterCache();
      return null;
    }
    const ttl = safeImage(entry.url) ? POSTER_CACHE_MS : POSTER_MISS_MS;
    const at = Number(entry.at) || 0;
    if (!at || Date.now() - at > ttl) {
      delete posterCache[key];
      savePosterCache();
      return null;
    }
    return { key, url: safeImage(entry.url) };
  }

  function posterCacheSet(key, url) {
    if (!key) return;
    posterCache[key] = { url: safeImage(url), at: Date.now(), v: POSTER_CACHE_VERSION };
    savePosterCache();
  }

  function pickPosterMatch(results, name, matchedQuery) {
    const wanted = posterTitleKey(name);
    const wantedShort = posterStripEdition(wanted);
    const alternate = posterTitleKey(matchedQuery);
    const alternateShort = posterStripEdition(alternate);
    if (!wanted || !Array.isArray(results)) return '';
    let best = null;
    let bestScore = 0;
    for (const item of results) {
      if (!item || typeof item !== 'object' || !safeImage(item.posterUrl)) continue;
      const title = posterTitleKey(item.name);
      const titleShort = posterStripEdition(title);
      let score = 0;
      if (title === wanted) score = 2;
      else if (wantedShort && titleShort === wantedShort) score = 1;
      if (alternate) {
        if (title === alternate) score = Math.max(score, 2);
        else if (alternateShort && titleShort === alternateShort) score = Math.max(score, 1);
      }
      if (score > bestScore) {
        best = item;
        bestScore = score;
      }
    }
    return best ? safeImage(best.posterUrl) : '';
  }

  async function getKeyHash(key) {
    if (keyHashCache) return keyHashCache;
    if (!keyHashPromise) {
      keyHashPromise = (async () => {
        const cryptoApi = window.crypto || (typeof crypto !== 'undefined' ? crypto : null);
        const TextEncoderCtor = window.TextEncoder || (typeof TextEncoder !== 'undefined' ? TextEncoder : null);
        if (!cryptoApi || !cryptoApi.subtle || !TextEncoderCtor) return '';
        const normalized = String(key || '').normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
        if (!normalized) return '';
        const digest = await cryptoApi.subtle.digest('SHA-256', new TextEncoderCtor().encode(normalized));
        const hash = [...new Uint8Array(digest)]
          .map((byte) => byte.toString(16).padStart(2, '0'))
          .join('');
        keyHashCache = hash;
        return hash;
      })();
      keyHashPromise.finally(() => { keyHashPromise = null; }).catch(() => {});
    }
    return keyHashPromise;
  }

  function lookupPoster(name) {
    const key = posterTitleKey(name);
    if (!key) return Promise.resolve('');
    const cached = posterCacheGet(name);
    if (cached) return Promise.resolve(cached.url);
    const existing = posterInflight.get(key);
    if (existing) return existing;
    const rawKey = getKey();
    if (!rawKey) return Promise.resolve('');
    const task = (async () => {
      try {
        const keyHash = await getKeyHash(rawKey);
        if (!keyHash) return '';
        const res = await fetch('/api/posters', {
          method: 'POST',
          headers: { 'content-type': 'application/json', accept: 'application/json' },
          body: JSON.stringify({ keyHash, name: String(name || '') }),
        });
        let url = '';
        if (res && res.ok) {
          const payload = await res.json();
          url = safeImage(payload && payload.cover && payload.cover.posterUrl)
            || pickPosterMatch(payload && payload.results, name, payload && payload.matchedQuery);
        }
        posterCacheSet(key, url);
        return url;
      } catch (_) {
        posterCacheSet(key, '');
        return '';
      } finally {
        posterInflight.delete(key);
      }
    })();
    posterInflight.set(key, task);
    return task;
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

  function attachPosterImage(box, posterUrl) {
    const art = box && box._posterArt;
    const src = safeImage(posterUrl);
    if (!art || !src || art.img) return false;
    const img = document.createElement('img');
    img.alt = art.alt || '';
    img.loading = 'lazy';
    img.decoding = 'async';
    img.addEventListener('load', () => {
      img.hidden = false;
      art.fallback.hidden = true;
      box.classList.add('is-loaded');
      box.classList.remove('is-placeholder');
    });
    img.addEventListener('error', () => {
      img.hidden = true;
      art.fallback.hidden = false;
      box.classList.remove('is-loaded');
      box.classList.add('is-placeholder');
    });
    img.src = src;
    art.img = img;
    box.appendChild(img);
    return true;
  }

  function makePoster(name, posterUrl, label, iconUrl) {
    const box = document.createElement('div');
    box.className = 'poster-tile__art';
    const fallback = document.createElement('span');
    fallback.className = 'poster-placeholder';
    fallback.textContent = initials(name);
    attachFallbackIcon(fallback, iconUrl, 'poster-placeholder__icon', 'has-icon');
    const time = document.createElement('span');
    time.className = 'poster-tile__time';
    time.textContent = label;
    box.appendChild(fallback);
    box.appendChild(time);
    box._posterArt = { fallback, img: null, alt: `${name} cover art` };
    if (!attachPosterImage(box, posterUrl)) box.classList.add('is-placeholder');
    return box;
  }

  function hydratePoster(box, name) {
    const cached = posterCacheGet(name);
    if (cached) {
      if (cached.url) attachPosterImage(box, cached.url);
      return;
    }
    lookupPoster(name).then((url) => {
      if (url && box && box.isConnected !== false) attachPosterImage(box, url);
    });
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
        ? `${period.kind === 'year' ? 'Months' : 'Days'} with play time, scaled to the busiest one. Hover, tap or use the arrow keys to read the exact time.`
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
    const zoneEls = [];
    const labelFor = (index) => {
      const bucket = buckets[index];
      return `${bucketFullLabel(bucket, period.kind)}: ${formatDuration(Number(bucket.seconds) || 0)}`;
    };
    const focusZone = (index) => {
      const next = Math.max(0, Math.min(buckets.length - 1, index));
      zoneEls.forEach((el, i) => el.setAttribute('tabindex', i === next ? '0' : '-1'));
      if (zoneEls[next] && typeof zoneEls[next].focus === 'function') zoneEls[next].focus();
      showTip(next);
    };
    buckets.forEach((bucket, index) => {
      const seconds = Number(bucket.seconds) || 0;
      const zone = document.createElement('button');
      zone.type = 'button';
      zone.className = 'rhythm__zone';
      zone.style.setProperty('left', `${(index / count) * 100}%`);
      zone.style.setProperty('width', `${(1 / count) * 100}%`);
      zone.setAttribute('title', labelFor(index));
      zone.setAttribute('aria-label', labelFor(index));
      zone.setAttribute('tabindex', index === 0 ? '0' : '-1');
      zone.addEventListener('pointerenter', () => showTip(index));
      zone.addEventListener('focus', () => showTip(index));
      zone.addEventListener('click', () => showTip(index));
      zone.addEventListener('keydown', (event) => {
        let target = null;
        if (event.key === 'ArrowRight' || event.key === 'ArrowDown') target = (index + 1) % buckets.length;
        else if (event.key === 'ArrowLeft' || event.key === 'ArrowUp') target = (index - 1 + buckets.length) % buckets.length;
        else if (event.key === 'Home') target = 0;
        else if (event.key === 'End') target = buckets.length - 1;
        if (target === null) return;
        if (typeof event.preventDefault === 'function') event.preventDefault();
        focusZone(target);
      });
      zoneEls.push(zone);
      zones.appendChild(zone);
    });
    zones.addEventListener('pointerleave', hideTip);
    zones.addEventListener('focusout', (event) => {
      if (!event.relatedTarget || !zones.contains(event.relatedTarget)) hideTip();
    });
    plot.appendChild(zones);

    chart.append(yAxis, plot);
    els.bars.appendChild(chart);
  }

  function renderKpis(period) {
    const total = clampSeconds(period.totalSeconds);
    animateNumber(els.statTotal, total, formatFull);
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
    const shown = buckets.length > 14 ? buckets.slice(buckets.length - 14) : buckets;
    const values = shown.map((bucket) => Number(bucket.seconds) || 0);
    const max = Math.max(0, ...values);
    const spark = div('spark');
    spark.setAttribute('aria-hidden', 'true');
    if (values.length < 2) {
      // A single bucket has no line to draw; show a flat baseline instead of
      // inventing a trend.
      const flat = span('spark__empty');
      spark.appendChild(flat);
      els.kpiSpark.appendChild(spark);
      return;
    }
    const W = 96;
    const H = 40;
    const padX = 4;
    const padY = 5;
    const step = (W - padX * 2) / (values.length - 1);
    const points = values.map((value, index) => ({
      x: padX + index * step,
      y: max > 0 ? padY + (1 - value / max) * (H - padY * 2) : H - padY,
    }));
    const line = points.map((p, i) => `${i === 0 ? 'M' : 'L'}${p.x.toFixed(1)} ${p.y.toFixed(1)}`).join(' ');
    const svg = svgEl('svg', {
      class: 'spark__svg',
      viewBox: `0 0 ${W} ${H}`,
      preserveAspectRatio: 'none',
      'aria-hidden': 'true',
      focusable: 'false',
    });
    if (max > 0) {
      const defs = svgEl('defs');
      const grad = svgEl('linearGradient', { id: 'kpi-spark-fill', x1: '0', y1: '0', x2: '0', y2: '1' });
      grad.appendChild(svgEl('stop', { offset: '0%', 'stop-color': 'var(--recap-accent)', 'stop-opacity': '0.3' }));
      grad.appendChild(svgEl('stop', { offset: '100%', 'stop-color': 'var(--recap-accent)', 'stop-opacity': '0.02' }));
      defs.appendChild(grad);
      svg.appendChild(defs);
      const last = points[points.length - 1];
      const first = points[0];
      svg.appendChild(svgEl('path', {
        d: `${line} L${last.x.toFixed(1)} ${H} L${first.x.toFixed(1)} ${H} Z`,
        class: 'spark__area',
        fill: 'url(#kpi-spark-fill)',
      }));
      svg.appendChild(svgEl('path', { d: line, class: 'spark__line', 'vector-effect': 'non-scaling-stroke' }));
      svg.appendChild(svgEl('circle', {
        cx: last.x.toFixed(1),
        cy: last.y.toFixed(1),
        r: '2.4',
        class: 'spark__dot',
      }));
    } else {
      svg.appendChild(svgEl('path', {
        d: `M${padX} ${H - padY} L${W - padX} ${H - padY}`,
        class: 'spark__line spark__line--flat',
        'vector-effect': 'non-scaling-stroke',
      }));
    }
    spark.appendChild(svg);
    els.kpiSpark.appendChild(spark);
  }

  function renderGlance(period) {
    setText(els.glancePeriod, period.label || '');
    const gamesPlayed = Number(period.gamesPlayed) || 0;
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
    if (els.subtitle) {
      els.subtitle.textContent = `${gamesPlayed} ${gamesPlayed === 1 ? 'game' : 'games'} · ${formatFull(period.totalSeconds)} played`;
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
      name.title = part.name;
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
      const nameText = String(game.name || 'Unnamed game');
      const nameEl = span('ranked__name', nameText);
      row.append(
        nameEl,
        span('ranked__value', formatDuration(game.seconds)),
      );
      const track = div('ranked__track');
      const fill = span('ranked__fill');
      const width = top > 0 ? Math.max(4, Math.min(100, ((Number(game.seconds) || 0) / top) * 100)) : 0;
      fill.style.setProperty('--w', `${width.toFixed(1)}%`);
      track.appendChild(fill);
      li.append(row, track);
      const share = total > 0 ? Math.round(((Number(game.seconds) || 0) / total) * 100) : 0;
      const label = `${index + 1}. ${game.name}: ${formatDuration(game.seconds)}, ${share}% of play time`;
      li.setAttribute('aria-label', label);
      li.setAttribute('data-tooltip', label);
      els.topGames.appendChild(li);
    });
    if (!games.length) {
      const li = document.createElement('li');
      li.className = 'empty-note';
      li.textContent = 'Play a game to see your top titles here.';
      els.topGames.appendChild(li);
    }
  }

  function setNavCount(name, value) {
    if (typeof document.querySelectorAll !== 'function') return;
    for (const node of document.querySelectorAll(`[data-nav-count="${name}"]`)) {
      setText(node, String(value));
    }
  }

  function storeLink(className, game, name) {
    const url = gameStoreUrl(game);
    if (!url) return null;
    const link = document.createElement('a');
    link.className = className;
    link.href = url;
    link.target = '_blank';
    link.rel = 'noopener noreferrer';
    link.setAttribute('aria-label', `Open ${name} store page in a new tab`);
    return link;
  }

  function renderGames(period) {
    const games = Array.isArray(period.games) ? period.games : [];
    setText(els.gameCount, String(games.length));
    setText(els.gameCountWord, games.length === 1 ? 'game' : 'games');
    setText(els.navGamesCount, String(games.length));
    setNavCount('games', games.length);
    if (els.posterGrid) {
      els.posterGrid.textContent = '';
      games.forEach((game, index) => {
        const name = String(game.name || 'Unnamed game');
        const li = document.createElement('li');
        li.className = 'poster-tile';
        li.style.setProperty('--i', String(index));
        li.setAttribute('aria-label', `${name}: ${formatDuration(game.seconds)}`);
        li.setAttribute('data-tooltip', name);
        const storedPoster = safeImage(game.posterUrl);
        let cachedPoster = null;
        if (storedPoster) {
          // The summary cover wins over an old placeholder cached in this
          // browser. Save it so the next visit starts with the right cover.
          const cached = posterCacheGet(name);
          if (!cached || cached.url !== storedPoster) posterCacheSet(posterTitleKey(name), storedPoster);
        } else {
          cachedPoster = posterCacheGet(name);
        }
        const posterUrl = storedPoster || (cachedPoster ? cachedPoster.url : '');
        const art = makePoster(name, posterUrl, formatDuration(game.seconds), gameIconUrl(game));
        li.appendChild(art);
        if (!storedPoster && !cachedPoster) hydratePoster(art, name);
        const caption = document.createElement('p');
        caption.className = 'poster-tile__name';
        caption.textContent = name;
        li.appendChild(caption);
        if (game.source) {
          const source = document.createElement('p');
          source.className = 'poster-tile__source';
          source.textContent = String(game.source);
          li.appendChild(source);
        }
        appendGameMeta(li, game, 'poster-tile', document);
        const tileLink = storeLink('poster-tile__link', game, name);
        if (tileLink) li.appendChild(tileLink);
        els.posterGrid.appendChild(li);
      });
    }
  }

  function applyHideZeroFilter() {
    if (!els.gameList) return;
    let visible = 0;
    for (const row of Array.from(els.gameList.children)) {
      const seconds = Number(row.dataset && row.dataset.seconds) || 0;
      row.hidden = hideZeroPlaytime && !(seconds > 0);
      if (!row.hidden) visible += 1;
    }
    if (els.gameEmpty) els.gameEmpty.hidden = !(hideZeroPlaytime && visible === 0);
    if (els.hideZeroGames) {
      els.hideZeroGames.setAttribute('aria-pressed', hideZeroPlaytime ? 'true' : 'false');
      els.hideZeroGames.textContent = hideZeroPlaytime
        ? 'Show all games'
        : 'Hide games with 0 play time';
    }
  }

  let manageSignature = null;

  function renderManageGames(games) {
    if (!els.gameList) return;
    setText(els.navManageCount, String(games.length));
    setNavCount('manage', games.length);
    // Period switches return the same library. Reuse the existing rows and
    // their listeners instead of rebuilding the full manage list each time.
    let signature = '';
    try {
      signature = JSON.stringify(games.map((game) => [
        game && game.name, game && game.source, game && game.seconds, game && game.days,
        game && game.posterUrl, game && game.iconUrl, game && game.exe, game && game.pathPattern,
        game && game.status, game && game.startedOn, game && game.finishedOn,
        game && game.halfStars, game && game.verdict, game && game.notes,
      ]));
    } catch (_) {
      signature = null;
    }
    if (signature && signature === manageSignature) {
      applyHideZeroFilter();
      return;
    }
    manageSignature = signature;
    els.gameList.textContent = '';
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
      li.dataset.seconds = String(seconds);

      const main = document.createElement('div');
      main.className = 'game__main';
      const avatar = makeGameAvatar(name, gameIconUrl(game));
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
      appendGameMeta(text, game, 'game', document);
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

      const rowLink = storeLink('game__link', game, name);
      if (rowLink) li.appendChild(rowLink);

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
    applyHideZeroFilter();
  }

  let weekSideSignature = null;

  function renderWeekSide(summaryData) {
    const allDays = Array.isArray(summaryData.days) ? summaryData.days : [];
    let signature = null;
    try {
      signature = JSON.stringify([
        summaryData.weekStart, summaryData.today, summaryData.weekSeconds,
        allDays.map((day) => [day && day.date, day && day.seconds]),
        summaryData.profile && summaryData.profile.name,
      ]);
    } catch (_) {
      signature = null;
    }
    if (signature && signature === weekSideSignature) return;
    weekSideSignature = signature;
    const weekStart = String(summaryData.weekStart || '');
    const today = String(summaryData.today || '');
    let days = allDays.filter((day) => {
      const date = String((day && day.date) || '');
      if (!date) return false;
      if (weekStart && date < weekStart) return false;
      if (today && date > today) return false;
      return true;
    });
    if (!days.length) days = allDays;
    const weekSeconds = clampSeconds(summaryData.weekSeconds);
    let range = '';
    if (days.length) {
      const first = parseDay(days[0].date);
      const last = parseDay(days[days.length - 1].date);
      const firstLabel = `${MONTHS[first.getMonth()].slice(0, 3)} ${first.getDate()}`;
      if (first.getTime() === last.getTime()) {
        range = firstLabel;
      } else {
        const lastLabel = first.getMonth() === last.getMonth()
          ? String(last.getDate())
          : `${MONTHS[last.getMonth()].slice(0, 3)} ${last.getDate()}`;
        range = `${firstLabel} – ${lastLabel}`;
      }
    }
    const rawName = String((summaryData.profile && summaryData.profile.name) || '').trim();
    const name = rawName === 'Player' ? '' : rawName;
    setText(els.sideName, name || 'Played on Game Hours');
    setText(els.sideAvatar, name ? initials(name) : 'GH');
    const targets = [
      [els.sideWeekTotal, els.sideWeekRange, els.sideWeekBars],
      [els.mobileWeekTotal, els.mobileWeekRange, els.mobileWeekBars],
    ];
    for (const [totalEl, rangeEl, barsEl] of targets) {
      animateNumber(totalEl, weekSeconds, formatFull);
      setText(rangeEl, range);
      if (!barsEl) continue;
      barsEl.textContent = '';
      const max = Math.max(0, ...days.map((day) => Number(day.seconds) || 0));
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
      barsEl.appendChild(bars);
      barsEl.setAttribute(
        'aria-label',
        `Daily play time this week: ${days.map((day) => formatDuration(Number(day.seconds) || 0)).join(', ')}. Total ${formatFull(weekSeconds)}.`,
      );
    }
    if (els.sideWeekCard) els.sideWeekCard.hidden = false;
    if (els.mobileWeek) {
      els.mobileWeek.hidden = false;
      if (typeof els.mobileWeek.setAttribute === 'function') els.mobileWeek.setAttribute('aria-busy', 'false');
    }
  }

  let freshnessSignature = null;

  function renderFreshness(summaryData) {
    const raw = summaryData && summaryData.lastUpdated;
    const ms = typeof raw === 'string' ? Date.parse(raw) : NaN;
    const groups = [
      [els.freshness, els.lastUpdated, els.staleNote],
      [els.emptyFreshness, els.emptyLastUpdated, els.emptyStaleNote],
    ];
    if (!Number.isFinite(ms)) {
      if (freshnessSignature === 'none') return;
      freshnessSignature = 'none';
      for (const [group, label, stale] of groups) {
        if (group) group.hidden = true;
        if (stale) stale.hidden = true;
      }
      return;
    }
    let label;
    try {
      label = new Date(ms).toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' });
    } catch (_) {
      label = new Date(ms).toISOString();
    }
    const stale = Date.now() - ms > STALE_AFTER_MS;
    const signature = JSON.stringify([ms, label, stale]);
    if (signature === freshnessSignature) return;
    freshnessSignature = signature;
    for (const [group, text, note] of groups) {
      setText(text, `Last updated ${label}`);
      if (note) note.hidden = !stale;
      if (group) group.hidden = false;
    }
  }

  let goalSignature = null;

  function renderGoal(summaryData) {
    const rawGoal = summaryData && summaryData.dailyGoalMinutes !== undefined
      ? summaryData.dailyGoalMinutes
      : summaryData && summaryData.profile && summaryData.profile.dailyGoalMinutes;
    const goalNumber = Number(rawGoal);
    const goal = Number.isFinite(goalNumber) ? Math.max(0, Math.min(1440, Math.round(goalNumber))) : 0;
    if (goal <= 0) {
      if (goalSignature === 'none') return;
      goalSignature = 'none';
      if (els.sideGoal) els.sideGoal.hidden = true;
      if (els.mobileGoal) els.mobileGoal.hidden = true;
      if (els.goalCard) els.goalCard.hidden = true;
      return;
    }
    const days = Array.isArray(summaryData.days) ? summaryData.days : [];
    const today = String(summaryData.today || '');
    const todayDay = days.find((day) => day.date === today) || days[days.length - 1] || null;
    const seconds = clampSeconds(todayDay ? todayDay.seconds : 0);
    const goalSeconds = goal * 60;
    const met = seconds >= goalSeconds;
    const pct = met ? 100 : Math.min(100, Math.round((seconds / goalSeconds) * 1000) / 10);
    const leftMinutes = met ? 0 : Math.ceil((goalSeconds - seconds) / 60);
    const played = formatDuration(seconds);
    const target = formatDuration(goalSeconds);
    const note = met
      ? `${played} of ${target} — goal met`
      : `${played} of ${target} · ${formatDuration(leftMinutes * 60)} left`;
    const status = met ? 'Goal met' : 'In progress';
    const signature = JSON.stringify([goal, seconds, met, pct, note, status]);
    if (signature === goalSignature) return;
    goalSignature = signature;
    for (const el of [els.sideGoalStatus, els.goalStatus, els.mobileGoalStatus]) setText(el, status);
    for (const el of [els.sideGoalNote, els.goalNote, els.mobileGoalNote]) setText(el, note);
    for (const el of [els.goalStatus]) {
      if (el && el.classList) {
        el.classList.toggle('recap-chip--good', met);
        el.classList.toggle('recap-chip--muted', !met);
      }
    }
    if (els.sideGoal) els.sideGoal.hidden = false;
    if (els.mobileGoal) els.mobileGoal.hidden = false;
    if (els.goalCard) els.goalCard.hidden = false;
    for (const [bar, fill] of [
      [els.sideGoalBar, els.sideGoalFill],
      [els.goalBar, els.goalFill],
      [els.mobileGoalBar, els.mobileGoalFill],
    ]) {
      if (bar) {
        bar.setAttribute('aria-valuemin', '0');
        bar.setAttribute('aria-valuemax', '100');
        bar.setAttribute('aria-valuenow', String(Math.round(pct)));
        bar.setAttribute('aria-label', `Daily goal: ${note}`);
      }
      if (fill && fill.style && typeof fill.style.setProperty === 'function') {
        fill.style.setProperty('--pct', `${pct}%`);
      }
    }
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
    animateNumber(els.total, clampSeconds(period.totalSeconds), formatFull);
    if (els.heading) {
      els.heading.setAttribute('aria-label', `Total play time: ${formatFull(period.totalSeconds)}`);
    }
    animateNumber(els.games, Number(period.gamesPlayed) || 0, (value) => String(Math.round(value)));
    animateNumber(els.finished, Number(period.finished) || 0, (value) => String(Math.round(value)));
    if (els.rating) {
      const rating = period.averageRating === null || period.averageRating === undefined
        ? null
        : Number(period.averageRating);
      if (rating === null || !Number.isFinite(rating)) els.rating.textContent = '—';
      else animateNumber(els.rating, rating, (value) => value.toFixed(1));
      els.rating.title = period.ratedCount > 0
        ? `Average of ${period.ratedCount} rated ${period.ratedCount === 1 ? 'session' : 'sessions'}`
        : 'No rated sessions in this period';
    }
    if (els.ratingNote) {
      els.ratingNote.textContent = period.ratedCount > 0 ? 'out of 5' : 'no ratings yet';
    }
    renderChange(period);
    const rawName = String((data.profile && data.profile.name) || '').trim();
    const name = rawName === 'Player' ? '' : rawName;
    setText(els.who, name ? `Played by ${name}` : 'Played on Game Hours');
  }

  let introPlayed = false;

  function playIntroOnce(active) {
    if (introPlayed || !active) return;
    const introRoot = document.body && document.body.classList ? document.body : els.view;
    if (!introRoot || !introRoot.classList) return;
    if (reduceMotion.matches || !('requestAnimationFrame' in window)) return;
    introPlayed = true;
    introRoot.classList.add('recap-intro');
    const setTimer = typeof window.setTimeout === 'function'
      ? window.setTimeout.bind(window)
      : (typeof setTimeout === 'function' ? setTimeout : null);
    if (setTimer) setTimer(() => introRoot.classList.remove('recap-intro'), 900);
  }

  function setActiveTabs() {
    els.tabs.forEach((tab) => {
      const selected = tab.dataset.period === kind;
      tab.classList.toggle('is-active', selected);
      tab.setAttribute('aria-pressed', selected ? 'true' : 'false');
    });
    const group = els.tabsGroup || (els.tabs[0] && els.tabs[0].parentElement);
    if (group && group.dataset) group.dataset.active = kind;
  }

  function render() {
    const period = currentPeriod();
    if (!period) return;
    playIntroOnce(Boolean(period.hasSessions));
    setActiveTabs();
    renderWeekSide(data);
    renderFreshness(data);
    renderGoal(data);
    renderHero(period);
    renderKpis(period);
    renderGlance(period);
    renderShare(period);
    if (els.shareRecap) {
      els.shareRecap.hidden = !(kind === 'year' && recapImageData(data));
    }
    renderRanked(period);
    renderPlayHeatmap({
      root: els.playHeatmap,
      note: els.heatmapNote,
      empty: els.heatmapEmpty,
      data,
      formatDuration,
      doc: document,
    });
    if (els.truncatedNote) els.truncatedNote.hidden = !data.truncated;
    renderManageGames(Array.isArray(data.games) ? data.games : []);
    els.content.hidden = !period.hasSessions && currentPage !== 'manage';
    els.periodEmpty.hidden = Boolean(period.hasSessions);
    if (period.hasSessions) {
      renderBars(period);
      renderGames(period);
    } else {
      if (els.bars) {
        els.bars.textContent = '';
        els.bars.setAttribute('aria-label', 'No time played in this period.');
      }
      setText(els.busiest, 'No play time in this period');
      setText(els.gameCount, '0');
      setText(els.gameCountWord, 'games');
      setText(els.navGamesCount, '0');
      setNavCount('games', 0);
      if (els.posterGrid) els.posterGrid.textContent = '';
      if (els.topGames) els.topGames.textContent = '';
    }
    if (els.navRhythmCount) {
      const active = (Array.isArray(period.buckets) ? period.buckets : [])
        .filter((bucket) => (Number(bucket.seconds) || 0) > 0).length;
      els.navRhythmCount.textContent = String(active);
      setNavCount('rhythm', active);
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

  function lockDateText(iso) {
    const ms = typeof iso === 'string' ? Date.parse(iso) : NaN;
    if (!Number.isFinite(ms)) return '';
    try {
      return new Date(ms).toLocaleDateString(undefined, { year: 'numeric', month: 'long', day: 'numeric' });
    } catch (_) {
      return new Date(ms).toISOString().slice(0, 10);
    }
  }

  function applyAccount(next) {
    account = next || {
      username: '',
      displayName: '',
      leaderboardOptIn: false,
      usernameLocked: false,
      usernameLockedUntil: null,
    };
    if (els.usernameInput && document.activeElement !== els.usernameInput) {
      els.usernameInput.value = String(account.username || '');
    }
    if (els.optIn) els.optIn.checked = account.leaderboardOptIn === true;
    if (els.current) {
      els.current.textContent = account.leaderboardOptIn === true
        ? `Public profile. Shown on the public leaderboard as ${account.displayName || 'Player'}. Anyone can see your stats.`
        : 'Private profile. Not on the public leaderboard. Your stats are hidden.';
    }
    const locked = account.usernameLocked === true && Boolean(account.usernameLockedUntil);
    if (els.lockNote) {
      if (locked) {
        const date = lockDateText(account.usernameLockedUntil);
        els.lockNote.textContent = date
          ? `Username locked until ${date}. You can change it again after that date.`
          : 'Username is locked for 15 days after it is saved.';
        els.lockNote.hidden = false;
      } else {
        els.lockNote.textContent = '';
        els.lockNote.hidden = true;
      }
    }
    if (els.usernameInput) els.usernameInput.readOnly = accountBusy || locked;
    if (els.saveUsername) els.saveUsername.disabled = accountBusy || locked;
  }

  function signedOut() {
    clearKey();
    location.assign('/login');
  }

  function leaderboardList(listEl, rows, nameKey, emptyEl) {
    if (!listEl) return;
    listEl.textContent = '';
    const entries = Array.isArray(rows) ? rows : [];
    const firstNamed = entries.find((row) => String((row && row[nameKey]) || '').trim());
    const top = firstNamed ? Number(firstNamed.seconds) || 0 : 0;
    let rendered = 0;
    entries.forEach((row, index) => {
      const name = String((row && row[nameKey]) || '').trim();
      if (!name) return;
      const seconds = clampSeconds(row.seconds);
      const li = document.createElement('li');
      li.className = 'ranked__item leaderboard-item';
      const line = div('ranked__row');
      const nameEl = span('ranked__name', name);
      line.append(
        span('leaderboard-rank', String(Number(row.rank) || index + 1)),
        nameEl,
        span('ranked__value', formatFull(seconds)),
      );
      const track = div('ranked__track');
      const fill = span('ranked__fill');
      const width = top > 0 ? Math.max(4, Math.min(100, (seconds / top) * 100)) : 0;
      fill.style.setProperty('--w', `${width.toFixed(1)}%`);
      track.appendChild(fill);
      if (nameKey === 'username') {
        const link = window.GHProfilePopup.link(name);
        link.append(line, track);
        li.append(link);
      } else {
        li.append(line, track);
      }
      const label = `${index + 1}. ${name}: ${formatFull(seconds)}`;
      li.setAttribute('aria-label', label);
      li.setAttribute('data-tooltip', label);
      listEl.appendChild(li);
      rendered += 1;
    });
    if (emptyEl) emptyEl.hidden = rendered > 0;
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
    if (!els.leaderboard || !pageNeedsLeaderboard(currentPage)) return;
    els.leaderboard.hidden = false;
    loadLeaderboard();
  }

  function showFriends() {
    if (!els.friends || !pageNeedsFriends(currentPage)) return;
    els.friends.hidden = false;
    if (window.GHFriends && typeof window.GHFriends.show === 'function') window.GHFriends.show();
  }

  function setAccountBusy(busy) {
    accountBusy = busy;
    const locked = Boolean(account && account.usernameLocked === true && account.usernameLockedUntil);
    if (els.saveUsername) els.saveUsername.disabled = busy || locked;
    if (els.optIn) els.optIn.disabled = busy;
    if (els.usernameInput) els.usernameInput.readOnly = busy || locked;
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
    if (account && account.usernameLocked === true && account.usernameLockedUntil) {
      const date = lockDateText(account.usernameLockedUntil);
      setNote(els.accountNote, date ? `Username is locked until ${date}.` : 'Username is locked for now.', false);
      return;
    }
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
      if (saved.res.status === 423 || (saved.body && saved.body.error === 'username_locked')) {
        if (saved.body && saved.body.account) {
          applyAccount(saved.body.account);
        } else if (saved.body && saved.body.unlockAt) {
          applyAccount({
            ...(account || { username: '', displayName: '', leaderboardOptIn: false }),
            usernameLocked: true,
            usernameLockedUntil: saved.body.unlockAt,
          });
        }
        const unlockAt = saved.body && (saved.body.unlockAt || (saved.body.account && saved.body.account.usernameLockedUntil));
        const date = lockDateText(unlockAt);
        setNote(
          els.accountNote,
          date ? `Username is locked until ${date}.` : accountErrorText(saved.res.status, saved.body, 'Username is locked for now.'),
          false,
        );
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
          : 'You are off the public leaderboard. Your name and stats are hidden.',
        true,
      );
      if (window.GHFriends && typeof window.GHFriends.reset === 'function') window.GHFriends.reset();
      loadLeaderboard();
    } catch (_) {
      if (els.optIn) els.optIn.checked = !wanted;
      setNote(els.accountNote, 'Could not update the leaderboard setting. Try again.', false);
    } finally {
      setAccountBusy(false);
    }
  }

  // ---------- account data export and delete ----------

  function armDeleteAccount(armed) {
    if (els.deleteAccountNote) els.deleteAccountNote.hidden = !armed;
    if (els.cancelDeleteAccount) els.cancelDeleteAccount.hidden = !armed;
    if (els.deleteAccount) {
      els.deleteAccount.textContent = armed ? 'Yes, delete account data' : 'Delete account data';
    }
  }

  async function exportAccountData() {
    if (accountBusy) return;
    setAccountBusy(true);
    if (els.accountDataNote) els.accountDataNote.textContent = '';
    try {
      const result = await accountPost({ action: 'export' });
      if (!result) return;
      if (result.res.status === 401) {
        signedOut();
        return;
      }
      if (!result.res.ok || !result.body || !result.body.export) {
        if (els.accountDataNote) els.accountDataNote.textContent = 'Could not export your data. Try again.';
        return;
      }
      const blob = new Blob([JSON.stringify(result.body.export, null, 2)], { type: 'application/json' });
      const url = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = url;
      link.download = 'gamehours-account.json';
      document.body.appendChild(link);
      link.click();
      link.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
      if (els.accountDataNote) els.accountDataNote.textContent = 'Your data file is ready.';
    } catch (_) {
      if (els.accountDataNote) els.accountDataNote.textContent = 'Could not export your data. Try again.';
    } finally {
      setAccountBusy(false);
    }
  }

  async function deleteAccountData() {
    if (accountBusy) return;
    setAccountBusy(true);
    try {
      const result = await accountPost({ action: 'delete' });
      if (!result) return;
      if (result.res.status === 401) {
        signedOut();
        return;
      }
      if (!result.res.ok || !result.body || !result.body.ok) {
        if (els.accountDataNote) els.accountDataNote.textContent = 'Could not delete your account data. Try again.';
        armDeleteAccount(false);
        return;
      }
      armDeleteAccount(false);
      if (result.body.account) applyAccount(result.body.account);
      if (window.GHFriends && typeof window.GHFriends.reset === 'function') window.GHFriends.reset();
      if (els.accountDataNote) els.accountDataNote.textContent = 'Your play data was deleted from the web account.';
      load({ force: true });
    } catch (_) {
      if (els.accountDataNote) els.accountDataNote.textContent = 'Could not delete your account data. Try again.';
      armDeleteAccount(false);
    } finally {
      setAccountBusy(false);
    }
  }

  if (els.exportAccount) {
    els.exportAccount.addEventListener('click', () => { exportAccountData(); });
  }
  if (els.deleteAccount) {
    els.deleteAccount.addEventListener('click', () => {
      if (!els.deleteAccountNote || els.deleteAccountNote.hidden) {
        armDeleteAccount(true);
        return;
      }
      deleteAccountData();
    });
  }
  if (els.cancelDeleteAccount) {
    els.cancelDeleteAccount.addEventListener('click', () => armDeleteAccount(false));
  }

  // ---------- states and loading ----------

  function showState(state) {
    // While loading, the footer and Suggest pill stay in the layout but stay
    // invisible, so they cannot shift out of the viewport when data arrives.
    if (document.body && document.body.classList) {
      if (state === 'loading') document.body.classList.add('recap-loading');
      else document.body.classList.remove('recap-loading');
    }
    els.loading.hidden = state !== 'loading';
    els.error.hidden = state !== 'error';
    els.empty.hidden = state !== 'empty';
    els.view.hidden = state !== 'data';
    els.controls.hidden = state !== 'data';
    if (state === 'loading' || state === 'error') {
      if (els.sideWeekCard) els.sideWeekCard.hidden = true;
    }
    // The mobile "This week" card stays in the layout while loading and on
    // errors, so its reserved space does not move the page when data arrives.
    if (els.mobileWeek) {
      els.mobileWeek.hidden = false;
      if (typeof els.mobileWeek.setAttribute === 'function') {
        els.mobileWeek.setAttribute('aria-busy', state === 'loading' ? 'true' : 'false');
      }
    }
    if (els.leaderboard && state !== 'data' && state !== 'empty') els.leaderboard.hidden = true;
    if (els.friends && state === 'error') els.friends.hidden = true;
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
        renderFreshness(next || {});
        showState('empty');
        showLeaderboard();
        if (currentPage === 'friends') showFriends();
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
      if (currentPage === 'friends') showFriends();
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
      syncPeriodUrl();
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
  async function shareRecapImage() {
    const image = recapImageData(data);
    if (!image) return;
    const canvas = document.createElement('canvas');
    canvas.width = 1200;
    canvas.height = 630;
    const ctx = canvas.getContext && canvas.getContext('2d');
    if (!ctx || !drawRecapImage(ctx, image, 1200, 630)) return;
    const fileName = recapImageName(image);
    const finishWithBlob = async (blob) => {
      if (!blob) return;
      try {
        const file = new File([blob], fileName, { type: 'image/png' });
        if (navigator.share && navigator.canShare && navigator.canShare({ files: [file] })) {
          await navigator.share({ files: [file], title: `Game Hours recap ${image.label}` });
          return;
        }
      } catch (_) {
        // Fall back to the download below.
      }
      const url = URL.createObjectURL(blob);
      const link = document.createElement('a');
      link.href = url;
      link.download = fileName;
      document.body.appendChild(link);
      link.click();
      link.remove();
      setTimeout(() => URL.revokeObjectURL(url), 1000);
    };
    if (typeof canvas.toBlob === 'function') {
      canvas.toBlob(finishWithBlob, 'image/png');
    } else if (typeof canvas.toDataURL === 'function') {
      const link = document.createElement('a');
      link.href = canvas.toDataURL('image/png');
      link.download = fileName;
      document.body.appendChild(link);
      link.click();
      link.remove();
    }
  }
  if (els.shareRecap) {
    els.shareRecap.addEventListener('click', () => { shareRecapImage(); });
  }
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
  if (els.hideZeroGames) {
    els.hideZeroGames.addEventListener('click', () => {
      hideZeroPlaytime = !hideZeroPlaytime;
      applyHideZeroFilter();
    });
  }

  load({ showLoading: true });
})();

// gh-extras-loader: insights and social panels are loaded after the
// critical dashboard render so the recap keeps its initial JS+CSS budget.
if (typeof document !== 'undefined') {
  const loadExtras = () => import('./insights.js').catch(() => null);
  const boot = () => {
    if (typeof setTimeout === 'function') setTimeout(loadExtras, 300);
    else loadExtras();
  };
  if (document.readyState === 'complete') boot();
  else if (typeof window !== 'undefined' && typeof window.addEventListener === 'function') {
    window.addEventListener('load', boot, { once: true });
  }
}
