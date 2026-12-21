// Public leaderboard page: read only, no key needed. Fetches /api/leaderboard
// and draws the top games and top players lists. All names are set with
// textContent, never as HTML. The theme toggle works like the dashboard one.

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
      const nameEl = span('ranked__name', name);
      nameEl.title = name;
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

  load();
})();
