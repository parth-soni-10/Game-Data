// Shared public profile popup for pages that show public usernames outside
// /leaderboard. It uses the same markup, loading state, private-profile notice,
// close controls and focus return as the leaderboard profile popup.
(() => {
  'use strict';

  const els = {
    profile: document.getElementById('leaderboard-profile'),
    profileName: document.getElementById('leaderboard-profile-name'),
    profileBody: document.getElementById('leaderboard-profile-body'),
    profileClose: document.getElementById('leaderboard-profile-close'),
    profileBackdrop: document.getElementById('leaderboard-profile-backdrop'),
  };
  if (!els.profile || !els.profileBody) {
    window.GHProfilePopup = {
      open() {},
      close() {},
      isOpen() { return false; },
    };
    return;
  }

  let profileSeq = 0;
  let profileTrigger = null;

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

  function heatDuration(seconds) {
    const total = clampSeconds(seconds);
    if (total === 0) return '0m';
    if (total < 60) return '<1m';
    const h = Math.floor(total / 3600);
    const m = Math.floor((total % 3600) / 60);
    if (h > 0) return m > 0 ? `${h}h ${m}m` : `${h}h`;
    return `${m}m`;
  }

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
      if (node && node !== els.profile) node.inert = inert;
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
    const clean = String(name || '').trim();
    if (!clean) return;
    profileTrigger = trigger || null;
    return loadProfile(clean);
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

  function playerLink(name, className, label) {
    const link = document.createElement('a');
    link.className = className || 'leaderboard-player-row';
    link.setAttribute('href', `/leaderboard?player=${encodeURIComponent(name)}`);
    if (label) link.setAttribute('aria-label', label);
    link.addEventListener('click', (event) => {
      if (event && (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey)) return;
      if (event && event.button !== undefined && event.button !== 0) return;
      if (event && typeof event.preventDefault === 'function') event.preventDefault();
      openProfile(name, link);
    });
    return link;
  }

  window.GHProfilePopup = {
    open: openProfile,
    close: () => closeProfile(true),
    isOpen: () => !!(els.profile && !els.profile.hidden),
    link: playerLink,
  };
})();
