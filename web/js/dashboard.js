// Recap dashboard: read only. Reads the key from localStorage, asks
// /api/summary for the numbers and draws loading, error, empty and data states.
// Each game in the manage list can mark an app as not a game (POST /api/app-rule)
// or delete it behind one confirm. Game names and profile names are set with
// textContent, never as HTML.

import { weekExportName, weekExportText } from './week-export.js';

(() => {
  'use strict';

  const STORAGE_KEY = 'gamehours.key';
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
    busiest: document.getElementById('busiest-label'),
    gameCount: document.getElementById('game-count'),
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

  function labelNode(text) {
    const span = document.createElement('span');
    span.textContent = text;
    return span;
  }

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
    for (const selector of ['.skip', '.recap-top', '.recap-main', '.recap-footer']) {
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

  function bucketDayLabel(bucket, kind) {
    const d = parseDay(bucket.date);
    if (kind === 'year') return MONTHS[d.getMonth()].slice(0, 3);
    if (kind === 'week') return `${WEEKDAYS[d.getDay()].slice(0, 3)} ${d.getDate()}`;
    return String(d.getDate());
  }

  function bucketFullLabel(bucket, kind) {
    const d = parseDay(bucket.date);
    if (kind === 'year') return MONTHS[d.getMonth()];
    if (kind === 'week') return `${WEEKDAYS[d.getDay()]} ${d.getDate()}`;
    return `${MONTHS[d.getMonth()]} ${d.getDate()}, ${d.getFullYear()}`;
  }

  function renderBars(period) {
    const buckets = Array.isArray(period.buckets) ? period.buckets : [];
    const peak = Math.max(0, ...buckets.map((b) => Number(b.seconds) || 0));
    const count = Math.max(1, buckets.length);
    const dense = count > 12;
    const axisMax = niceAxisMax(peak);
    els.bars.textContent = '';
    els.bars.setAttribute(
      'aria-label',
      `Time played by ${period.kind === 'year' ? 'month' : 'day'}. ${
        period.busiest
          ? `Busiest: ${period.busiest.label}, ${formatDuration(period.busiest.seconds)}.`
          : 'No time recorded.'
      }`,
    );
    els.busiest.textContent = period.busiest
      ? `Peak · ${period.busiest.label} · ${formatDuration(period.busiest.seconds)}`
      : 'No play time in this period';

    const chart = document.createElement('div');
    chart.className = dense ? 'rhythm rhythm--dense' : 'rhythm';
    if (period.kind === 'week') chart.classList.add('rhythm--week');

    const yAxis = document.createElement('div');
    yAxis.className = 'rhythm__y';
    yAxis.setAttribute('aria-hidden', 'true');
    [0, 0.5, 1].forEach((fraction) => {
      const tick = document.createElement('span');
      tick.className = 'rhythm__tick';
      tick.style.bottom = `${fraction * 100}%`;
      tick.textContent = formatDuration(Math.round(axisMax * fraction));
      yAxis.appendChild(tick);
    });

    const plot = document.createElement('div');
    plot.className = 'rhythm__plot';
    plot.style.setProperty('--count', String(count));

    const grid = document.createElement('div');
    grid.className = 'rhythm__grid';
    grid.setAttribute('aria-hidden', 'true');
    [1, 0.5, 0].forEach((fraction) => {
      const line = document.createElement('span');
      line.className = 'rhythm__line';
      line.style.bottom = `${fraction * 100}%`;
      grid.appendChild(line);
    });
    plot.appendChild(grid);

    const busiestIndex = period.busiest ? period.busiest.index : -1;
    buckets.forEach((bucket, index) => {
      const seconds = Number(bucket.seconds) || 0;
      const isBusiest = index === busiestIndex;
      const col = document.createElement('div');
      col.className = 'rhythm__col';
      if (seconds === 0) col.classList.add('is-zero');
      if (isBusiest) col.classList.add('is-busiest');
      col.style.setProperty('--i', String(index));
      col.title = `${bucketFullLabel(bucket, period.kind)}: ${formatDuration(seconds)}`;

      const track = document.createElement('div');
      track.className = 'rhythm__track';
      if (seconds > 0) {
        const pct = Math.max(3, Math.min(100, (seconds / axisMax) * 100));
        col.style.setProperty('--h', `${pct.toFixed(2)}%`);
        const value = document.createElement('span');
        value.className = 'rhythm__value';
        value.textContent = formatDuration(seconds);
        track.appendChild(value);
        const fill = document.createElement('span');
        fill.className = 'rhythm__bar';
        fill.style.height = `${pct.toFixed(2)}%`;
        track.appendChild(fill);
      } else {
        const fill = document.createElement('span');
        fill.className = 'rhythm__bar';
        fill.style.height = '0';
        track.appendChild(fill);
      }
      col.appendChild(track);

      const lastIndex = buckets.length - 1;
      const lastRegular = Math.floor((lastIndex - 4) / 5) * 5 + 4;
      const showLast = lastIndex === 0 || lastRegular < 0 || lastIndex - lastRegular >= 2;
      const showDay =
        !dense ||
        index === 0 ||
        (index === lastIndex && showLast) ||
        (index + 1) % 5 === 0 ||
        isBusiest;
      const day = document.createElement('span');
      day.className = 'rhythm__day';
      day.textContent = showDay ? bucketDayLabel(bucket, period.kind) : '';
      day.setAttribute('aria-hidden', showDay ? 'false' : 'true');
      col.appendChild(day);
      plot.appendChild(col);
    });

    chart.appendChild(yAxis);
    chart.appendChild(plot);
    els.bars.appendChild(chart);
  }

  function renderGames(period) {
    const games = Array.isArray(period.games) ? period.games : [];
    els.gameCount.textContent = String(games.length);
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
      els.posterGrid.appendChild(li);
    });
  }

  function renderManageGames(games) {
    if (!els.gameList) return;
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

      const main = document.createElement('div');
      main.className = 'game__main';
      const nameEl = document.createElement('span');
      nameEl.className = 'game__name';
      nameEl.textContent = name;
      nameEl.title = name;
      main.appendChild(nameEl);
      if (source) {
        const sourceEl = document.createElement('span');
        sourceEl.className = 'game__source';
        sourceEl.textContent = source;
        main.appendChild(sourceEl);
      }
      li.appendChild(main);

      const hours = document.createElement('span');
      hours.className = 'game__hours';
      hours.textContent = formatDuration(seconds);
      li.appendChild(hours);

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

    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('viewBox', '0 0 300 260');
    svg.setAttribute('class', 'radar-svg');
    svg.setAttribute('aria-hidden', 'true');
    svg.setAttribute('focusable', 'false');
    const cx = 150;
    const cy = 130;
    const radius = 88;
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

    els.moodChart.textContent = '';
    els.moodChart.appendChild(svg);

    els.moodLegend.textContent = '';
    values.forEach((value) => {
      const li = document.createElement('li');
      const name = document.createElement('span');
      name.textContent = value.mood.charAt(0).toUpperCase() + value.mood.slice(1);
      const number = document.createElement('strong');
      number.textContent = `${value.percent}%`;
      li.append(name, number);
      els.moodLegend.appendChild(li);
    });

    els.moodNote.textContent = period.taggedSessions > 0
      ? `From ${period.taggedSessions} tagged ${period.taggedSessions === 1 ? 'session' : 'sessions'}. Multi-tag sessions count in each mood.`
      : 'Tag a session after you play to see how it felt.';
  }

  function renderFiveStar(period) {
    const games = Array.isArray(period.fiveStarGames) ? period.fiveStarGames : [];
    els.fiveStar.textContent = '';
    if (games.length === 0) {
      const li = document.createElement('li');
      li.className = 'empty-note';
      li.textContent = `No five-star sessions in this ${period.kind === 'week' ? 'week' : period.kind === 'year' ? 'year' : 'month'} yet.`;
      els.fiveStar.appendChild(li);
      els.starsNote.textContent = 'Rate a session 5 stars in the desktop app and the game appears here.';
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
    els.starsNote.textContent = 'Games with at least one 5-star session in this period.';
  }

  function renderChange(period) {
    const current = clampSeconds(period.totalSeconds);
    const previous = clampSeconds(period.previousSeconds);
    const label = String(period.previousLabel || 'the previous period');
    if (previous === 0) {
      els.change.textContent = current > 0 ? `No play time ${label}` : `No play time ${label} to compare`;
      return;
    }
    const pct = Number(period.changePercent) || 0;
    if (pct === 0) els.change.textContent = `Same as ${label}`;
    else if (pct > 0) els.change.textContent = `Up ${pct}% on ${label}`;
    else els.change.textContent = `Down ${Math.abs(pct)}% on ${label}`;
  }

  function renderHero(period) {
    const art = safeImage(period.heroArtUrl) || safeImage(period.heroPosterUrl);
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
    els.periodLabel.textContent = period.label || '';
    els.total.textContent = formatBig(period.totalSeconds);
    els.exact.textContent = formatFull(period.totalSeconds);
    if (els.heading) {
      els.heading.setAttribute('aria-label', `Total play time: ${formatFull(period.totalSeconds)}`);
    }
    els.games.textContent = String(period.gamesPlayed || 0);
    els.finished.textContent = String(period.finished || 0);
    els.rating.textContent = period.averageRating === null || period.averageRating === undefined
      ? '—'
      : Number(period.averageRating).toFixed(1);
    els.rating.title = period.ratedCount > 0
      ? `Average of ${period.ratedCount} rated ${period.ratedCount === 1 ? 'session' : 'sessions'}`
      : 'No rated sessions in this period';
    if (els.moods) els.moods.textContent = String(period.taggedSessions || 0);
    if (els.ratingNote) {
      els.ratingNote.textContent = period.ratedCount > 0 ? 'out of 5' : 'no ratings yet';
    }
    els.mood.textContent = period.moodHeadline || '';
    renderChange(period);
    const rawName = String((data.profile && data.profile.name) || '').trim();
    const name = rawName === 'Player' ? '' : rawName;
    els.who.textContent = name ? `Played by ${name}` : 'Played on Game Hours';
  }

  function render() {
    const period = currentPeriod();
    if (!period) return;
    els.tabs.forEach((tab) => {
      const selected = tab.dataset.period === kind;
      tab.classList.toggle('is-active', selected);
      tab.setAttribute('aria-pressed', selected ? 'true' : 'false');
    });
    renderHero(period);
    if (els.truncatedNote) els.truncatedNote.hidden = !data.truncated;
    renderManageGames(Array.isArray(data.games) ? data.games : []);
    els.content.hidden = !period.hasSessions;
    els.periodEmpty.hidden = Boolean(period.hasSessions);
    if (period.hasSessions) {
      renderBars(period);
      renderGames(period);
      renderMood(period);
      renderFiveStar(period);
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
      const loaded = await load();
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

  // ---------- states and loading ----------

  function showState(state) {
    els.loading.hidden = state !== 'loading';
    els.error.hidden = state !== 'error';
    els.empty.hidden = state !== 'empty';
    els.view.hidden = state !== 'data';
    els.controls.hidden = state !== 'data';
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
        showState('empty');
        focusEl(els.emptyTitle);
        return true;
      }
      data = next;
      if (!anchor && data.recap && data.recap.anchor) anchor = data.recap.anchor;
      if (!options.keepPeriod && data.recap && data.recap.anchor) {
        // First load or a period change starts at the current date.
        anchor = data.recap.anchor;
      }
      render();
      showState('data');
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
      }
    }
  }

  async function goTo(nextAnchor, keepPeriod = false) {
    anchor = nextAnchor;
    await load({ force: true, keepPeriod: true });
  }

  els.tabs.forEach((tab, index) => {
    tab.addEventListener('click', () => {
      const chosen = tab.dataset.period;
      if (!['week', 'month', 'year'].includes(chosen) || chosen === kind) return;
      kind = chosen;
      // Switching period goes to the period that holds today, like the desktop app.
      const today = (data && data.today) || anchor;
      goTo(today, true);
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
    if (anchor) goTo(shiftDate(anchor, kind, -1), true);
  });
  els.next.addEventListener('click', () => {
    if (anchor) goTo(shiftDate(anchor, kind, 1), true);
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

  if (!('requestAnimationFrame' in window) || reduceMotion.matches) {
    document.documentElement.classList.add('reduce-motion');
  }

  load({ showLoading: true });
})();
