// Dashboard: reads the key from localStorage, asks /api/summary for the
// numbers and draws four states: loading, error, empty and data. Each game row
// can mark an app as not a game (POST /api/app-rule) or delete it behind one
// confirm. Game names and profile names are set with textContent, never HTML.

import { weekExportName, weekExportText } from './week-export.js';

(() => {
  'use strict';

  const STORAGE_KEY = 'gamehours.key';
  const TIMEOUT_MS = 12000;
  const NS = 'http://www.w3.org/2000/svg';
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
    data: document.getElementById('view-data'),
    who: document.getElementById('profile-name'),
    week: document.getElementById('stat-week'),
    weekNote: document.getElementById('stat-week-note'),
    total: document.getElementById('stat-total'),
    truncatedNote: document.getElementById('truncated-note'),
    bars: document.getElementById('bars'),
    games: document.getElementById('games'),
    gamesTitle: document.getElementById('games-title'),
    signOut: document.getElementById('sign-out'),
    exportWeek: document.getElementById('export-week'),
    actionNote: document.getElementById('action-note'),
  };
  const retryLabel = els.retry.querySelector('.btn__text');

  function focusEl(el) {
    if (el && typeof el.focus === 'function') el.focus();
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

  els.signOut.addEventListener('click', () => {
    clearKey();
    location.assign('/login');
  });

  // ---------- formatting ----------

  function splitMinutes(seconds) {
    const totalMinutes = Math.round(Math.max(0, Number(seconds) || 0) / 60);
    return { h: Math.floor(totalMinutes / 60), m: totalMinutes % 60 };
  }

  function formatDuration(seconds) {
    const { h, m } = splitMinutes(seconds);
    if (h === 0) return `${m}m`;
    if (m === 0) return `${h}h`;
    return `${h}h ${m}m`;
  }

  function formatCompact(seconds) {
    const { h, m } = splitMinutes(seconds);
    if (h === 0) return `${m}m`;
    if (m === 0) return `${h}h`;
    return `${h}h${String(m).padStart(2, '0')}`;
  }

  function formatLong(seconds) {
    const { h, m } = splitMinutes(seconds);
    const parts = [];
    if (h > 0) parts.push(`${h} ${h === 1 ? 'hour' : 'hours'}`);
    if (m > 0 || h === 0) parts.push(`${m} ${m === 1 ? 'minute' : 'minutes'}`);
    return parts.join(' ');
  }

  // Count a duration up to its value. Reduced motion prints it at once.
  let weekFrame = 0;
  let totalFrame = 0;
  function showDuration(el, seconds, frameId) {
    cancelAnimationFrame(frameId === 'week' ? weekFrame : totalFrame);
    const finalText = formatDuration(seconds);
    const sr = document.getElementById(`${el.id}-sr`);
    if (sr) sr.textContent = finalText;
    if (reduceMotion.matches || !('requestAnimationFrame' in window)) {
      el.textContent = finalText;
      return;
    }
    const value = Math.max(0, Number(seconds) || 0);
    const start = performance.now();
    const duration = 750;
    const step = (now) => {
      const t = Math.min(1, (now - start) / duration);
      const eased = 1 - Math.pow(1 - t, 3);
      el.textContent = t < 1 ? formatDuration(value * eased) : finalText;
      if (t < 1) {
        const next = requestAnimationFrame(step);
        if (frameId === 'week') weekFrame = next;
        else totalFrame = next;
      }
    };
    const first = requestAnimationFrame(step);
    if (frameId === 'week') weekFrame = first;
    else totalFrame = first;
  }

  const fullDate = new Intl.DateTimeFormat(undefined, { day: 'numeric', month: 'short', year: 'numeric' });
  const longDay = new Intl.DateTimeFormat(undefined, { weekday: 'long', day: 'numeric', month: 'long' });
  const narrowDay = new Intl.DateTimeFormat(undefined, { weekday: 'narrow' });

  function parseDay(iso) {
    const parts = String(iso || '').split('-').map(Number);
    return new Date(parts[0] || 1970, (parts[1] || 1) - 1, parts[2] || 1);
  }

  // ---------- drawing ----------

  function renderBars(days, today) {
    els.bars.textContent = '';
    const list = Array.isArray(days) ? days : [];
    const peak = Math.max(0, ...list.map((d) => Number(d.seconds) || 0));
    const max = Math.max(1, peak);

    list.forEach((day, i) => {
      const seconds = Number(day.seconds) || 0;
      const date = parseDay(day.date);
      const li = document.createElement('li');
      li.className = 'bar';
      if (seconds === 0) li.classList.add('bar--zero');
      if (day.date === today) li.classList.add('bar--today');
      else if (peak > 0 && seconds === peak) li.classList.add('bar--peak');

      const spoken = document.createElement('span');
      spoken.className = 'sr-only';
      spoken.textContent = `${longDay.format(date)}: ${formatLong(seconds)}`;
      li.appendChild(spoken);

      const value = document.createElement('span');
      value.className = 'bar__value';
      value.setAttribute('aria-hidden', 'true');
      value.textContent = seconds > 0 ? formatCompact(seconds) : '';
      li.appendChild(value);

      const track = document.createElement('span');
      track.className = 'bar__track';
      track.setAttribute('aria-hidden', 'true');
      const fill = document.createElement('span');
      fill.className = 'bar__fill';
      fill.style.height = seconds > 0 ? `${Math.max(4, (seconds / max) * 100)}%` : '2px';
      fill.style.setProperty('--i', String(i));
      track.appendChild(fill);
      li.appendChild(track);

      const label = document.createElement('span');
      label.className = 'bar__day';
      label.setAttribute('aria-hidden', 'true');
      label.textContent = narrowDay.format(date);
      li.appendChild(label);

      els.bars.appendChild(li);
    });
  }

  function sparkline(values, index) {
    const nums = Array.isArray(values) ? values : [];
    const points = nums.map((v, i) => {
      const max = Math.max(1, ...nums.map((n) => Number(n) || 0));
      const x = i * (84 / Math.max(1, nums.length - 1));
      const y = 25 - ((Number(v) || 0) / max) * 21;
      return [x, y];
    });

    const svg = document.createElementNS(NS, 'svg');
    svg.setAttribute('class', 'game__spark');
    svg.setAttribute('viewBox', '0 0 84 28');
    svg.setAttribute('width', '84');
    svg.setAttribute('height', '28');
    svg.setAttribute('aria-hidden', 'true');
    svg.setAttribute('focusable', 'false');

    const line = document.createElementNS(NS, 'polyline');
    line.setAttribute('points', points.map((p) => `${p[0].toFixed(1)},${p[1].toFixed(1)}`).join(' '));
    line.setAttribute('fill', 'none');
    line.setAttribute('stroke', 'currentColor');
    line.setAttribute('stroke-width', '1.75');
    line.setAttribute('stroke-linecap', 'round');
    line.setAttribute('stroke-linejoin', 'round');
    line.setAttribute('pathLength', '1');
    line.setAttribute('class', 'spark-line');
    line.style.setProperty('--i', String(index));
    svg.appendChild(line);

    if (points.length) {
      const last = points[points.length - 1];
      const dot = document.createElementNS(NS, 'circle');
      dot.setAttribute('cx', last[0].toFixed(1));
      dot.setAttribute('cy', last[1].toFixed(1));
      dot.setAttribute('r', '2.4');
      dot.setAttribute('fill', 'currentColor');
      dot.setAttribute('class', 'spark-dot');
      dot.style.setProperty('--i', String(index));
      svg.appendChild(dot);
    }
    return svg;
  }

  function renderGames(games) {
    els.games.textContent = '';
    for (let index = 0; index < games.length; index += 1) {
      const game = games[index];
      const name = String(game.name || 'Unnamed game');
      const source = String(game.source || '');
      const seconds = Number(game.seconds) || 0;
      const week = (Array.isArray(game.days) ? game.days : []).reduce((a, b) => a + (Number(b) || 0), 0);

      const li = document.createElement('li');
      li.className = 'game';
      li.style.setProperty('--i', String(index));

      const main = document.createElement('div');
      main.className = 'game__main';
      main.setAttribute('aria-hidden', 'true');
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

      li.appendChild(sparkline(game.days, index));

      const hours = document.createElement('span');
      hours.className = 'game__hours';
      hours.setAttribute('aria-hidden', 'true');
      hours.textContent = formatDuration(seconds);
      li.appendChild(hours);

      const spoken = document.createElement('span');
      spoken.className = 'sr-only';
      spoken.id = `game-summary-${index}`;
      spoken.textContent = `${name}${source ? `, ${source}` : ''}: ${formatLong(seconds)} in total, ${formatLong(week)} in the last 7 days.`;
      li.appendChild(spoken);

      const actions = document.createElement('div');
      actions.className = 'game__actions';
      const ignoreButton = document.createElement('button');
      ignoreButton.type = 'button';
      ignoreButton.className = 'game__action';
      ignoreButton.textContent = 'This is not a game';
      ignoreButton.setAttribute('aria-describedby', spoken.id);
      ignoreButton.addEventListener('click', () => {
        const ok = window.confirm(
          `Hide ${name} on your dashboard and desktop app? You can undo this in the desktop app under Settings.`,
        );
        if (!ok) return;
        sendRule('ignore', game, ignoreButton);
      });
      actions.appendChild(ignoreButton);
      const deleteButton = document.createElement('button');
      deleteButton.type = 'button';
      deleteButton.className = 'game__action game__action--danger';
      deleteButton.textContent = 'Delete from library';
      deleteButton.setAttribute('aria-describedby', spoken.id);
      deleteButton.addEventListener('click', () => {
        const ok = window.confirm(
          `Delete ${name} from your web profile now? The desktop app keeps its local copy and can upload it again at the next launch. Use Delete from library in the desktop app to remove both.`,
        );
        if (!ok) return;
        sendRule('delete', game, deleteButton);
      });
      actions.appendChild(deleteButton);
      li.appendChild(actions);

      els.games.appendChild(li);
    }
  }

  let lastData = null;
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
      if (loaded && !els.data.hidden) {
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
      }
    } finally {
      actionBusy = false;
      if (button && button.isConnected) button.disabled = false;
    }
  }

  function render(data) {
    lastData = data;
    const rawName = String((data.profile && data.profile.name) || '').trim();
    const name = rawName === 'Player' ? '' : rawName;
    els.who.textContent = name ? `Signed in as ${name}` : 'Signed in';
    showDuration(els.week, data.weekSeconds, 'week');
    showDuration(els.total, data.totalSeconds, 'total');
    els.weekNote.textContent = `From Monday, ${fullDate.format(parseDay(data.weekStart))}`;
    els.truncatedNote.hidden = !data.truncated;
    renderBars(data.days, data.today);
    renderGames(Array.isArray(data.games) ? data.games : []);
  }

  // ---------- states ----------

  let retryMode = 'retry';
  let busy = false;

  function showState(state) {
    els.loading.hidden = state !== 'loading';
    els.error.hidden = state !== 'error';
    els.empty.hidden = state !== 'empty';
    els.data.hidden = state !== 'data';
  }

  function showError(title, text, mode) {
    retryMode = mode || 'retry';
    els.errorTitle.textContent = title;
    els.errorText.textContent = text;
    retryLabel.textContent = retryMode === 'login' ? 'Sign in again' : 'Try again';
    showState('error');
    focusEl(els.errorTitle);
  }

  async function load() {
    if (busy) return false;
    const key = getKey();
    if (!key) {
      location.replace('/login');
      return false;
    }

    busy = true;
    els.retry.disabled = true;
    els.again.disabled = true;
    showState('loading');

    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), TIMEOUT_MS);
    try {
      const res = await fetch('/api/summary', {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json' },
        body: JSON.stringify({
          key,
          tzOffset: new Date().getTimezoneOffset(),
          timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone || '',
        }),
        signal: controller.signal,
      });

      if (res.status === 401) {
        clearKey();
        showError('That key did not work.', 'The key in this browser is no longer valid. Sign in again.', 'login');
        return false;
      }
      if (!res.ok) throw new Error(`status ${res.status}`);

      const data = await res.json();
      const total = Number(data && data.totalSeconds) || 0;
      if (!(total > 0)) {
        showState('empty');
        focusEl(els.emptyTitle);
        return true;
      }
      render(data);
      showState('data');
      return true;
    } catch (_) {
      showError('Could not load your hours.', 'Check your connection, then try again.', 'retry');
      return false;
    } finally {
      clearTimeout(timer);
      busy = false;
      els.retry.disabled = false;
      els.again.disabled = false;
    }
  }

  els.retry.addEventListener('click', () => {
    if (retryMode === 'login') {
      location.assign('/login');
      return;
    }
    load();
  });
  els.again.addEventListener('click', load);

  els.exportWeek.addEventListener('click', () => {
    if (!lastData) return;
    const blob = new Blob([weekExportText(lastData)], { type: 'application/json' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = weekExportName(lastData);
    document.body.appendChild(link);
    link.click();
    link.remove();
    setTimeout(() => URL.revokeObjectURL(url), 1000);
  });

  load();
})();
