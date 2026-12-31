// Steam backlog calculator page logic. Calls /api/steam-backlog and renders
// only real Steam Web API and HowLongToBeat data returned by the endpoint.

(() => {
  'use strict';

  const API = '/api/steam-backlog';

  function make(tag, className, text) {
    const el = document.createElement(tag);
    if (className) el.className = className;
    if (text !== undefined) el.textContent = text;
    return el;
  }

  function formatHours(raw) {
    const hours = Number(raw);
    if (!Number.isFinite(hours) || hours <= 0) return '0h';
    const whole = Math.floor(hours);
    const minutes = Math.round((hours - whole) * 60);
    if (whole === 0) return minutes + 'm';
    if (minutes === 0) return whole + 'h';
    return whole + 'h ' + String(minutes).padStart(2, '0') + 'm';
  }

  function setStatus(text, state) {
    const status = document.getElementById('backlog-status');
    if (!status) return;
    status.textContent = text || '';
    if (state) status.dataset.state = state;
    else if (status.dataset) delete status.dataset.state;
  }

  function stat(list, label, value) {
    const wrap = make('dl', 'backlog__stat');
    wrap.appendChild(make('dt', '', label));
    wrap.appendChild(make('dd', '', value));
    list.appendChild(wrap);
  }

  function renderResult(data) {
    const box = document.getElementById('backlog-result');
    if (!box) return;
    box.textContent = '';
    box.hidden = false;
    const profileName = data.profile && data.profile.name ? data.profile.name : 'Steam profile';
    box.appendChild(make('h2', '', 'Backlog for ' + profileName));
    const stats = make('div', 'backlog__stats');
    stat(stats, 'Owned games', String(data.totalGames || 0));
    stat(stats, 'Played games', String(data.playedGames || 0));
    stat(stats, 'Unplayed games', String(data.unplayedGames || 0));
    if (data.lengthsAvailable === false) {
      stat(stats, 'Known main-story hours left', 'Not available');
    } else {
      stat(stats, 'Known main-story hours left', formatHours(data.hoursLeft));
    }
    box.appendChild(stats);

    const panel = make('section', 'backlog__panel');
    panel.appendChild(make('h3', '', 'Shortest wins'));
    if (data.lengthsAvailable === false) {
      panel.appendChild(
        make(
          'p',
          'backlog__note',
          'HowLongToBeat could not be reached, so hours left and shortest wins are not shown. The Steam counts above are real.',
        ),
      );
    } else if (!Array.isArray(data.shortest) || data.shortest.length === 0) {
      panel.appendChild(
        make(
          'p',
          'backlog__note',
          'No unplayed game in the checked set has a real HowLongToBeat main-story time yet.',
        ),
      );
    } else {
      const list = make('ol', 'backlog__list');
      for (const game of data.shortest) {
        const item = make('li', 'backlog__item');
        item.appendChild(make('strong', '', game.name));
        item.appendChild(make('span', '', formatHours(game.mainHours) + ' main story'));
        list.appendChild(item);
      }
      panel.appendChild(list);
    }
    if (data.lengthLookupLimited) {
      panel.appendChild(
        make(
          'p',
          'backlog__note',
          'Lengths were looked up for ' +
            data.checkedGames +
            ' of ' +
            data.unplayedGames +
            ' unplayed games. ' +
            data.unknownLengthGames +
            ' checked game' +
            (data.unknownLengthGames === 1 ? ' has' : 's have') +
            ' no matching HowLongToBeat length and stay unknown.',
        ),
      );
    } else if (data.unknownLengthGames > 0) {
      panel.appendChild(
        make(
          'p',
          'backlog__note',
          data.unknownLengthGames +
            ' unplayed game' +
            (data.unknownLengthGames === 1 ? ' had' : 's had') +
            ' no matching HowLongToBeat length, so ' +
            (data.unknownLengthGames === 1 ? 'it stays' : 'they stay') +
            ' unknown.',
        ),
      );
    } else if (data.knownLengthGames > 0) {
      panel.appendChild(
        make(
          'p',
          'backlog__note',
          'Hours left uses real HowLongToBeat main-story times from ' + data.lengthSource + '.',
        ),
      );
    }
    if (data.unplayedGames === 0) {
      panel.appendChild(
        make(
          'p',
          'backlog__note',
          'This public profile has no unplayed games with 0 recorded Steam hours.',
        ),
      );
    }
    box.appendChild(panel);
  }

  async function submit(event) {
    if (event && typeof event.preventDefault === 'function') event.preventDefault();
    const input = document.getElementById('backlog-profile');
    const button = document.getElementById('backlog-submit');
    const box = document.getElementById('backlog-result');
    const profile = String((input && input.value) || '').trim();
    if (box) {
      box.hidden = true;
      box.textContent = '';
    }
    if (!profile) {
      setStatus('Type a public Steam profile link, name or SteamID64.', 'error');
      return;
    }
    setStatus('Reading the public Steam game list and HowLongToBeat lengths...');
    if (button) button.disabled = true;
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 45000);
    try {
      const res = await fetch(API + '?profile=' + encodeURIComponent(profile), {
        method: 'GET',
        headers: { accept: 'application/json' },
        signal: controller.signal,
      });
      const body = await res.json().catch(() => ({}));
      if (!res.ok) {
        if (res.status === 400) {
          setStatus('Type a valid public Steam profile link, name or SteamID64.', 'error');
        } else if (res.status === 429) {
          setStatus('Too many lookups from this connection. Try again in a minute.', 'error');
        } else {
          setStatus('The live Steam lookup is not available right now. No numbers are shown.', 'error');
        }
        return;
      }
      if (!body || body.ok !== true) {
        setStatus('The live Steam lookup is not available right now. No numbers are shown.', 'error');
        return;
      }
      if (body.available !== true) {
        const reason = body.reason || 'private_or_unavailable';
        if (reason === 'steam_api_key_missing') {
          setStatus(
            'The live Steam lookup is not configured with a free Steam Web API key on the server yet. No numbers are shown.',
            'error',
          );
        } else if (reason === 'private_profile') {
          setStatus('That Steam profile is private. Only a public profile can be checked. No stats are shown.', 'error');
        } else if (reason === 'game_details_private') {
          setStatus(
            'That profile does not show its game details publicly. Set Game details to Public in Steam, then try again. No stats are shown.',
            'error',
          );
        } else if (reason === 'not_found') {
          setStatus('That Steam profile was not found. Check the link or name and try again.', 'error');
        } else if (reason === 'steam_unavailable') {
          setStatus('Steam could not be reached right now. Try again soon. No numbers are shown.', 'error');
        } else {
          setStatus(
            'That Steam profile is private, hides game details or was not found. No stats are shown.',
            'error',
          );
        }
        return;
      }
      renderResult(body);
      const known = Number(body.knownLengthGames) || 0;
      setStatus(
        'Found ' +
          (body.unplayedGames || 0) +
          ' unplayed games; ' +
          known +
          ' have real HowLongToBeat main-story times.',
      );
    } catch (_) {
      setStatus('Could not reach the backlog calculator. Check your connection and try again.', 'error');
    } finally {
      clearTimeout(timer);
      if (button) button.disabled = false;
    }
  }

  if (typeof window !== 'undefined') {
    window.GHSteamBacklog = { formatHours, renderResult };
  }
  if (typeof document === 'undefined') return;
  const form = document.getElementById('backlog-form');
  if (form) form.addEventListener('submit', submit);
})();
