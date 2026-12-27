// Public roadmap page logic: loads anonymous vote totals from /api/roadmap
// and posts one vote per item per browser. No account or personal data.

(() => {
  'use strict';

  const API = '/api/roadmap';
  const STORAGE_KEY = 'gamehours.roadmap.votes';

  function readVotes() {
    try {
      const raw = localStorage.getItem(STORAGE_KEY);
      const parsed = raw ? JSON.parse(raw) : [];
      if (!Array.isArray(parsed)) return [];
      return parsed.filter((item) => typeof item === 'string' && item.length > 0 && item.length <= 64);
    } catch (_) {
      return [];
    }
  }

  function saveVotes(list) {
    try {
      localStorage.setItem(STORAGE_KEY, JSON.stringify([...new Set(list)]));
    } catch (_) {
      // Storage blocked: voting still works, it just cannot remember this browser.
    }
  }

  function formatVotes(value) {
    const count = Math.max(0, Math.floor(Number(value) || 0));
    return count === 1 ? '1 vote' : count + ' votes';
  }

  function setStatus(text, state) {
    const status = document.getElementById('roadmap-status');
    if (!status) return;
    status.textContent = text || '';
    if (status.dataset) {
      if (state) status.dataset.state = state;
      else delete status.dataset.state;
    }
  }

  function eachButton(fn) {
    for (const button of document.querySelectorAll('[data-roadmap-vote]')) fn(button);
  }

  function itemId(button) {
    return String((button && (button.dataset.roadmapVote || button.getAttribute('data-roadmap-vote'))) || '').trim();
  }

  function itemTitle(button) {
    const item = button && button.closest ? button.closest('[data-roadmap-item]') || button.closest('.roadmap__item') : null;
    const heading = item && item.querySelector ? item.querySelector('.roadmap__title') : null;
    return String((heading && heading.textContent) || itemId(button) || 'this item').trim();
  }

  function countNode(id) {
    return document.querySelector('[data-roadmap-count="' + id.replace(/"/g, '\"') + '"]');
  }

  function setCount(id, value) {
    const node = countNode(id);
    if (node) node.textContent = typeof value === 'number' ? formatVotes(value) : String(value);
  }

  function markVoted(button, votes) {
    const id = itemId(button);
    if (!id) return;
    button.textContent = 'Voted';
    button.disabled = true;
    if (typeof votes === 'number') setCount(id, votes);
  }

  function disableAll(label) {
    eachButton((button) => {
      button.disabled = true;
      button.textContent = 'Unavailable';
    });
  }

  function unlockUnvoted(voted) {
    eachButton((button) => {
      const id = itemId(button);
      if (!id) return;
      if (voted.includes(id)) {
        markVoted(button);
      } else {
        button.disabled = false;
        button.textContent = 'Vote';
      }
    });
  }

  async function loadCounts(voted) {
    try {
      const res = await fetch(API, { method: 'GET', headers: { accept: 'application/json' } });
      if (!res.ok) throw new Error('status');
      const body = await res.json();
      if (!body || body.ok !== true || body.available !== true) {
        eachButton((button) => {
          const id = itemId(button);
          if (id) setCount(id, 'Voting not connected');
        });
        disableAll();
        setStatus('Voting is not connected yet. The roadmap list is real and no counts are shown.', 'error');
        return false;
      }
      const counts = body.counts && typeof body.counts === 'object' ? body.counts : {};
      eachButton((button) => {
        const id = itemId(button);
        if (!id) return;
        const value = Number(counts[id] || 0);
        setCount(id, Number.isFinite(value) && value > 0 ? value : 0);
      });
      unlockUnvoted(voted);
      const total = document.querySelectorAll('[data-roadmap-vote]').length;
      setStatus(total > 0 ? total + ' roadmap items. Vote for what you want next.' : 'No roadmap items are listed yet.');
      return true;
    } catch (_) {
      eachButton((button) => {
        const id = itemId(button);
        if (id) setCount(id, 'Voting not connected');
      });
      disableAll();
      setStatus('Could not load vote totals right now. No counts are invented; try again soon.', 'error');
      return false;
    }
  }

  async function vote(button, voted) {
    const id = itemId(button);
    if (!id || button.disabled) return;
    if (voted.includes(id)) {
      markVoted(button);
      return;
    }
    button.disabled = true;
    try {
      const res = await fetch(API, {
        method: 'POST',
        headers: { accept: 'application/json', 'content-type': 'application/json' },
        body: JSON.stringify({ item: id }),
      });
      const body = await res.json().catch(() => ({}));
      if (!res.ok || !body || body.ok !== true) {
        button.disabled = false;
        if (res.status === 429) {
          setStatus('Too many votes from this connection. Try again in a minute.', 'error');
        } else if (body && body.error === 'unknown_item') {
          setStatus('That roadmap item is no longer listed.', 'error');
        } else {
          setStatus('Voting is not available right now. Try again later.', 'error');
        }
        return;
      }
      voted.push(id);
      saveVotes(voted);
      const votes = Math.max(0, Math.floor(Number(body.votes) || 0));
      markVoted(button, votes);
      setStatus('Voted for ' + itemTitle(button) + '. ' + formatVotes(votes) + ' so far.');
    } catch (_) {
      button.disabled = false;
      setStatus('Could not send that vote. Check your connection and try again.', 'error');
    }
  }

  if (typeof window !== 'undefined') {
    window.GHRoadmap = { formatVotes, readVotes, saveVotes };
  }
  if (typeof module !== 'undefined' && module.exports) module.exports = { formatVotes };

  if (typeof document === 'undefined') return;
  const voted = readVotes();
  eachButton((button) => {
    if (voted.includes(itemId(button))) markVoted(button);
    button.addEventListener('click', () => vote(button, voted));
  });
  loadCounts(voted);
})();
