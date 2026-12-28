// Sign in: checks the key against /api/summary, keeps it in this browser only
// (localStorage) and goes to the dashboard. Never waits longer than 12 seconds.
// A login link (from the desktop app QR code) carries the key after `#key=`.
// The fragment never reaches the server. A legacy `?key=` query is ignored and
// stripped from the address bar without signing in.

(() => {
  'use strict';

  const STORAGE_KEY = 'gamehours.key';
  const TIMEOUT_MS = 12000;

  const form = document.getElementById('login-form');
  if (!form) return;

  const input = document.getElementById('key');
  const submit = document.getElementById('submit');
  const label = submit.querySelector('.btn__text');
  const toggle = document.getElementById('key-toggle');
  const error = document.getElementById('key-error');
  const status = document.getElementById('login-status');
  const restLabel = label.textContent;

  function setKeyVisible(visible) {
    if (!toggle) return;
    input.type = visible ? 'text' : 'password';
    toggle.textContent = visible ? 'Hide' : 'Show';
    toggle.setAttribute('aria-pressed', visible ? 'true' : 'false');
    toggle.setAttribute('aria-label', visible ? 'Hide key' : 'Show key');
  }

  if (toggle) {
    setKeyVisible(false);
    toggle.addEventListener('click', () => {
      setKeyVisible(input.type === 'password');
      input.focus();
    });
  }

  function setStatus(message) {
    if (status) status.textContent = message;
  }

  // Where to go after a good key. Only the known `next=wrapped` target is
  // allowed, so the login link can never bounce to another site.
  function nextTarget() {
    try {
      const next = new URL(location.href).searchParams.get('next') || '';
      if (next === 'wrapped') return '/wrapped';
    } catch (_) {
      // Fall through to the dashboard.
    }
    return '/dashboard';
  }

  function takeKeyFromUrl() {
    let url;
    try {
      url = new URL(location.href);
    } catch (_) {
      return '';
    }
    const search = url.searchParams;
    const hash = new URLSearchParams(url.hash.replace(/^#/, ''));
    const hadQueryKey = search.has('key');
    const hadHashKey = hash.has('key');
    if (!hadQueryKey && !hadHashKey) return '';
    const key = hash.get('key') || '';
    search.delete('key');
    hash.delete('key');
    const restHash = hash.toString();
    url.hash = restHash ? `#${restHash}` : '';
    const clean = url.pathname + url.search + url.hash;
    try {
      history.replaceState(history.state, '', clean);
    } catch (_) {
      // History may be blocked; the key is still not kept in the form action.
    }
    return key.trim();
  }

  function shakeField() {
    if (!input.classList) return;
    input.classList.remove('is-shaking');
    if (typeof input.offsetWidth === 'number') void input.offsetWidth;
    input.classList.add('is-shaking');
  }

  function setError(message) {
    if (message) {
      error.textContent = message;
      error.hidden = false;
      input.setAttribute('aria-invalid', 'true');
      shakeField();
      input.focus();
    } else {
      error.textContent = '';
      error.hidden = true;
      input.removeAttribute('aria-invalid');
      if (input.classList) input.classList.remove('is-shaking');
    }
  }

  function setBusy(busy) {
    submit.disabled = busy;
    input.readOnly = busy;
    submit.setAttribute('aria-busy', busy ? 'true' : 'false');
    label.textContent = busy ? 'Checking…' : restLabel;
  }

  async function signIn(rawKey) {
    const key = String(rawKey || '').trim();
    if (!key) {
      setError('Type your key.');
      return;
    }
    setError('');
    setBusy(true);
    setStatus('Checking your key…');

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
        setStatus('');
        setError('That key did not work. Check it and try again.');
        return;
      }
      if (!res.ok) {
        setStatus('');
        setError('Could not check the key right now. Try again in a moment.');
        return;
      }
      try {
        localStorage.setItem(STORAGE_KEY, key);
      } catch (_) {
        setStatus('');
        setError('This browser would not save your key. Allow site data for this page and try again.');
        return;
      }
      const target = nextTarget();
      setStatus(target === '/wrapped' ? 'Signed in. Opening your 2026 wrapped…' : 'Signed in. Opening your dashboard…');
      location.assign(target);
    } catch (_) {
      setStatus('');
      setError('Could not reach Game Hours. Check your connection and try again.');
    } finally {
      clearTimeout(timer);
      setBusy(false);
    }
  }

  input.addEventListener('input', () => {
    if (input.getAttribute('aria-invalid') === 'true') setError('');
  });

  form.addEventListener('submit', (event) => {
    event.preventDefault();
    signIn(input.value);
  });

  const linkKey = takeKeyFromUrl();
  if (linkKey) {
    input.value = linkKey;
    signIn(linkKey);
    return;
  }

  try {
    if (localStorage.getItem(STORAGE_KEY)) {
      location.replace(nextTarget());
      return;
    }
  } catch (_) {
    // Storage blocked: the form still works until it tries to save the key.
  }
})();
