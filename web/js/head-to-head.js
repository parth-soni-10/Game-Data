// Head-to-head compare page logic.
//
// Reads only the public /api/profile endpoint for both opted-in names. A
// private, unknown or opted-out profile returns { public: false } and no stats,
// so this page never builds a comparison from any other source. The share link
// only carries the two names in the query string; nothing is stored.

(() => {
  'use strict';

  const API = '/api/profile';
  const MAX_NAME = 60;

  function make(tag, className, text) {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined) el.textContent = text;
    return el;
  }

  function cleanName(value) {
    return String(value || '').trim().slice(0, MAX_NAME);
  }

  function formatDuration(raw) {
    const total = Math.max(0, Math.floor(Number(raw) || 0));
    if (total <= 0) return '0m';
    const hours = Math.floor(total / 3600);
    const minutes = Math.floor((total % 3600) / 60);
    if (hours > 0) return minutes > 0 ? `${hours}h ${minutes}m` : `${hours}h`;
    if (total < 60) return '<1m';
    return `${minutes}m`;
  }

  function cleanNumber(value) {
    const n = Number(value);
    return Number.isFinite(n) && n > 0 ? Math.floor(n) : 0;
  }

  function cleanProfile(profile) {
    if (!profile || typeof profile !== 'object') return null;
    const displayName = cleanName(profile.displayName);
    if (!displayName) return null;
    const topGames = [];
    for (const row of Array.isArray(profile.topGames) ? profile.topGames.slice(0, 5) : []) {
      const name = cleanName(row && row.name);
      const seconds = cleanNumber(row && row.seconds);
      if (name && seconds > 0) topGames.push({ name, seconds });
    }
    let playedDays = 0;
    for (const row of Array.isArray(profile.playDays) ? profile.playDays : []) {
      if (row && /^\d{4}-\d{2}-\d{2}$/.test(String(row.date || '')) && cleanNumber(row.seconds) > 0) {
        playedDays += 1;
      }
    }
    const totalSeconds = cleanNumber(profile.totalSeconds);
    const sessionCount = cleanNumber(profile.sessionCount);
    return {
      displayName,
      totalSeconds,
      sessionCount,
      playedDays,
      topGames,
      averageSession: sessionCount > 0 && totalSeconds > 0 ? Math.round(totalSeconds / sessionCount) : 0,
    };
  }

  function profileKey(name) {
    return cleanName(name).toLowerCase();
  }

  function sharedTopGames(you, them) {
    const theirs = new Map();
    for (const game of them.topGames) theirs.set(profileKey(game.name), game.seconds);
    const shared = [];
    for (const game of you.topGames) {
      const other = theirs.get(profileKey(game.name));
      if (other === undefined) continue;
      shared.push({ name: game.name, yourSeconds: game.seconds, theirSeconds: other });
    }
    return shared;
  }

  function shareUrl(locationLike, you, them) {
    const path = (locationLike && locationLike.pathname) || '/head-to-head';
    const origin = (locationLike && locationLike.origin) || 'https://gamehours.pages.dev';
    return `${origin}${path}?you=${encodeURIComponent(cleanName(you))}&them=${encodeURIComponent(cleanName(them))}`;
  }

  function queryNames(search) {
    const params = new URLSearchParams(search || '');
    return {
      you: cleanName(params.get('you')),
      them: cleanName(params.get('them')),
    };
  }

  function setStatus(text, state) {
    const status = document.getElementById('h2h-status');
    if (!status) return;
    status.textContent = text || '';
    if (state) status.dataset.state = state;
    else if (status.dataset) delete status.dataset.state;
  }

  function setShare(url) {
    const box = document.getElementById('h2h-share');
    const input = document.getElementById('h2h-link');
    if (!box || !input) return;
    if (!url) {
      box.hidden = true;
      input.value = '';
      return;
    }
    input.value = url;
    box.hidden = false;
  }

  function valueCell(text, leader) {
    const td = make('td', 'h2h__value', text);
    if (leader) td.classList.add('is-lead');
    return td;
  }

  function compareRows(you, them) {
    const rows = [
      { label: 'Total play time', yours: you.totalSeconds, theirs: them.totalSeconds, format: formatDuration },
      { label: 'Sessions', yours: you.sessionCount, theirs: them.sessionCount, format: (value) => String(value) },
      { label: 'Average session', yours: you.averageSession, theirs: them.averageSession, format: formatDuration },
      { label: 'Played days', yours: you.playedDays, theirs: them.playedDays, format: (value) => String(value) },
    ];
    return rows.map((row) => ({
      label: row.label,
      yourText: row.yours > 0 ? row.format(row.yours) : 'None listed',
      theirText: row.theirs > 0 ? row.format(row.theirs) : 'None listed',
      yourLead: row.yours > row.theirs,
      theirLead: row.theirs > row.yours,
    }));
  }

  function renderGames(profile) {
    if (profile.topGames.length === 0) return make('p', 'h2h__empty', 'No public top games listed.');
    const list = make('ol');
    for (const game of profile.topGames) {
      const item = make('li');
      item.appendChild(document.createTextNode(`${game.name} `));
      item.appendChild(make('span', '', formatDuration(game.seconds)));
      list.appendChild(item);
    }
    return list;
  }

  function renderResult(you, them) {
    const result = document.getElementById('h2h-result');
    if (!result) return;
    result.textContent = '';
    result.hidden = false;

    result.appendChild(make('h2', '', `${you.displayName} vs ${them.displayName}`));
    result.appendChild(make('p', 'h2h__note', 'Real totals from the public profile endpoint. Only opted-in profiles are shown.'));

    const wrap = make('div', 'h2h__table-wrap');
    const table = make('table', 'h2h__table');
    const caption = make('caption', 'sr-only', `Head-to-head comparison for ${you.displayName} and ${them.displayName}`);
    table.appendChild(caption);
    const thead = make('thead');
    const headRow = make('tr');
    for (const [text, cls] of [['Stat', ''], [you.displayName, 'h2h__col-you'], [them.displayName, 'h2h__col-them']]) {
      const th = make('th', cls, text);
      th.setAttribute('scope', 'col');
      headRow.appendChild(th);
    }
    thead.appendChild(headRow);
    table.appendChild(thead);
    const tbody = make('tbody');
    for (const row of compareRows(you, them)) {
      const tr = make('tr');
      const th = make('th', '', row.label);
      th.setAttribute('scope', 'row');
      tr.appendChild(th);
      const yourCell = valueCell(row.yourText, row.yourLead);
      yourCell.setAttribute('data-label', you.displayName);
      tr.appendChild(yourCell);
      const theirCell = valueCell(row.theirText, row.theirLead);
      theirCell.setAttribute('data-label', them.displayName);
      tr.appendChild(theirCell);
      tbody.appendChild(tr);
    }
    const topRow = make('tr');
    const topLabel = make('th', '', 'Top game');
    topLabel.setAttribute('scope', 'row');
    topRow.appendChild(topLabel);
    for (const [profile, label] of [[you, you.displayName], [them, them.displayName]]) {
      const top = profile.topGames[0];
      const td = valueCell(top ? `${top.name} — ${formatDuration(top.seconds)}` : 'None listed', false);
      td.setAttribute('data-label', label);
      topRow.appendChild(td);
    }
    tbody.appendChild(topRow);
    table.appendChild(tbody);
    wrap.appendChild(table);
    result.appendChild(wrap);

    const cards = make('div', 'h2h__games');
    for (const profile of [you, them]) {
      const card = make('section', 'h2h__card');
      const heading = make('h3', '', `${profile.displayName} top games`);
      card.appendChild(heading);
      card.appendChild(renderGames(profile));
      cards.appendChild(card);
    }
    result.appendChild(cards);

    const shared = sharedTopGames(you, them);
    const sharedCard = make('section', 'h2h__card');
    sharedCard.appendChild(make('h3', '', 'Shared in your top five'));
    if (shared.length === 0) {
      sharedCard.appendChild(make('p', 'h2h__empty', 'No games appear in both public top-five lists.'));
    } else {
      const list = make('ul');
      for (const game of shared) {
        const item = make('li');
        item.appendChild(document.createTextNode(`${game.name} `));
        item.appendChild(make('span', '', `${formatDuration(game.yourSeconds)} vs ${formatDuration(game.theirSeconds)}`));
        list.appendChild(item);
      }
      sharedCard.appendChild(list);
    }
    result.appendChild(sharedCard);
  }

  async function fetchProfile(name, signal) {
    const res = await fetch(`${API}?name=${encodeURIComponent(name)}`, {
      method: 'GET',
      headers: { accept: 'application/json' },
      signal,
    });
    if (!res.ok) throw new Error('status');
    return res.json();
  }

  function updateAddress(you, them) {
    try {
      if (!window.history || typeof window.history.replaceState !== 'function') return;
      const url = shareUrl(window.location, you, them);
      window.history.replaceState(null, '', url);
    } catch (_) {
      // The readable share box still shows the real link.
    }
  }

  function loadNames(you, them) {
    const youInput = document.getElementById('h2h-you');
    const themInput = document.getElementById('h2h-them');
    if (youInput) youInput.value = you;
    if (themInput) themInput.value = them;
  }

  async function compare() {
    const you = cleanName(document.getElementById('h2h-you')?.value);
    const them = cleanName(document.getElementById('h2h-them')?.value);
    const result = document.getElementById('h2h-result');
    const submit = document.getElementById('h2h-submit');
    if (result) {
      result.hidden = true;
      result.textContent = '';
    }
    if (!you || !them) {
      setShare('');
      setStatus('Type two public usernames to compare.', 'error');
      return;
    }
    if (profileKey(you) === profileKey(them)) {
      setShare('');
      setStatus('Choose two different public usernames.', 'error');
      return;
    }
    updateAddress(you, them);
    setShare(shareUrl(window.location, you, them));
    setStatus('Loading both public profiles…');
    if (submit) submit.disabled = true;
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 15000);
    try {
      const [youBody, themBody] = await Promise.all([
        fetchProfile(you, controller.signal),
        fetchProfile(them, controller.signal),
      ]);
      if (!youBody || youBody.ok !== true || !themBody || themBody.ok !== true) {
        throw new Error('shape');
      }
      const youProfile = youBody.public === true ? cleanProfile(youBody.profile) : null;
      const themProfile = themBody.public === true ? cleanProfile(themBody.profile) : null;
      if (!youProfile || !themProfile) {
        setStatus('One of these profiles is private, opted out or unknown, so no stats are shown.', 'error');
        return;
      }
      renderResult(youProfile, themProfile);
      setStatus(`Compared ${youProfile.displayName} and ${themProfile.displayName}.`);
    } catch (_) {
      setStatus('Could not load both public profiles right now. Try again soon.', 'error');
    } finally {
      clearTimeout(timer);
      if (submit) submit.disabled = false;
    }
  }

  function copyShareLink() {
    const input = document.getElementById('h2h-link');
    const link = input ? input.value : '';
    if (!link) return;
    const fallback = () => {
      try {
        if (input.select) input.select();
        if (document.execCommand && document.execCommand('copy')) {
          setStatus('Share link copied.');
        } else {
          setStatus('Copy the link from the box above.');
        }
      } catch (_) {
        setStatus('Copy the link from the box above.');
      }
    };
    if (navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
      navigator.clipboard.writeText(link).then(
        () => setStatus('Share link copied.'),
        fallback,
      );
    } else {
      fallback();
    }
  }

  const api = {
    cleanName,
    cleanProfile,
    compareRows,
    formatDuration,
    profileKey,
    queryNames,
    shareUrl,
    sharedTopGames,
  };
  if (typeof window !== 'undefined') window.GHHeadToHead = api;
  if (typeof module !== 'undefined' && module.exports) module.exports = api;

  if (typeof document === 'undefined') return;
  const form = document.getElementById('h2h-form');
  if (form) {
    form.addEventListener('submit', (event) => {
      if (event && typeof event.preventDefault === 'function') event.preventDefault();
      compare();
    });
  }
  const copy = document.getElementById('h2h-copy');
  if (copy) copy.addEventListener('click', copyShareLink);
  const initial = queryNames(window.location && window.location.search);
  if (initial.you || initial.them) {
    loadNames(initial.you, initial.them);
    if (initial.you && initial.them) {
      setShare(shareUrl(window.location, initial.you, initial.them));
      compare();
    }
  }
})();
