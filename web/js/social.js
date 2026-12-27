// Social panel for the dashboard: per-section profile privacy, friends feed
// and opt-in guild leaderboard. Read-only public data only. Uses the key
// already stored in this browser and writes textContent, never HTML.

const KEY = 'gamehours.key';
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
