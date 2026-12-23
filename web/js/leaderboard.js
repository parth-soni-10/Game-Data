// Public leaderboard page: read only, no key needed. Fetches /api/leaderboard
// and draws the top games and top players lists. The search box finds public
// players by name. /leaderboard?player=<name> shows that player's public
// profile, or a short privacy notice when the profile is private. All names
// are set with textContent, never as HTML. The theme toggle works like the
// dashboard one.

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
    playersEmpty: document.getElementById('leaderboard-users-empty'),
    range: document.getElementById('leaderboard-range'),
    foot: document.getElementById('leaderboard-foot'),
    themeToggle: document.getElementById('theme-toggle'),
    searchForm: document.getElementById('leaderboard-search'),
    searchInput: document.getElementById('leaderboard-search-input'),
    searchStatus: document.getElementById('leaderboard-search-status'),
    searchResults: document.getElementById('leaderboard-search-results'),
    profile: document.getElementById('leaderboard-profile'),
    profileName: document.getElementById('leaderboard-profile-name'),
    profileBody: document.getElementById('leaderboard-profile-body'),
  };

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
        meta.setAttribute('content', next === 'dark' ? '#0d1117' : '#f1f1ee');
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

  function renderList(listEl, rows, nameKey) {
    if (!listEl) return 0;
    listEl.textContent = '';
    const entries = Array.isArray(rows) ? rows : [];
    const firstNamed = entries.find((row) => String((row && row[nameKey]) || '').trim());
    const top = firstNamed ? Number(firstNamed.seconds) || 0 : 0;
    let rendered = 0;
    entries.forEach((row, index) => {
      const name = String(row && row[nameKey] || '').trim();
      if (!name) return;
      const seconds = clampSeconds(row.seconds);
      const li = document.createElement('li');
      li.className = 'ranked__item leaderboard-item';
      const line = div('ranked__row');
      const nameEl = nameKey === 'username'
        ? document.createElement('a')
        : span('ranked__name', name);
      if (nameKey === 'username') {
        nameEl.className = 'ranked__name leaderboard-player-link';
        nameEl.textContent = name;
        nameEl.setAttribute('href', playerHref(name));
      } else {
        nameEl.title = name;
      }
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
      li.append(line, track);
      li.setAttribute('aria-label', `${index + 1}. ${name}: ${formatFull(seconds)}`);
      listEl.appendChild(li);
      rendered += 1;
    });
    return rendered;
  }

  // ---------- profile ----------

  function profileRow(row) {
    const li = document.createElement('li');
    li.className = 'ranked__item leaderboard-item';
    const line = div('ranked__row');
    line.append(
      span('ranked__name', row.name),
      span('ranked__value', formatFull(row.seconds)),
    );
    li.append(line);
    return li;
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
        list.appendChild(profileRow({ name: gameName, seconds: row.seconds }));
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
  }

  async function loadProfile(rawName) {
    const name = String(rawName || '').trim();
    if (!name || !els.profile) return;
    els.profile.hidden = false;
    if (els.profileName) els.profileName.textContent = '';
    if (els.profileBody) {
      els.profileBody.textContent = '';
      const loading = document.createElement('p');
      loading.className = 'leaderboard-status';
      loading.textContent = 'Loading the profile…';
      els.profileBody.appendChild(loading);
    }
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 15000);
    try {
      const res = await fetch(`/api/profile?name=${encodeURIComponent(name)}`, {
        method: 'GET',
        headers: { accept: 'application/json' },
        signal: controller.signal,
      });
      if (!res.ok) throw new Error('status');
      renderProfile(await res.json());
    } catch (_) {
      if (els.profileBody) {
        els.profileBody.textContent = '';
        const failed = document.createElement('p');
        failed.className = 'leaderboard-profile__private';
        failed.textContent = 'Could not load this profile right now. Try again soon.';
        els.profileBody.appendChild(failed);
      }
    } finally {
      clearTimeout(timer);
    }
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

  function renderSearch(data) {
    const matches = Array.isArray(data && data.matches) ? data.matches : [];
    if (els.searchResults) {
      els.searchResults.textContent = '';
      els.searchResults.hidden = matches.length === 0;
    }
    if (els.searchStatus) {
      els.searchStatus.textContent = matches.length > 0
        ? `${matches.length} ${matches.length === 1 ? 'player' : 'players'} found.`
        : 'No public players match that name.';
    }
    if (!els.searchResults) return;
    matches.forEach((row, index) => {
      const name = String(row && row.username || '').trim();
      if (!name) return;
      const li = document.createElement('li');
      li.className = 'ranked__item leaderboard-item';
      const line = div('ranked__row');
      const link = document.createElement('a');
      link.className = 'ranked__name leaderboard-player-link';
      link.textContent = name;
      link.setAttribute('href', playerHref(name));
      line.append(
        span('leaderboard-rank', String(Number(row.rank) || index + 1)),
        link,
        span('ranked__value', formatFull(row.seconds)),
      );
      li.append(line);
      els.searchResults.appendChild(li);
    });
  }

  async function runSearch() {
    const query = String(els.searchInput && els.searchInput.value || '').trim();
    if (!query) {
      clearSearch();
      return;
    }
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
      renderSearch(await res.json());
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

  function initialPlayer() {
    const search = window.location && typeof window.location.search === 'string'
      ? window.location.search
      : '';
    const match = search.match(/[?&]player=([^&]*)/);
    if (!match) return '';
    try {
      return decodeURIComponent(match[1].replace(/\+/g, ' ')).trim();
    } catch (_) {
      return match[1].trim();
    }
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

  function render(data) {
    const games = Array.isArray(data && data.games) ? data.games : [];
    const players = Array.isArray(data && data.players) ? data.players : [];
    if (els.range) {
      const label = String((data && data.rangeLabel) || 'All time');
      els.range.textContent = `${label} play time across Game Hours players. Only players who turned it on appear here.`;
    }
    const gameCount = renderList(els.games, games, 'name');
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
    if (els.content) els.content.hidden = true;
    if (els.foot) els.foot.hidden = false;
    if (els.status) {
      els.status.hidden = false;
      els.status.textContent = 'Could not load the leaderboard right now. Try again soon.';
    }
  }

  async function load() {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 15000);
    try {
      const res = await fetch('/api/leaderboard', {
        method: 'GET',
        headers: { accept: 'application/json' },
        signal: controller.signal,
      });
      if (!res.ok) {
        showError();
        return;
      }
      const data = await res.json();
      render(data);
    } catch (_) {
      showError();
    } finally {
      clearTimeout(timer);
    }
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
        return;
      }
      searchTimer = setTimeout(runSearch, 300);
    });
  }

  load();
  const initial = initialPlayer();
  if (initial) loadProfile(initial);
})();
