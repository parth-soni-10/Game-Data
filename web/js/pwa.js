// App shell updates: registers the service worker, asks it to check for a new
// version when the page is seen again or the connection returns, and reloads
// the page once when a new worker takes over. Values in an open form are kept
// across that reload with sessionStorage.

(() => {
  'use strict';

  const FORM_KEY = 'gamehours.open-form';

  function storage() {
    try {
      return window.sessionStorage;
    } catch (_) {
      return null;
    }
  }

  function fieldKey(el) {
    if (el.id) return { id: el.id };
    if (el.name) return { name: el.name };
    return null;
  }

  function isSecretField(el, type) {
    if (type === 'password') return true;
    const auto = String(el.autocomplete || '').toLowerCase();
    if (auto === 'current-password' || auto === 'new-password' || auto === 'one-time-code') {
      return true;
    }
    const label = `${el.id || ''} ${el.name || ''}`.toLowerCase();
    return /(^|[-_\s])(key|password|passwd|secret|token|otp)([-_\s]|$)/.test(label);
  }

  function saveOpenForm() {
    const store = storage();
    if (!store) return;
    const fields = [];
    for (const el of document.querySelectorAll('input, textarea, select')) {
      const key = fieldKey(el);
      if (!key) continue;
      const type = String(el.type || '').toLowerCase();
      if (isSecretField(el, type)) continue;
      if (
        type === 'submit' ||
        type === 'button' ||
        type === 'reset' ||
        type === 'file' ||
        type === 'hidden'
      ) {
        continue;
      }
      const entry = { ...key, type };
      if (type === 'checkbox' || type === 'radio') {
        if (!el.checked) continue;
        entry.checked = true;
      } else {
        if (!el.value) continue;
        entry.value = el.value;
      }
      if (document.activeElement === el) {
        entry.focused = true;
        if (typeof el.selectionStart === 'number') entry.selectionStart = el.selectionStart;
        if (typeof el.selectionEnd === 'number') entry.selectionEnd = el.selectionEnd;
      }
      fields.push(entry);
    }
    try {
      if (fields.length) store.setItem(FORM_KEY, JSON.stringify(fields));
      else store.removeItem(FORM_KEY);
    } catch (_) {
      // Storage blocked: nothing to save.
    }
  }

  function findField(entry) {
    for (const el of document.querySelectorAll('input, textarea, select')) {
      if (entry.id && el.id === entry.id) return el;
      if (!entry.id && entry.name && el.name === entry.name) return el;
    }
    return null;
  }

  function restoreOpenForm() {
    const store = storage();
    if (!store) return;
    let raw = null;
    try {
      raw = store.getItem(FORM_KEY);
      store.removeItem(FORM_KEY);
    } catch (_) {
      return;
    }
    if (!raw) return;
    let fields;
    try {
      fields = JSON.parse(raw);
    } catch (_) {
      return;
    }
    if (!Array.isArray(fields)) return;
    for (const entry of fields) {
      if (!entry || typeof entry !== 'object') continue;
      const el = findField(entry);
      if (!el) continue;
      if (entry.type === 'checkbox' || entry.type === 'radio') {
        el.checked = true;
      } else if (typeof entry.value === 'string') {
        el.value = entry.value;
      }
      if (entry.focused) {
        if (typeof el.focus === 'function') el.focus();
        if (
          typeof el.setSelectionRange === 'function' &&
          Number.isInteger(entry.selectionStart) &&
          Number.isInteger(entry.selectionEnd)
        ) {
          try {
            el.setSelectionRange(entry.selectionStart, entry.selectionEnd);
          } catch (_) {
            // Some input types do not support a selection range.
          }
        }
      }
    }
  }

  restoreOpenForm();

  if (!('serviceWorker' in navigator)) return;

  const hadController = Boolean(navigator.serviceWorker.controller);
  let reloading = false;

  navigator.serviceWorker.addEventListener('controllerchange', () => {
    // The first visit has no old page to replace, so only a takeover reloads.
    if (!hadController || reloading) return;
    reloading = true;
    saveOpenForm();
    location.reload();
  });

  function activateWaiting(registration) {
    if (registration.waiting) registration.waiting.postMessage({ type: 'SKIP_WAITING' });
    registration.addEventListener('updatefound', () => {
      const worker = registration.installing;
      if (!worker) return;
      worker.addEventListener('statechange', () => {
        if (worker.state === 'installed' && navigator.serviceWorker.controller) {
          worker.postMessage({ type: 'SKIP_WAITING' });
        }
      });
    });
  }

  window.addEventListener('load', () => {
    navigator.serviceWorker
      .register('/sw.js', { scope: '/', updateViaCache: 'none' })
      .then((registration) => {
        activateWaiting(registration);
        const check = () => {
          if (document.visibilityState === 'visible') registration.update().catch(() => {});
        };
        document.addEventListener('visibilitychange', check);
        window.addEventListener('online', check);
        setInterval(check, 30 * 60 * 1000);
      })
      .catch(() => {});
  });
})();
