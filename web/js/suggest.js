// Small "Suggest" pill and dialog on Game Hours pages.
// The wording and sending logic follow Herbarium's SuggestionComposer,
// SuggestionSender and SuggestionDialog. The note goes to the same Google Form
// through /api/suggest, which lets the page read a 401/403 answer and offer
// the pre-filled GitHub issue instead. Only the typed note and short
// diagnostics (page path, site version, browser) are sent.

(() => {
  'use strict';

  const FORM_ID = '1FAIpQLSc8Fl2pMr8MU01_jmqrjvhuI89sBXHnmMJLk-sS00uR9ErTiA';
  const ENTRY_ID = '1932994291';
  const REPO_URL = 'https://github.com/parth-soni-10/Game-Data';
  const MAX_CHARS = 2000;
  const SITE_VERSION = '2.19.0';
  const HELP_FORM = 'The note also carries the page path, site version and browser. It goes only when you tap Send.';
  const HELP_FALLBACK = 'This page sends the note as a GitHub issue. You need a GitHub account to post it. The note also carries the page path, site version and browser.';
  const SUCCESS = 'Thank you. Your note is on its way.';

  const core = {
    MAX_CHARS,
    REPO_URL,
    FORM_ID,
    ENTRY_ID,
    SITE_VERSION,

    message(text, diagnostics) {
      const note = String(text || '').trim().slice(0, MAX_CHARS);
      if (!String(diagnostics || '').trim()) return note;
      return `${note}\n\n---\n${diagnostics}`;
    },

    formUrl(formId) {
      return `https://docs.google.com/forms/d/e/${formId}/formResponse`;
    },

    formBody(entryId, bodyMessage) {
      return new URLSearchParams([[`entry.${entryId}`, bodyMessage]]).toString();
    },

    issueTitle(text) {
      const firstLine = String(text || '').trim().split(/\r?\n/)[0].slice(0, 60);
      return firstLine.trim() ? `Suggestion: ${firstLine}` : 'Suggestion';
    },

    issueUrl(title, text, diagnostics) {
      const params = new URLSearchParams({
        title,
        body: core.message(text, diagnostics),
      });
      return `${REPO_URL}/issues/new?${params.toString()}`;
    },

    diagnostics() {
      const path = (typeof window !== 'undefined' && window.location && window.location.pathname) || '/';
      const browser = (typeof navigator !== 'undefined' && navigator.userAgent) || 'unknown';
      return `Page ${path}\nSite ${SITE_VERSION}\nBrowser ${browser}`;
    },

    async sendNote(text, diagnostics, fetchImpl) {
      const request = fetchImpl || fetch;
      const body = core.formBody(ENTRY_ID, core.message(text, diagnostics));
      let response;
      try {
        response = await request('/api/suggest', {
          method: 'POST',
          headers: { 'Content-Type': 'application/x-www-form-urlencoded; charset=UTF-8' },
          body,
        });
      } catch (_) {
        return { ok: false, formClosed: false };
      }
      let data = null;
      try {
        data = await response.json();
      } catch (_) {
        data = null;
      }
      if (response.status === 401 || response.status === 403 || (data && data.formClosed)) {
        return { ok: false, formClosed: true };
      }
      if (!response.ok || !data || data.ok !== true) {
        return { ok: false, formClosed: false };
      }
      return { ok: true };
    },
  };

  if (typeof window !== 'undefined') window.GameHoursSuggest = core;

  if (typeof document === 'undefined' || !document.body || !document.createElement) return;
  if (document.getElementById('gh-suggest')) return;

  function make(tag, className, text) {
    const node = document.createElement(tag);
    if (className) node.className = className;
    if (text !== undefined) node.textContent = text;
    return node;
  }

  function build() {
    const root = make('div', 'suggest-widget');
    root.id = 'gh-suggest';

    const pill = make('button', 'suggest-pill', 'Suggest');
    pill.type = 'button';
    pill.setAttribute('aria-haspopup', 'dialog');
    pill.setAttribute('aria-controls', 'suggest-dialog');
    pill.setAttribute('aria-expanded', 'false');

    const toast = make('div', 'suggest-toast', SUCCESS);
    toast.setAttribute('role', 'status');
    toast.setAttribute('aria-live', 'polite');
    toast.hidden = true;

    const dialog = make('div', 'suggest-dialog');
    dialog.id = 'suggest-dialog';
    dialog.setAttribute('role', 'dialog');
    dialog.setAttribute('aria-modal', 'true');
    dialog.setAttribute('aria-labelledby', 'suggest-title');
    dialog.hidden = true;

    const backdrop = make('div', 'suggest-dialog__backdrop');
    const panel = make('div', 'suggest-dialog__panel');

    const head = make('div', 'suggest-dialog__head');
    const title = make('h2', 'suggest-dialog__title', 'Send a suggestion');
    title.id = 'suggest-title';
    const close = make('button', 'suggest-close', '×');
    close.type = 'button';
    close.setAttribute('aria-label', 'Close suggestion dialog');
    head.append(title, close);

    const label = make('label', 'sr-only', 'Your suggestion');
    label.htmlFor = 'suggest-text';

    const textarea = make('textarea', 'suggest-text');
    textarea.id = 'suggest-text';
    textarea.rows = 5;
    textarea.maxLength = MAX_CHARS;
    textarea.setAttribute('maxlength', String(MAX_CHARS));
    textarea.setAttribute('placeholder', 'What should be better? Plain words are fine.');
    textarea.setAttribute('aria-describedby', 'suggest-help');

    const help = make('p', 'suggest-help', HELP_FORM);
    help.id = 'suggest-help';

    const count = make('p', 'suggest-count');
    count.id = 'suggest-count';
    count.hidden = true;

    const error = make('p', 'suggest-error');
    error.id = 'suggest-error';
    error.setAttribute('role', 'alert');
    error.hidden = true;

    const actions = make('div', 'suggest-actions');
    const cancel = make('button', 'suggest-cancel', 'Cancel');
    cancel.type = 'button';
    const confirm = make('button', 'suggest-send', 'Send');
    confirm.type = 'button';
    actions.append(cancel, confirm);

    panel.append(head, label, textarea, help, count, error, actions);
    dialog.append(backdrop, panel);
    root.append(pill, toast, dialog);
    return { root, pill, toast, dialog, backdrop, panel, close, cancel, confirm, textarea, help, count, error, title };
  }

  const ui = build();
  const leaderboardFooter =
    typeof document.querySelector === 'function'
      ? document.querySelector('.leaderboard-public__footbar')
      : null;
  const pageFooter =
    typeof document.querySelector === 'function'
      ? document.querySelector('footer.site-footer, footer.recap-footer')
      : null;
  if (leaderboardFooter && leaderboardFooter.parentNode) {
    leaderboardFooter.parentNode.insertBefore(ui.root, leaderboardFooter);
  } else if (pageFooter && pageFooter.parentNode) {
    pageFooter.parentNode.insertBefore(ui.root, pageFooter);
  } else {
    document.body.appendChild(ui.root);
  }
  document.body.classList.add('has-suggest');

  let sending = false;
  let formClosed = false;
  let toastTimer = null;

  function shakeText() {
    if (!ui.textarea.classList) return;
    ui.textarea.classList.remove('is-shaking');
    if (typeof ui.textarea.offsetWidth === 'number') void ui.textarea.offsetWidth;
    ui.textarea.classList.add('is-shaking');
  }

  function showError(message) {
    ui.error.textContent = message;
    ui.error.hidden = false;
    shakeText();
  }

  function clearError() {
    ui.error.textContent = '';
    ui.error.hidden = true;
    if (ui.textarea.classList) ui.textarea.classList.remove('is-shaking');
  }

  function updateCount() {
    if (ui.textarea.value.length > 0) {
      ui.count.textContent = `${ui.textarea.value.length} of ${MAX_CHARS}`;
      ui.count.hidden = false;
    } else {
      ui.count.textContent = '';
      ui.count.hidden = true;
    }
  }

  function updateMode() {
    ui.confirm.textContent = sending ? 'Sending…' : (formClosed ? 'Open GitHub' : 'Send');
    ui.confirm.disabled = sending;
    ui.help.textContent = formClosed ? HELP_FALLBACK : HELP_FORM;
  }

  // Never stack two modals: if another modal dialog is open, stay closed.
  function anotherModalOpen() {
    if (typeof document.querySelectorAll !== 'function') return false;
    const modals = [...document.querySelectorAll('[role="dialog"][aria-modal="true"], [role="alertdialog"][aria-modal="true"]')];
    return modals.some((node) => node !== ui.dialog && !(typeof node.closest === 'function' && node.closest('[hidden]')));
  }

  function openDialog() {
    if (anotherModalOpen()) return;
    clearError();
    ui.dialog.hidden = false;
    ui.pill.setAttribute('aria-expanded', 'true');
    document.body.classList.add('suggest-dialog-open');
    ui.textarea.focus();
  }

  function closeDialog() {
    ui.dialog.hidden = true;
    ui.pill.setAttribute('aria-expanded', 'false');
    document.body.classList.remove('suggest-dialog-open');
    if (typeof ui.pill.focus === 'function') ui.pill.focus();
  }

  function openIssue(text) {
    const url = core.issueUrl(core.issueTitle(text), text, core.diagnostics());
    try {
      const win = window.open(url, '_blank');
      if (win) {
        try { win.opener = null; } catch (_) { /* ignored */ }
      } else if (window.location) {
        window.location.href = url;
      }
    } catch (_) {
      if (window.location) window.location.href = url;
    }
  }

  function showSuccess() {
    ui.toast.hidden = false;
    if (toastTimer) clearTimeout(toastTimer);
    toastTimer = setTimeout(() => {
      ui.toast.hidden = true;
      toastTimer = null;
    }, 6000);
  }

  async function confirmSend() {
    if (sending) return;
    const text = ui.textarea.value;
    if (text.trim().length < 3) {
      showError('A few words, please.');
      ui.textarea.focus();
      return;
    }
    if (formClosed) {
      openIssue(text);
      closeDialog();
      return;
    }
    sending = true;
    clearError();
    updateMode();
    const result = await core.sendNote(text, core.diagnostics());
    sending = false;
    if (result.ok) {
      closeDialog();
      ui.textarea.value = '';
      updateCount();
      updateMode();
      showSuccess();
    } else if (result.formClosed) {
      formClosed = true;
      updateMode();
      showError('The suggestion box is closed. Tap Open GitHub to send the note instead.');
    } else {
      updateMode();
      showError('The note did not go through. Check the connection and try again.');
    }
  }

  ui.pill.addEventListener('click', openDialog);
  ui.close.addEventListener('click', closeDialog);
  ui.cancel.addEventListener('click', closeDialog);
  ui.backdrop.addEventListener('click', closeDialog);
  ui.confirm.addEventListener('click', confirmSend);
  ui.textarea.addEventListener('input', () => {
    if (ui.textarea.value.length > MAX_CHARS) {
      ui.textarea.value = ui.textarea.value.slice(0, MAX_CHARS);
    }
    updateCount();
  });
  document.addEventListener('keydown', (event) => {
    if (ui.dialog.hidden) return;
    if (event.key === 'Escape') {
      event.preventDefault();
      closeDialog();
      return;
    }
    if (event.key === 'Tab') {
      const focusable = [ui.close, ui.textarea, ui.cancel, ui.confirm].filter(
        (node) => !node.disabled && !node.hidden,
      );
      if (!focusable.length) return;
      const first = focusable[0];
      const last = focusable[focusable.length - 1];
      const active = document.activeElement;
      if (event.shiftKey && active === first) {
        event.preventDefault();
        last.focus();
      } else if (!event.shiftKey && active === last) {
        event.preventDefault();
        first.focus();
      }
    }
  });

  updateMode();
  updateCount();
})();
