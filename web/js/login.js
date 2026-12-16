// Sign in: checks the key against /api/summary, keeps it in this browser only
// (localStorage) and goes to the dashboard. Never waits longer than 12 seconds.

(() => {
  'use strict';

  const STORAGE_KEY = 'gamehours.key';
  const TIMEOUT_MS = 12000;

  const form = document.getElementById('login-form');
  if (!form) return;

  const input = document.getElementById('key');
  const submit = document.getElementById('submit');
  const label = submit.querySelector('.btn__text');
  const error = document.getElementById('key-error');
  const restLabel = label.textContent;

  try {
    if (localStorage.getItem(STORAGE_KEY)) {
      location.replace('dashboard.html');
      return;
    }
  } catch (_) {
    // Storage blocked: the form still works until it tries to save the key.
  }

  function setError(message) {
    if (message) {
      error.textContent = message;
      error.hidden = false;
      input.setAttribute('aria-invalid', 'true');
      input.focus();
    } else {
      error.textContent = '';
      error.hidden = true;
      input.removeAttribute('aria-invalid');
    }
  }

  function setBusy(busy) {
    submit.disabled = busy;
    input.readOnly = busy;
    submit.setAttribute('aria-busy', busy ? 'true' : 'false');
    label.textContent = busy ? 'Checking…' : restLabel;
  }

  form.addEventListener('submit', async (event) => {
    event.preventDefault();
    const key = input.value.trim();
    if (!key) {
      setError('Type your key or short phrase.');
      return;
    }
    setError('');
    setBusy(true);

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
        setError('That key did not work. Check it and try again.');
        return;
      }
      if (!res.ok) {
        setError('Could not check the key right now. Try again in a moment.');
        return;
      }
      try {
        localStorage.setItem(STORAGE_KEY, key);
      } catch (_) {
        setError('This browser would not save your key. Allow site data for this page and try again.');
        return;
      }
      location.assign('dashboard.html');
    } catch (_) {
      setError('Could not reach Game Hours. Check your connection and try again.');
    } finally {
      clearTimeout(timer);
      setBusy(false);
    }
  });
})();
