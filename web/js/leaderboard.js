(() => {
  'use strict';

  const THEME_KEY = 'gamehours.theme';
  const NS = 'http://www.w3.org/2000/svg';
  const reduceMotion = (() => {
    try {
      return window.matchMedia('(prefers-reduced-motion: reduce)');
    } catch (_) {
      return { matches: false };
    }
  })();
  let introPlayed = false;
  let revealObserver = null;

  const els = {
    status: document.getElementById('leaderboard-status'),
    content: document.getElementById('leaderboard-content'),
    games: document.getElementById('leaderboard-games'),
    players: document.getElementById('leaderboard-users'),
    gamesEmpty: document.getElementById('leaderboard-games-empty'),
    gamesPager: document.getElementById('leaderboard-games-pager'),
    gamesPrev: document.getElementById('leaderboard-games-prev'),
    gamesNext: document.getElementById('leaderboard-games-next'),
    gamesPages: document.getElementById('leaderboard-games-pages'),
    gamesStatus: document.getElementById('leaderboard-games-status'),
    playersEmpty: document.getElementById('leaderboard-users-empty'),
    range: document.getElementById('leaderboard-range'),
    gamesNote: document.getElementById('leaderboard-games-note'),
    usersNote: document.getElementById('leaderboard-users-note'),
    foot: document.getElementById('leaderboard-foot'),
    sharing: document.getElementById('leaderboard-sharing'),
    sharingTitle: document.getElementById('leaderboard-sharing-title'),
    sharingNote: document.getElementById('leaderboard-sharing-note'),
    sharingToggle: document.getElementById('leaderboard-sharing-toggle'),
    sharingError: document.getElementById('leaderboard-sharing-error'),
    themeToggle: document.getElementById('theme-toggle'),
    searchForm: document.getElementById('leaderboard-search'),
    searchInput: document.getElementById('leaderboard-search-input'),
    searchStatus: document.getElementById('leaderboard-search-status'),
    searchResults: document.getElementById('leaderboard-search-results'),
    profile: document.getElementById('leaderboard-profile'),
    profileName: document.getElementById('leaderboard-profile-name'),
    profileBody: document.getElementById('leaderboard-profile-body'),
    profileClose: document.getElementById('leaderboard-profile-close'),
    profileBackdrop: document.getElementById('leaderboard-profile-backdrop'),
    game: document.getElementById('leaderboard-game'),
    gameName: document.getElementById('leaderboard-game-name'),
    gameBody: document.getElementById('leaderboard-game-body'),
    gameNote: document.getElementById('leaderboard-game-note'),
    gameClose: document.getElementById('leaderboard-game-close'),
    gameBackdrop: document.getElementById('leaderboard-game-backdrop'),
    ranges: [...document.querySelectorAll('[data-range]')],
    rangesGroup: typeof document.querySelector === 'function' ? document.querySelector('.leaderboard-ranges') : null,
  };
  const RANGE_COPY = {
    week: { label: 'This week', games: 'Most played this week.', players: 'Most play time this week.' },
    month: { label: 'This month', games: 'Most played this month.', players: 'Most play time this month.' },
    all: { label: 'All time', games: 'Most played, all time.', players: 'Most play time, all time.' },
  };
  let range = (() => {
    const value = param('range');
    return Object.prototype.hasOwnProperty.call(RANGE_COPY, value) ? value : 'all';
  })();
  let sharingOptIn = null;
  let sharingBusy = false;
  let sharingSeq = 0;
  let loadFailed = false;
  let loadSeq = 0;
  let profileSeq = 0;
  let profileTrigger = null;
  let gameSeq = 0;
  let gameTrigger = null;
  const GAMES_PAGE_SIZE = 10;
  let gamesData = [];
  let gamesPage = 1;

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

  // ---------- sharing banner ----------

  const SHARING_KEY = 'gamehours.key';

  function storedKey() {
    try {
      return localStorage.getItem(SHARING_KEY) || '';
    } catch (_) {
      return '';
    }
  }

  function setSharingError(message) {
    if (!els.sharingError) return;
    els.sharingError.textContent = message || '';
    els.sharingError.hidden = !message;
  }

  function renderSharing() {
    if (!els.sharing) return;
    if (sharingOptIn === null) {
      els.sharing.hidden = true;
      setSharingError('');
      return;
    }
    const on = sharingOptIn === true;
    els.sharing.hidden = false;
    if (els.sharing.dataset) els.sharing.dataset.state = on ? 'on' : 'off';
    else els.sharing.setAttribute('data-state', on ? 'on' : 'off');
    if (els.sharingTitle) els.sharingTitle.textContent = on ? 'Your sharing is on' : 'Your sharing is off';
    if (els.sharingNote) {
      els.sharingNote.textContent = on
        ? 'You are on the leaderboard.'
        : 'Your profile is not on the leaderboard. Turn sharing on to show your name and play time.';
    }
    if (els.sharingToggle) {
      els.sharingToggle.textContent = on ? 'Turn sharing off' : 'Turn sharing on';
      els.sharingToggle.className = on ? 'recap-button' : 'recap-button recap-button--primary';
      els.sharingToggle.disabled = sharingBusy;
      els.sharingToggle.setAttribute('aria-busy', sharingBusy ? 'true' : 'false');
    }
  }

  async function loadSharing() {
    const key = storedKey();
    if (!key) {
      sharingOptIn = null;
      renderSharing();
      return;
    }
    const seq = (sharingSeq += 1);
    try {
      const res = await fetch('/api/account', {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json' },
        body: JSON.stringify({ key, action: 'get' }),
      });
      if (seq !== sharingSeq) return;
      if (!res.ok) {
        sharingOptIn = null;
        renderSharing();
        return;
      }
      const data = await res.json();
      if (seq !== sharingSeq) return;
      const account = data && data.account;
      if (!account || typeof account.leaderboardOptIn !== 'boolean') {
        sharingOptIn = null;
        renderSharing();
        return;
      }
      sharingOptIn = account.leaderboardOptIn === true;
      renderSharing();
    } catch (_) {
      if (seq !== sharingSeq) return;
      sharingOptIn = null;
      renderSharing();
    }
  }

  async function toggleSharing() {
    if (sharingBusy || sharingOptIn === null) return;
    const key = storedKey();
    if (!key) {
      sharingOptIn = null;
      renderSharing();
      return;
    }
    const previous = sharingOptIn;
    const wanted = !previous;
    sharingBusy = true;
    setSharingError('');
    renderSharing();
    try {
      const res = await fetch('/api/account', {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json' },
        body: JSON.stringify({ key, action: 'leaderboard', leaderboardOptIn: wanted }),
      });
      let body = {};
      try {
        body = await res.json();
      } catch (_) {
        body = {};
      }
      if (!res.ok || !body || !body.account || body.account.leaderboardOptIn !== wanted) {
        sharingOptIn = previous;
        if (res.status === 401) {
          setSharingError('Your sign-in has expired. Sign in again to change leaderboard sharing.');
        } else if (res.status === 429) {
          setSharingError('Too many requests. Try again in a moment.');
        } else {
          setSharingError('Could not update leaderboard sharing. Try again.');
        }
        return;
      }
      sharingOptIn = body.account.leaderboardOptIn === true;
      setSharingError('');
      load();
    } catch (_) {
      sharingOptIn = previous;
      setSharingError('Could not reach Game Hours. Check your connection and try again.');
    } finally {
      sharingBusy = false;
      renderSharing();
    }
  }

  // ---------- rendering ----------

  function clampSeconds(value) {
    return Math.max(0, Math.floor(Number(value) || 0));
  }

  function formatFull(seconds) {
    const total = clampSeconds(seconds);
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    const s = total % 60;
    if (h > 0) return `${h}h ${String(m).padStart(2, '0')}m ${String(s).padStart(2, '0')}s`;
    if (m > 0) return `${m}m ${String(s).padStart(2, '0')}s`;
    return `${s}s`;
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

  function playerHref(name) {
    return `/leaderboard?player=${encodeURIComponent(name)}`;
  }

  function formatDate(value) {
    const ms = Date.parse(value);
    if (!Number.isFinite(ms)) return '';
    const date = new Date(ms);
    try {
      return new Intl.DateTimeFormat(undefined, { year: 'numeric', month: 'short', day: 'numeric' }).format(date);
    } catch (_) {
      return date.toISOString().slice(0, 10);
    }
  }

  const HEAT_DAYS = ['Sun', 'Mon', 'Tue', 'Wed', 'Thu', 'Fri', 'Sat'];
  const HEAT_MONTHS = ['Jan', 'Feb', 'Mar', 'Apr', 'May', 'Jun', 'Jul', 'Aug', 'Sep', 'Oct', 'Nov', 'Dec'];

  // Short play time for a heatmap day: `1h 38m`, `45m`, `<1m`, `0m`.
  function heatDuration(seconds) {
    const total = clampSeconds(seconds);
    if (total === 0) return '0m';
    if (total < 60) return '<1m';
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    if (h > 0) return m > 0 ? `${h}h ${m}m` : `${h}h`;
    return `${m}m`;
  }

  // Tooltip text for one day: `Wed 24 Dec · 1h 38m`, and a plain
  // `3 Dec · 0m` on an empty day.
  function heatDayLabel(value, seconds) {
    const raw = String(value || '');
    const ms = Date.parse(`${raw}T00:00:00Z`);
    const total = clampSeconds(seconds);
    if (!Number.isFinite(ms)) return total > 0 ? `· ${heatDuration(total)}` : '· 0m';
    const date = new Date(ms);
    const day = date.getUTCDate();
    const month = HEAT_MONTHS[date.getUTCMonth()];
    if (total <= 0) return `${day} ${month} · 0m`;
    return `${HEAT_DAYS[date.getUTCDay()]} ${day} ${month} · ${heatDuration(total)}`;
  }

  function playerRow(name) {
    const row = document.createElement('a');
    row.className = 'leaderboard-player-row';
    row.setAttribute('href', playerHref(name));
    row.addEventListener('click', (event) => {
      if (event && (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey)) return;
      if (event && event.button !== undefined && event.button !== 0) return;
      if (event && typeof event.preventDefault === 'function') event.preventDefault();
      openProfile(name, row);
    });
    return row;
  }

  function renderList(listEl, rows, nameKey, { offset = 0, top: topSeconds = null, onSelect = null } = {}) {
    if (!listEl) return 0;
    listEl.textContent = '';
    const entries = Array.isArray(rows) ? rows : [];
    const firstNamed = entries.find((row) => String((row && row[nameKey]) || '').trim());
    const top = topSeconds !== null ? topSeconds : firstNamed ? Number(firstNamed.seconds) || 0 : 0;
    let rendered = 0;
    entries.forEach((row, index) => {
      const name = String(row && row[nameKey] || '').trim();
      if (!name) return;
      const seconds = clampSeconds(row.seconds);
      const li = document.createElement('li');
      li.className = 'ranked__item leaderboard-item';
      const line = div('ranked__row');
      const nameEl = span('ranked__name', name);
      const rank = Number(row.rank) || offset + index + 1;
      line.append(
        span('leaderboard-rank', String(rank)),
        nameEl,
        span('ranked__value', formatFull(seconds)),
      );
      const track = div('ranked__track');
      const fill = span('ranked__fill');
      const width = top > 0 ? Math.max(4, Math.min(100, (seconds / top) * 100)) : 0;
      fill.style.setProperty('--w', `${width.toFixed(1)}%`);
      track.appendChild(fill);
      const selectable = nameKey === 'name' && typeof onSelect === 'function';
      if (nameKey === 'username') {
        const row = playerRow(name);
        row.append(line, track);
        li.append(row);
      } else if (selectable) {
        li.classList.add('leaderboard-game-row');
        const button = document.createElement('button');
        button.setAttribute('type', 'button');
        button.className = 'leaderboard-game-button';
        button.append(line, track);
        button.addEventListener('click', () => onSelect(name, button));
        button.addEventListener('keydown', (event) => {
          const key = event && event.key;
          if (key !== 'Enter' && key !== ' ') return;
          if (typeof event.preventDefault === 'function') event.preventDefault();
          onSelect(name, button);
        });
        li.append(button);
      } else {
        li.append(line, track);
      }
      const label = `${rank}. ${name}: ${formatFull(seconds)}`;
      li.setAttribute('data-tooltip', label);
      if (selectable) {
        // The game button takes its accessible name from the visible rank,
        // name and duration spans; an aria-label that adds punctuation and
        // "Open game leaderboard" does not match the visible text.
      } else {
        li.setAttribute('aria-label', label);
      }
      if (li.style && typeof li.style.setProperty === 'function') li.style.setProperty('--i', String(rendered));
      listEl.appendChild(li);
      rendered += 1;
    });
    return rendered;
  }

  // ---------- profile ----------

  function profileRow(row) {
    const li = document.createElement('li');
    li.className = 'ranked__item leaderboard-item';
    li.setAttribute('data-tooltip', `${row.name}: ${formatFull(row.seconds)}`);
    const line = div('ranked__row');
    const url = typeof row.storeUrl === 'string' && /^https:\/\/[^\s]+$/i.test(row.storeUrl.trim())
      ? row.storeUrl.trim()
      : '';
    const nameEl = span('ranked__name', row.name);
    line.append(
      nameEl,
      span('ranked__value', formatFull(row.seconds)),
    );
    if (url) {
      const link = document.createElement('a');
      link.className = 'leaderboard-player-row';
      link.setAttribute('href', url);
      link.setAttribute('target', '_blank');
      link.setAttribute('rel', 'noopener noreferrer');
      link.setAttribute('aria-label', `Open ${row.name} store page in a new tab`);
      link.append(line);
      li.append(link);
    } else {
      li.append(line);
    }
    return li;
  }

  function heatmapCells(profile) {
    const days = new Map();
    for (const row of Array.isArray(profile && profile.playDays) ? profile.playDays : []) {
      const date = String((row && row.date) || '').trim();
      const seconds = clampSeconds(row && row.seconds);
      if (/^\d{4}-\d{2}-\d{2}$/.test(date) && seconds > 0) days.set(date, seconds);
    }
    let max = 0;
    for (const value of days.values()) max = Math.max(max, value);
    const cells = [];
    const end = Date.now();
    for (let back = 181; back >= 0; back -= 1) {
      const date = new Date(end - back * 86400000).toISOString().slice(0, 10);
      const seconds = days.get(date) || 0;
      let level = 0;
      if (seconds > 0 && max > 0) {
        const part = seconds / max;
        level = part <= 0.25 ? 1 : part <= 0.5 ? 2 : part <= 0.75 ? 3 : 4;
      }
      cells.push({ date, seconds, level });
    }
    return cells;
  }

  function renderHeatmap(profile) {
    if (window.GHTooltip && typeof window.GHTooltip.hide === 'function') window.GHTooltip.hide();
    const cells = heatmapCells(profile);
    const played = cells.filter((cell) => cell.seconds > 0).length;
    const section = div('leaderboard-profile__section');
    const title = document.createElement('h3');
    title.textContent = 'Play days';
    const wrap = div('leaderboard-heatmap__wrap');
    const grid = div('leaderboard-heatmap');
    grid.setAttribute('role', 'group');
    grid.setAttribute(
      'aria-label',
      `Play-day heatmap for the last 26 weeks: ${played} ${played === 1 ? 'day' : 'days'} with play time. Use arrow keys to move between days, or tap a day for its play time.`,
    );
    function focusCell(targetIndex) {
      const next = grid.children[targetIndex];
      if (!next) return;
      for (const child of grid.children) child.setAttribute('tabindex', child === next ? '0' : '-1');
      if (typeof next.focus === 'function') next.focus();
    }

    let focusIndex = cells.length - 1;
    cells.forEach((cell, index) => {
      if (cell.seconds > 0) focusIndex = index;
    });
    for (let index = 0; index < cells.length; index += 1) {
      const cell = cells[index];
      const text = heatDayLabel(cell.date, cell.seconds);
      const node = document.createElement('button');
      node.type = 'button';
      node.className = `leaderboard-heatmap__cell is-level-${cell.level}`;
      if (cell.seconds > 0) node.classList.add('is-played');
      node.setAttribute('tabindex', index === focusIndex ? '0' : '-1');
      node.setAttribute('aria-label', text);
      node.setAttribute('data-tooltip', text);
      node.addEventListener('keydown', (event) => {
        const key = event && event.key;
        let target = -1;
        if (key === 'ArrowRight') target = index + 7;
        else if (key === 'ArrowLeft') target = index - 7;
        else if (key === 'ArrowDown') target = index + 1;
        else if (key === 'ArrowUp') target = index - 1;
        else if (key === 'Home') target = 0;
        else if (key === 'End') target = cells.length - 1;
        if (target === -1) return;
        if (typeof event.preventDefault === 'function') event.preventDefault();
        if (target >= 0 && target < cells.length && target !== index) focusCell(target);
      });
      grid.appendChild(node);
    }
    wrap.append(grid);
    section.append(title, wrap);
    return section;
  }

  // Keep the page behind the profile dialog out of reach, so a second
  // dialog (the suggestion box) can never open on top of it.
  function setProfileBackgroundInert(inert) {
    if (!els.profile || typeof document.querySelectorAll !== 'function') return;
    const nodes = [...document.querySelectorAll('body > header, body > footer, #gh-suggest')];
    if (els.profile.parentElement) {
      for (const node of els.profile.parentElement.children || []) {
        if (node !== els.profile) nodes.push(node);
      }
    }
    els.profile.inert = false;
    for (const node of nodes) {
      if (node && node !== els.profile) node.inert = inert || Boolean(els.game && !els.game.hidden && node !== els.game);
    }
  }

  function closeProfile(restore = true) {
    if (!els.profile || els.profile.hidden) return;
    profileSeq += 1;
    if (window.GHTooltip && typeof window.GHTooltip.hide === 'function') window.GHTooltip.hide();
    els.profile.hidden = true;
    if (els.profileName) els.profileName.textContent = '';
    if (els.profileBody) els.profileBody.textContent = '';
    setProfileBackgroundInert(false);
    const target = profileTrigger;
    profileTrigger = null;
    if (restore && target && target.isConnected !== false && typeof target.focus === 'function') target.focus();
  }

  function openProfile(name, trigger) {
    profileTrigger = trigger || null;
    return loadProfile(name);
  }

  function renderProfile(data) {
    if (!els.profile) return;
    els.profile.hidden = false;
    if (els.profileName) els.profileName.textContent = '';
    if (!els.profileBody) return;
    els.profileBody.textContent = '';
    const profile = data && data.public === true ? data.profile : null;
    if (!profile) {
      const note = document.createElement('p');
      note.className = 'leaderboard-profile__private';
      note.textContent = 'This profile is private. Its stats are hidden.';
      els.profileBody.appendChild(note);
      return;
    }
    const name = String(profile.displayName || '').trim();
    if (els.profileName && name) els.profileName.textContent = name;
    const stats = document.createElement('dl');
    stats.className = 'leaderboard-profile__stats';
    const addStat = (label, value) => {
      const item = document.createElement('div');
      item.className = 'leaderboard-profile__stat';
      const dt = document.createElement('dt');
      dt.textContent = label;
      const dd = document.createElement('dd');
      dd.textContent = value;
      item.append(dt, dd);
      stats.appendChild(item);
    };
    addStat('Total play time', formatFull(profile.totalSeconds));
    addStat('Sessions', String(clampSeconds(profile.sessionCount)));
    els.profileBody.appendChild(stats);

    const topGames = Array.isArray(profile.topGames) ? profile.topGames : [];
    if (topGames.length > 0) {
      const section = div('leaderboard-profile__section');
      const title = document.createElement('h3');
      title.textContent = 'Top games';
      const list = document.createElement('ol');
      list.className = 'ranked leaderboard-profile__list';
      for (const row of topGames) {
        const gameName = String(row && row.name || '').trim();
        if (!gameName) continue;
        list.appendChild(profileRow({ name: gameName, seconds: row.seconds, storeUrl: row.storeUrl }));
      }
      section.append(title, list);
      els.profileBody.appendChild(section);
    }

    const recent = Array.isArray(profile.recentActivity) ? profile.recentActivity : [];
    if (recent.length > 0) {
      const section = div('leaderboard-profile__section');
      const title = document.createElement('h3');
      title.textContent = 'Recent activity';
      const list = document.createElement('ol');
      list.className = 'leaderboard-profile__recent';
      for (const row of recent) {
        const gameName = String(row && row.game || '').trim();
        if (!gameName) continue;
        const li = document.createElement('li');
        const date = formatDate(row && row.startedAt);
        li.append(
          span('leaderboard-profile__game', gameName),
          span('leaderboard-profile__when', date),
          span('leaderboard-profile__time', formatFull(row && row.seconds)),
        );
        list.appendChild(li);
      }
      if (list.children.length > 0) {
        section.append(title, list);
        els.profileBody.appendChild(section);
      }
    }

    els.profileBody.appendChild(renderHeatmap(profile));
  }

  async function loadProfile(rawName) {
    const name = String(rawName || '').trim();
    if (!name || !els.profile) return;
    const seq = (profileSeq += 1);
    els.profile.hidden = false;
    if (els.profileName) els.profileName.textContent = '';
    if (els.profileBody) {
      els.profileBody.textContent = '';
      const loading = document.createElement('p');
      loading.className = 'leaderboard-status leaderboard-status--loading';
      const spinner = span('loading-spinner');
      spinner.setAttribute('aria-hidden', 'true');
      loading.append(spinner, 'Loading the profile…');
      els.profileBody.appendChild(loading);
    }
    setProfileBackgroundInert(true);
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 15000);
    try {
      const res = await fetch(`/api/profile?name=${encodeURIComponent(name)}`, {
        method: 'GET',
        headers: { accept: 'application/json' },
        signal: controller.signal,
      });
      if (seq !== profileSeq) return;
      if (!res.ok) throw new Error('status');
      const data = await res.json();
      if (seq !== profileSeq) return;
      renderProfile(data);
    } catch (_) {
      if (seq !== profileSeq) return;
      if (els.profileBody) {
        els.profileBody.textContent = '';
        const failed = document.createElement('p');
        failed.className = 'leaderboard-profile__private';
        failed.textContent = 'Could not load this profile right now. Try again soon.';
        els.profileBody.appendChild(failed);
      }
    } finally {
      clearTimeout(timer);
      if (seq === profileSeq && els.profile && !els.profile.hidden) {
        if (els.profileClose && typeof els.profileClose.focus === 'function') els.profileClose.focus();
        else if (typeof els.profile.focus === 'function') els.profile.focus();
      }
    }
  }

  if (els.profileClose) {
    els.profileClose.addEventListener('click', () => closeProfile(true));
  }
  if (els.profileBackdrop) {
    els.profileBackdrop.addEventListener('click', () => closeProfile(true));
  }
  if (els.profile) {
    els.profile.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') {
        if (typeof event.preventDefault === 'function') event.preventDefault();
        closeProfile(true);
      }
    });
  }

  // ---------- game board ----------

  function setGameBackgroundInert(inert) {
    if (!els.game || typeof document.querySelectorAll !== 'function') return;
    const nodes = [...document.querySelectorAll('body > header, body > footer, #gh-suggest')];
    if (els.game.parentElement) {
      for (const node of els.game.parentElement.children || []) {
        if (node !== els.game) nodes.push(node);
      }
    }
    for (const node of nodes) {
      if (node && node !== els.game) node.inert = inert;
    }
  }

  function closeGame(restore = true) {
    if (!els.game || els.game.hidden) return;
    gameSeq += 1;
    els.game.hidden = true;
    if (els.gameName) els.gameName.textContent = '';
    if (els.gameBody) els.gameBody.textContent = '';
    setGameBackgroundInert(false);
    const target = gameTrigger;
    gameTrigger = null;
    if (restore && target && target.isConnected !== false && typeof target.focus === 'function') target.focus();
  }

  function openGameBoard(name, trigger) {
    const gameName = String(name || '').trim();
    if (!gameName || !els.game) return;
    if (els.profile && !els.profile.hidden) closeProfile(false);
    gameTrigger = trigger || null;
    loadGameBoard(gameName);
  }

  function renderGameBoard(data, fallbackName) {
    if (!els.game) return;
    els.game.hidden = false;
    const players = Array.isArray(data && data.players) ? data.players : [];
    const title = String((data && data.game) || fallbackName || '').trim();
    if (els.gameName) els.gameName.textContent = title;
    if (!els.gameBody) return;
    els.gameBody.textContent = '';
    if (players.length === 0) {
      const empty = document.createElement('p');
      empty.className = 'leaderboard-game__state';
      empty.textContent = 'No opted-in players have tracked hours on this game yet.';
      els.gameBody.appendChild(empty);
      return;
    }
    const list = document.createElement('ol');
    list.className = 'ranked leaderboard-game__list';
    players.forEach((row, index) => {
      const name = String(row && row.username || '').trim();
      const seconds = clampSeconds(row && row.seconds);
      if (!name || seconds <= 0) return;
      const rank = Math.max(1, Math.trunc(Number(row && row.rank)) || index + 1);
      const li = document.createElement('li');
      li.className = 'ranked__item leaderboard-item';
      const line = div('ranked__row');
      line.append(
        span('leaderboard-rank', String(rank)),
        span('ranked__name', name),
        span('ranked__value', formatFull(seconds)),
      );
      const player = playerRow(name);
      player.append(line);
      li.append(player);
      li.setAttribute('data-tooltip', `${rank}. ${name}: ${formatFull(seconds)}`);
      li.setAttribute('aria-label', `${rank}. ${name}: ${formatFull(seconds)}`);
      list.appendChild(li);
    });
    if (list.children.length > 0) {
      els.gameBody.appendChild(list);
    } else {
      const empty = document.createElement('p');
      empty.className = 'leaderboard-game__state';
      empty.textContent = 'No opted-in players have tracked hours on this game yet.';
      els.gameBody.appendChild(empty);
    }
  }

  async function loadGameBoard(rawName) {
    const name = String(rawName || '').trim();
    if (!name || !els.game) return;
    const seq = (gameSeq += 1);
    els.game.hidden = false;
    if (els.gameName) els.gameName.textContent = name;
    if (els.gameBody) {
      els.gameBody.textContent = '';
      const loading = document.createElement('p');
      loading.className = 'leaderboard-status leaderboard-status--loading';
      const spinner = span('loading-spinner');
      spinner.setAttribute('aria-hidden', 'true');
      loading.append(spinner, 'Loading the game leaderboard…');
      els.gameBody.appendChild(loading);
    }
    setGameBackgroundInert(true);
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 15000);
    try {
      const res = await fetch(`/api/game?name=${encodeURIComponent(name)}`, {
        method: 'GET',
        headers: { accept: 'application/json' },
        signal: controller.signal,
      });
      if (seq !== gameSeq) return;
      if (!res.ok) throw new Error('status');
      const data = await res.json();
      if (seq !== gameSeq) return;
      if (!data || data.ok !== true) throw new Error('shape');
      renderGameBoard(data, name);
    } catch (_) {
      if (seq !== gameSeq) return;
      if (els.gameBody) {
        els.gameBody.textContent = '';
        const failed = document.createElement('p');
        failed.className = 'leaderboard-game__state';
        failed.textContent = 'Could not load this game leaderboard right now. Try again soon.';
        els.gameBody.appendChild(failed);
      }
    } finally {
      clearTimeout(timer);
      if (seq === gameSeq && els.game && !els.game.hidden) {
        if (els.gameClose && typeof els.gameClose.focus === 'function') els.gameClose.focus();
        else if (typeof els.game.focus === 'function') els.game.focus();
      }
    }
  }

  if (els.gameClose) {
    els.gameClose.addEventListener('click', () => closeGame(true));
  }
  if (els.gameBackdrop) {
    els.gameBackdrop.addEventListener('click', () => closeGame(true));
  }
  if (els.game) {
    els.game.addEventListener('keydown', (event) => {
      if (event.key === 'Escape') {
        if (typeof event.preventDefault === 'function') event.preventDefault();
        closeGame(true);
      }
    });
  }

  // ---------- search ----------

  let searchSeq = 0;
  let searchTimer = null;

  function clearSearch() {
    searchSeq += 1;
    if (els.searchResults) {
      els.searchResults.textContent = '';
      els.searchResults.hidden = true;
    }
    if (els.searchStatus) els.searchStatus.textContent = '';
  }

  function renderSearch(data, query) {
    const matches = Array.isArray(data && data.matches) ? data.matches : [];
    const term = String(query || '').trim();
    if (els.searchResults) {
      els.searchResults.textContent = '';
      els.searchResults.hidden = false;
    }
    if (els.searchStatus) {
      els.searchStatus.textContent = matches.length > 0
        ? `${matches.length} ${matches.length === 1 ? 'player' : 'players'} found.`
        : '';
    }
    if (!els.searchResults) return;
    if (matches.length === 0) {
      const empty = document.createElement('li');
      empty.className = 'leaderboard-search__empty';
      empty.setAttribute('role', 'status');
      empty.setAttribute('aria-live', 'polite');
      empty.textContent = `No player found for “${term}”.`;
      els.searchResults.appendChild(empty);
      return;
    }
    matches.forEach((row, index) => {
      const name = String(row && row.username || '').trim();
      if (!name) return;
      const li = document.createElement('li');
      li.className = 'ranked__item leaderboard-item';
      const line = div('ranked__row');
      line.append(
        span('leaderboard-rank', String(Number(row.rank) || index + 1)),
        span('ranked__name', name),
        span('ranked__value', formatFull(row.seconds)),
      );
      const player = playerRow(name);
      player.append(line);
      li.append(player);
      li.setAttribute('data-tooltip', `${Number(row.rank) || index + 1}. ${name}: ${formatFull(row.seconds)}`);
      els.searchResults.appendChild(li);
    });
  }

  async function runSearch() {
    const query = String(els.searchInput && els.searchInput.value || '').trim();
    if (!query) {
      clearSearch();
      syncUrl();
      return;
    }
    syncUrl();
    searchSeq += 1;
    const seq = searchSeq;
    if (els.searchStatus) els.searchStatus.textContent = 'Searching players…';
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 15000);
    try {
      const res = await fetch(`/api/leaderboard?q=${encodeURIComponent(query)}`, {
        method: 'GET',
        headers: { accept: 'application/json' },
        signal: controller.signal,
      });
      if (seq !== searchSeq) return;
      if (!res.ok) throw new Error('status');
      renderSearch(await res.json(), query);
    } catch (_) {
      if (seq !== searchSeq) return;
      if (els.searchResults) {
        els.searchResults.textContent = '';
        els.searchResults.hidden = true;
      }
      if (els.searchStatus) els.searchStatus.textContent = 'Could not search players right now. Try again soon.';
    } finally {
      clearTimeout(timer);
    }
  }

  function param(name) {
    const search = (window.location && window.location.search) || '';
    const match = search.match(new RegExp(`[?&]${name}=([^&]*)`));
    if (!match) return '';
    try { return decodeURIComponent(match[1].replace(/\+/g, ' ')).trim(); } catch (_) { return match[1].trim(); }
  }

  function syncUrl() {
    try {
      const loc = window.location, hist = window.history;
      if (!loc || !hist || !hist.replaceState || typeof loc.pathname !== 'string' || typeof loc.search !== 'string') return;
      const params = new URLSearchParams(loc.search);
      if (range === 'all') params.delete('range'); else params.set('range', range);
      const q = els.searchInput ? String(els.searchInput.value || '').trim() : '';
      if (q) params.set('q', q); else params.delete('q');
      const query = params.toString();
      hist.replaceState(hist.state, '', loc.pathname + (query ? '?' + query : '') + (loc.hash || ''));
    } catch (_) {}
  }

  function revealPanels() {
    if (reduceMotion.matches || !('IntersectionObserver' in window)) return;
    if (!els.content || typeof els.content.querySelectorAll !== 'function') return;
    const panels = [...els.content.querySelectorAll('[data-reveal]')];
    if (!panels.length) return;
    if (!revealObserver) {
      revealObserver = new IntersectionObserver((entries) => {
        for (const entry of entries) {
          if (!entry.isIntersecting) continue;
          entry.target.classList.add('is-in');
          revealObserver.unobserve(entry.target);
        }
      }, { rootMargin: '0px 0px -8% 0px' });
    }
    for (const panel of panels) {
      if (panel.classList.contains('reveal')) continue;
      panel.classList.add('reveal');
      revealObserver.observe(panel);
    }
  }

  function playIntro() {
    if (introPlayed || !els.content || !els.content.classList) return;
    if (reduceMotion.matches) return;
    introPlayed = true;
    els.content.classList.add('recap-intro');
    const setTimer = typeof window.setTimeout === 'function'
      ? window.setTimeout.bind(window)
      : (typeof setTimeout === 'function' ? setTimeout : null);
    if (setTimer) setTimer(() => els.content.classList.remove('recap-intro'), 900);
  }

  function namedRows(rows, nameKey) {
    return (Array.isArray(rows) ? rows : []).filter((row) => String((row && row[nameKey]) || '').trim());
  }

  function renderPager(total, page, totalPages) {
    if (!els.gamesPager) return;
    if (totalPages <= 1) {
      els.gamesPager.hidden = true;
      if (els.gamesPages) els.gamesPages.textContent = '';
      return;
    }
    els.gamesPager.hidden = false;
    if (els.gamesPrev) els.gamesPrev.disabled = page <= 1;
    if (els.gamesNext) els.gamesNext.disabled = page >= totalPages;
    if (els.gamesPages) {
      els.gamesPages.textContent = '';
      for (let number = 1; number <= totalPages; number += 1) {
        const button = document.createElement('button');
        button.type = 'button';
        button.className = 'leaderboard-pager__page';
        button.textContent = String(number);
        button.setAttribute('aria-label', `Top games page ${number}`);
        if (number === page) button.setAttribute('aria-current', 'page');
        button.addEventListener('click', () => {
          if (gamesPage === number) return;
          gamesPage = number;
          renderGames();
        });
        const item = document.createElement('li');
        item.appendChild(button);
        els.gamesPages.appendChild(item);
      }
    }
    if (els.gamesStatus) {
      const from = (page - 1) * GAMES_PAGE_SIZE + 1;
      const to = Math.min(total, page * GAMES_PAGE_SIZE);
      els.gamesStatus.textContent = `${from}\u2013${to} of ${total} games`;
    }
  }

  function renderGames() {
    const entries = namedRows(gamesData, 'name');
    const total = entries.length;
    const totalPages = Math.max(1, Math.ceil(total / GAMES_PAGE_SIZE));
    gamesPage = Math.min(Math.max(1, gamesPage), totalPages);
    const offset = (gamesPage - 1) * GAMES_PAGE_SIZE;
    const top = total > 0 ? clampSeconds(entries[0].seconds) : 0;
    renderList(els.games, entries.slice(offset, offset + GAMES_PAGE_SIZE), 'name', {
      offset,
      top,
      onSelect: openGameBoard,
    });
    renderPager(total, gamesPage, totalPages);
    return total;
  }

  function setRangeCopy(next, labelOverride) {
    const copy = RANGE_COPY[next] || RANGE_COPY.all;
    if (els.range) {
      els.range.textContent = `${labelOverride || copy.label} play time across Game Hours players. Only players who turned it on appear here.`;
    }
    if (els.gamesNote) els.gamesNote.textContent = copy.games;
    if (els.usersNote) els.usersNote.textContent = copy.players;
  }

  function render(data) {
    const games = Array.isArray(data && data.games) ? data.games : [];
    const players = Array.isArray(data && data.players) ? data.players : [];
    const nextRange = data && Object.prototype.hasOwnProperty.call(RANGE_COPY, data.range) ? data.range : range;
    setRangeCopy(nextRange, String((data && data.rangeLabel) || '').trim());
    gamesData = games;
    gamesPage = 1;
    const gameCount = renderGames();
    const playerCount = renderList(els.players, players, 'username');
    if (els.gamesEmpty) els.gamesEmpty.hidden = gameCount > 0;
    if (els.playersEmpty) els.playersEmpty.hidden = playerCount > 0;
    revealPanels();
    playIntro();
    if (els.content) els.content.hidden = false;
    if (els.foot) els.foot.hidden = false;
    if (els.status) {
      els.status.hidden = true;
      els.status.textContent = '';
    }
  }

  function showError() {
    loadFailed = true;
    if (els.content) els.content.hidden = true;
    if (els.foot) els.foot.hidden = false;
    if (els.status) {
      els.status.hidden = false;
      els.status.textContent = 'Could not load the leaderboard right now. Try again soon.';
    }
  }

  async function load() {
    const seq = (loadSeq += 1);
    loadFailed = false;
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 15000);
    try {
      const res = range === 'all'
        ? await fetch('/api/leaderboard', {
          method: 'GET',
          headers: { accept: 'application/json' },
          signal: controller.signal,
        })
        : await fetch(`/api/leaderboard?period=${encodeURIComponent(range)}`, {
          method: 'GET',
          headers: { accept: 'application/json' },
          signal: controller.signal,
        });
      if (seq !== loadSeq) return;
      if (!res.ok) {
        showError();
        return;
      }
      const data = await res.json();
      if (seq !== loadSeq) return;
      render(data);
    } catch (_) {
      if (seq !== loadSeq) return;
      showError();
    } finally {
      clearTimeout(timer);
    }
  }

  function setRangeButtons(next) {
    for (const item of els.ranges) {
      const active = String((item.dataset && item.dataset.range) || '') === next;
      item.classList.toggle('is-active', active);
      item.setAttribute('aria-pressed', active ? 'true' : 'false');
      item.setAttribute('tabindex', active ? '0' : '-1');
    }
    if (els.rangesGroup) {
      if (els.rangesGroup.dataset) els.rangesGroup.dataset.active = next;
      else els.rangesGroup.setAttribute('data-active', next);
    }
  }

  function selectRange(next) {
    if (!Object.prototype.hasOwnProperty.call(RANGE_COPY, next)) return;
    if (next === range && !loadFailed) return;
    range = next;
    gamesPage = 1;
    setRangeButtons(range);
    setRangeCopy(range);
    syncUrl();
    load();
  }

  setRangeButtons(range);
  els.ranges.forEach((button, index) => {
    if (!button || typeof button.addEventListener !== 'function') return;
    button.addEventListener('click', () => {
      selectRange(String((button.dataset && button.dataset.range) || 'all'));
    });
    button.addEventListener('keydown', (event) => {
      const key = event && event.key;
      if (!['ArrowRight', 'ArrowLeft', 'Home', 'End'].includes(key)) return;
      if (typeof event.preventDefault === 'function') event.preventDefault();
      const count = els.ranges.length;
      if (!count) return;
      let target = index;
      if (key === 'ArrowRight') target = (index + 1) % count;
      else if (key === 'ArrowLeft') target = (index - 1 + count) % count;
      else if (key === 'Home') target = 0;
      else if (key === 'End') target = count - 1;
      const nextButton = els.ranges[target];
      if (!nextButton) return;
      if (typeof nextButton.focus === 'function') nextButton.focus();
      if (typeof nextButton.click === 'function') nextButton.click();
    });
  });

  if (els.gamesPrev) {
    els.gamesPrev.addEventListener('click', () => {
      if (gamesPage <= 1) return;
      gamesPage -= 1;
      renderGames();
    });
  }
  if (els.gamesNext) {
    els.gamesNext.addEventListener('click', () => {
      const totalPages = Math.max(1, Math.ceil(namedRows(gamesData, 'name').length / GAMES_PAGE_SIZE));
      if (gamesPage >= totalPages) return;
      gamesPage += 1;
      renderGames();
    });
  }

  if (els.searchForm) {
    els.searchForm.addEventListener('submit', (event) => {
      if (event && event.preventDefault) event.preventDefault();
      if (searchTimer) clearTimeout(searchTimer);
      runSearch();
    });
  }
  if (els.searchInput) {
    els.searchInput.addEventListener('input', () => {
      if (searchTimer) clearTimeout(searchTimer);
      const query = String(els.searchInput.value || '').trim();
      if (!query) {
        clearSearch();
        syncUrl();
        return;
      }
      searchTimer = setTimeout(runSearch, 300);
    });
  }

  if (els.sharingToggle) {
    els.sharingToggle.addEventListener('click', toggleSharing);
  }
  load();
  loadSharing();
  const initial = param('player');
  if (initial) openProfile(initial, null);
  const initialQuery = param('q');
  if (initialQuery && els.searchInput) {
    els.searchInput.value = initialQuery;
    runSearch();
  }
})();
