// Friends and live presence page logic for the dashboard.
//
// Reads and writes only through /api/friends with the saved key. The Supabase
// Realtime channel carries a data-free "changed" event; every refresh still
// asks the authenticated endpoint for the data, so no private details are
// broadcast. Classic script: exposes window.GHFriends for dashboard.js.
(() => {
  'use strict';

  const STORAGE_KEY = 'gamehours.key';
  const REALTIME_KEY = 'sb_publishable_HGp8HslkifmvqF7r7wxgqw_XJ9GkqRA';
  const CHANNEL = 'gamehours:friends';
  const REALTIME_URL = 'wss://bdbmqbmhvqqjddweyvwh.supabase.co/realtime/v1/websocket?apikey='
    + encodeURIComponent(REALTIME_KEY) + '&vsn=1.0.0';
  const POLL_MS = 15000;
  const REVEAL_MS = 150;
  const RECONNECT_MS = 4000;

  const ids = {
    root: 'friends',
    privateBox: 'friends-private',
    grid: 'friends-grid',
    addForm: 'friends-add-form',
    addInput: 'friends-username',
    addButton: 'friends-add',
    note: 'friends-note',
    you: 'friends-you',
    live: 'friends-live',
    liveEmpty: 'friends-live-empty',
    requestsEmpty: 'friends-requests-empty',
    incoming: 'friends-incoming',
    outgoing: 'friends-outgoing',
    list: 'friends-list',
    listEmpty: 'friends-list-empty',
    status: 'friends-status',
  };

  let active = false;
  let loaded = false;
  let loadedAt = 0;
  let loading = false;
  let busy = false;
  let socket = null;
  let socketRef = 0;
  let heartbeat = null;
  let reconnectTimer = null;
  let pollTimer = null;
  let refreshTimer = null;

  function node(id) {
    return document.getElementById(id);
  }

  function make(tag, className, text) {
    const item = document.createElement(tag);
    if (className) item.className = className;
    if (text !== undefined) item.textContent = text;
    return item;
  }

  function setText(target, text) {
    if (target) target.textContent = text;
  }

  function setNote(text, ok) {
    const note = node(ids.note);
    if (!note) return;
    note.textContent = text || '';
    if (note.classList) {
      note.classList.toggle('is-ok', Boolean(text) && ok === true);
      note.classList.toggle('is-error', Boolean(text) && ok === false);
    }
  }

  function setStatus(text) {
    const status = node(ids.status);
    if (!status) return;
    status.hidden = !text;
    status.textContent = text || '';
  }

  function getKey() {
    try {
      return localStorage.getItem(STORAGE_KEY) || '';
    } catch (_) {
      return '';
    }
  }

  function signedOut() {
    try {
      localStorage.removeItem(STORAGE_KEY);
    } catch (_) {
      // Storage blocked: the login page still asks for the key.
    }
    location.replace('/login');
  }

  function initials(name) {
    const words = String(name || '').trim().split(/\s+/).filter(Boolean);
    if (words.length === 0) return 'GH';
    const letters = words.length === 1 ? words[0].slice(0, 2) : words[0][0] + words[1][0];
    return letters.toUpperCase();
  }

  function errorText(body, fallback) {
    if (body && typeof body.message === 'string' && body.message.trim()) return body.message.trim();
    if (body && body.error === 'player_not_found') return 'No public player has that username.';
    if (body && body.error === 'invalid_username') {
      return 'Type a username with 3 to 20 letters, numbers or underscores.';
    }
    if (body && body.error === 'profile_private') return 'Turn on your public profile to use friends.';
    if (body && body.error === 'rate_limited') return 'Too many requests. Try again in a moment.';
    if (body && body.error === 'invalid_key') return 'That key did not work. Sign in again.';
    return fallback || 'Could not update friends right now. Try again.';
  }

  function row(person, options = {}) {
    const item = make('li', 'friends-row');
    const name = String(person.displayName || '').trim();
    const main = name ? make('a', 'friends-row__main friends-row__main--link') : make('div', 'friends-row__main');
    if (name) {
      main.setAttribute('href', `/leaderboard?player=${encodeURIComponent(name)}`);
      main.setAttribute('aria-label', `Open player profile for ${name}`);
      main.addEventListener('click', (event) => {
        if (event && (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey)) return;
        if (event && event.button !== undefined && event.button !== 0) return;
        const popup = window.GHProfilePopup;
        if (!popup || typeof popup.open !== 'function') return;
        if (event && typeof event.preventDefault === 'function') event.preventDefault();
        popup.open(name, main);
      });
    }
    const avatar = make('span', 'friends-row__avatar', initials(name));
    avatar.setAttribute('aria-hidden', 'true');
    const text = make('div', 'friends-row__text');
    text.appendChild(make('span', 'friends-row__name', name || 'Player'));
    if (options.online) {
      const status = make('span', 'friends-row__status is-online');
      const dot = make('span', 'friends-dot');
      dot.setAttribute('aria-hidden', 'true');
      status.appendChild(dot);
      status.appendChild(document.createTextNode(`Playing ${person.game || 'a game'}`));
      text.appendChild(status);
    } else if (options.offline) {
      const status = make('span', 'friends-row__status');
      const dot = make('span', 'friends-dot');
      dot.setAttribute('aria-hidden', 'true');
      status.appendChild(dot);
      status.appendChild(document.createTextNode('Offline'));
      text.appendChild(status);
    } else if (options.tag) {
      text.appendChild(make('span', 'friends-row__status', options.tag));
    }
    main.appendChild(avatar);
    main.appendChild(text);
    item.appendChild(main);
    const actions = options.actions || [];
    if (actions.length > 0) {
      const box = make('div', 'friends-row__actions');
      for (const action of actions) {
        const button = make(
          'button',
          `recap-button${action.primary ? ' recap-button--primary' : ''}${action.danger ? ' recap-button--danger' : ''}`,
          action.label,
        );
        button.type = 'button';
        button.setAttribute('aria-label', `${action.label} ${person.displayName || 'player'}`);
        button.addEventListener('click', action.run);
        box.appendChild(button);
      }
      item.appendChild(box);
    }
    return item;
  }

  function render(data) {
    const grid = node(ids.grid);
    const privateBox = node(ids.privateBox);
    if (!grid || !privateBox) return;
    const account = data && data.account ? data.account : { public: false };
    if (account.public !== true) {
      privateBox.hidden = false;
      grid.hidden = true;
      setStatus('');
      setNote('', true);
      return;
    }
    privateBox.hidden = true;
    grid.hidden = false;

    const friends = Array.isArray(data.friends) ? data.friends : [];
    const incoming = Array.isArray(data.incoming) ? data.incoming : [];
    const outgoing = Array.isArray(data.outgoing) ? data.outgoing : [];
    const online = friends.filter((friend) => friend && friend.online === true);
    const you = data.you && data.you.online === true ? data.you : null;
    setText(
      node(ids.you),
      you
        ? `You are playing ${you.game}. Friends can see this now.`
        : 'You are not playing a tracked game right now. Live status is shared only with accepted friends.',
    );

    const live = node(ids.live);
    if (live) {
      live.textContent = '';
      for (const friend of online) live.appendChild(row(friend, { online: true }));
    }
    const liveEmpty = node(ids.liveEmpty);
    if (liveEmpty) liveEmpty.hidden = online.length > 0;

    const incomingList = node(ids.incoming);
    if (incomingList) {
      incomingList.textContent = '';
      for (const person of incoming) {
        incomingList.appendChild(row(person, {
          tag: 'Wants to be friends',
          actions: [
            {
              label: 'Accept',
              primary: true,
              run: () => act({ action: 'accept', id: person.id }, 'Request accepted.'),
            },
            {
              label: 'Decline',
              run: () => act({ action: 'remove', id: person.id }, 'Request declined.'),
            },
          ],
        }));
      }
    }
    const outgoingList = node(ids.outgoing);
    if (outgoingList) {
      outgoingList.textContent = '';
      for (const person of outgoing) {
        outgoingList.appendChild(row(person, {
          tag: 'Request sent',
          actions: [
            {
              label: 'Cancel',
              run: () => act({ action: 'remove', id: person.id }, 'Request cancelled.'),
            },
          ],
        }));
      }
    }
    const requestsEmpty = node(ids.requestsEmpty);
    if (requestsEmpty) requestsEmpty.hidden = (incoming.length + outgoing.length) > 0;

    const friendList = node(ids.list);
    if (friendList) {
      friendList.textContent = '';
      for (const friend of friends) {
        friendList.appendChild(row(friend, {
          online: friend.online === true,
          offline: friend.online !== true,
          actions: [
            {
              label: 'Remove',
              danger: true,
              run: () => act({ action: 'remove', id: friend.id }, 'Friend removed.'),
            },
          ],
        }));
      }
    }
    const listEmpty = node(ids.listEmpty);
    if (listEmpty) listEmpty.hidden = friends.length > 0;
    setStatus('');
  }

  async function post(payload) {
    const key = getKey();
    if (!key) {
      location.replace('/login');
      return null;
    }
    let res;
    let body = {};
    try {
      res = await fetch('/api/friends', {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json' },
        body: JSON.stringify({ key, ...payload }),
      });
      body = await res.json().catch(() => ({}));
    } catch (_) {
      return null;
    }
    if (res.status === 401) {
      signedOut();
      return null;
    }
    return { res, body };
  }

  async function load(options = {}) {
    if (!active || loading) return;
    loading = true;
    const result = await post({ action: 'list' });
    loading = false;
    if (!result) {
      if (!options.silent) setStatus('Could not load friends right now. Check your connection, then try again.');
      return;
    }
    if (!result.res.ok || !result.body || result.body.ok !== true) {
      if (!options.silent) setStatus(errorText(result.body, 'Could not load friends right now. Try again.'));
      return;
    }
    render(result.body);
    loaded = true;
    loadedAt = Date.now();
  }

  async function act(payload, okMessage) {
    if (busy) return;
    busy = true;
    const addButton = node(ids.addButton);
    if (addButton) addButton.disabled = true;
    try {
      const result = await post(payload);
      if (!result) {
        setNote('Could not reach Game Hours. Check your connection, then try again.', false);
        return;
      }
      if (!result.res.ok || !result.body || result.body.ok !== true) {
        setNote(errorText(result.body), false);
        await load({ silent: true });
        return;
      }
      setNote(result.body.message || okMessage || 'Saved.', true);
      if (payload.action === 'add') {
        const input = node(ids.addInput);
        if (input) input.value = '';
      }
      await load({ silent: true });
    } finally {
      busy = false;
      if (addButton) addButton.disabled = false;
    }
  }

  function scheduleReconnect() {
    if (reconnectTimer || typeof window.setTimeout !== 'function') return;
    reconnectTimer = window.setTimeout(() => {
      reconnectTimer = null;
      if (active) connect();
    }, RECONNECT_MS);
  }

  function closeSocket() {
    if (heartbeat && typeof window.clearInterval === 'function') window.clearInterval(heartbeat);
    heartbeat = null;
    if (reconnectTimer && typeof window.clearTimeout === 'function') window.clearTimeout(reconnectTimer);
    reconnectTimer = null;
    if (refreshTimer && typeof window.clearTimeout === 'function') window.clearTimeout(refreshTimer);
    refreshTimer = null;
    const current = socket;
    socket = null;
    if (current && typeof current.close === 'function') {
      try {
        current.close();
      } catch (_) {
        // Already closed.
      }
    }
  }

  function connect() {
    if (socket || typeof window.WebSocket !== 'function' || !active) return;
    let ws;
    try {
      ws = new window.WebSocket(REALTIME_URL);
    } catch (_) {
      scheduleReconnect();
      return;
    }
    socket = ws;
    const send = (topic, event, payload, joinRef = null) => {
      if (ws.readyState !== 1) return;
      socketRef += 1;
      ws.send(JSON.stringify({
        topic,
        event,
        payload,
        ref: String(socketRef),
        join_ref: joinRef,
      }));
    };
    ws.addEventListener('open', () => {
      if (ws !== socket) return;
      send(`realtime:${CHANNEL}`, 'phx_join', {
        config: { broadcast: { ack: false, self: false }, presence: { key: '' }, private: false },
        access_token: REALTIME_KEY,
      }, '1');
      if (!heartbeat && typeof window.setInterval === 'function') {
        heartbeat = window.setInterval(() => {
          if (ws === socket && ws.readyState === 1) send('phoenix', 'heartbeat', {}, null);
        }, 25000);
      }
    });
    ws.addEventListener('message', (event) => {
      let message;
      try {
        message = JSON.parse(String(event.data));
      } catch (_) {
        return;
      }
      if (message.event !== 'broadcast' || !message.payload || message.payload.event !== 'changed') return;
      if (!active || typeof window.setTimeout !== 'function') return;
      if (refreshTimer && typeof window.clearTimeout === 'function') window.clearTimeout(refreshTimer);
      refreshTimer = window.setTimeout(() => {
        refreshTimer = null;
        load({ silent: true });
      }, REVEAL_MS);
    });
    ws.addEventListener('close', () => {
      if (ws !== socket) return;
      socket = null;
      if (heartbeat && typeof window.clearInterval === 'function') window.clearInterval(heartbeat);
      heartbeat = null;
      if (active) scheduleReconnect();
    });
    ws.addEventListener('error', () => {
      if (ws === socket && typeof ws.close === 'function') {
        try {
          ws.close();
        } catch (_) {
          // The close handler reconnects.
        }
      }
    });
  }

  function startLive() {
    if (!pollTimer && typeof window.setInterval === 'function') {
      pollTimer = window.setInterval(() => {
        if (active && !document.hidden) load({ silent: true });
      }, POLL_MS);
    }
    connect();
  }

  function show() {
    const root = node(ids.root);
    if (!root) return;
    active = true;
    root.hidden = false;
    if (!loaded || (Date.now() - loadedAt) > 5000) load({ silent: loaded });
    startLive();
  }

  function hide() {
    active = false;
    // Keep the socket closed while another page is open; the next visit
    // reconnects and loads fresh data.
    closeSocket();
  }

  function reset() {
    loaded = false;
    loadedAt = 0;
    if (active) load({ silent: true });
  }

  const form = node(ids.addForm);
  if (form) {
    form.addEventListener('submit', (event) => {
      if (event && typeof event.preventDefault === 'function') event.preventDefault();
      const input = node(ids.addInput);
      const name = input ? String(input.value || '').trim() : '';
      if (!/^[A-Za-z0-9_]{3,20}$/.test(name)) {
        setNote('Type a username with 3 to 20 letters, numbers or underscores.', false);
        return;
      }
      act({ action: 'add', username: name }, 'Friend request sent.');
    });
  }

  if (typeof window.addEventListener === 'function') {
    window.addEventListener('beforeunload', () => {
      if (pollTimer && typeof window.clearInterval === 'function') window.clearInterval(pollTimer);
      pollTimer = null;
      closeSocket();
    });
    document.addEventListener('visibilitychange', () => {
      if (!active || document.hidden) return;
      load({ silent: true });
      if (!socket) connect();
    });
  }

  window.GHFriends = { show, hide, reset };
})();
