// /wrapped page: build one signed-in user's 2026 wrapped from their real
// sessions, or open a wrapped from a share link (#s=...). With no key and no
// share link the page shows a clearly marked preview. The film plays in the
// browser and can be saved as a clip, saved as a still or shared as a link.
// Nothing is published: a share link carries the wrapped data in its fragment,
// which the server never receives.

import {
  WRAPPED_DURATION,
  WRAPPED_YEAR,
  decodeWrappedShare,
  sentenceText,
  shortDuration,
  wrappedFileBase,
  wrappedFromSummary,
  wrappedPreview,
  wrappedShareText,
  wrappedShareUrl,
  wrappedStats,
  wrappedText,
} from './wrapped-data.js';
import {
  clipSupport,
  createWrappedFilm,
  ready,
  recordWrappedClip,
  stillBlob,
} from './wrapped-film.js';

const STORAGE_KEY = 'gamehours.key';
const TIMEOUT_MS = 15000;

const els = {
  root: document.getElementById('main'),
  lead: document.getElementById('wrapped-lead'),
  tag: document.getElementById('wrapped-tag'),
  stage: document.getElementById('wrapped-stage'),
  canvas: document.getElementById('wrapped-canvas'),
  play: document.getElementById('wrapped-play'),
  playLabel: document.querySelector('#wrapped-play .btn__text'),
  saveVideo: document.getElementById('wrapped-save-video'),
  saveStill: document.getElementById('wrapped-save-still'),
  copyLink: document.getElementById('wrapped-copy-link'),
  share: document.getElementById('wrapped-share'),
  linkBox: document.getElementById('wrapped-link'),
  actions: document.getElementById('wrapped-actions'),
  format: document.getElementById('wrapped-format'),
  note: document.getElementById('wrapped-note'),
  status: document.getElementById('wrapped-status'),
  transcript: document.getElementById('wrapped-text'),
  source: document.getElementById('wrapped-source'),
  signin: document.getElementById('wrapped-signin'),
  signinLink: document.getElementById('wrapped-cta'),
  signinNote: document.getElementById('wrapped-signin-note'),
  retry: document.getElementById('wrapped-retry'),
};

const reduceMotion = window.matchMedia ? window.matchMedia('(prefers-reduced-motion: reduce)') : { matches: false };

let key = readKey();
let current = null;
let source = '';
let film = null;
let recording = false;
let played = false;
let requestId = 0;

function readKey() {
  try {
    return localStorage.getItem(STORAGE_KEY) || '';
  } catch (_) {
    return '';
  }
}

function clearKey() {
  try {
    localStorage.removeItem(STORAGE_KEY);
  } catch (_) {
    // Storage blocked: nothing to clear.
  }
}

function say(message) {
  if (els.status) els.status.textContent = message || '';
}

function setText(node, text) {
  if (node) node.textContent = text || '';
}

function show(node, visible) {
  if (node) node.hidden = !visible;
}

function setBusy(busy) {
  for (const button of [els.play, els.saveStill, els.copyLink, els.share]) {
    if (button) button.disabled = busy;
  }
  if (els.saveVideo) els.saveVideo.disabled = busy || !clipSupport();
}

function setPlayLabel(label) {
  if (els.playLabel) els.playLabel.textContent = label;
}

function downloadBlob(blob, name) {
  const url = URL.createObjectURL(blob);
  const link = document.createElement('a');
  link.href = url;
  link.download = name;
  document.body.appendChild(link);
  link.click();
  link.remove();
  setTimeout(() => URL.revokeObjectURL(url), 1500);
}

function updatePlayState(info) {
  const ended = played && info.time >= WRAPPED_DURATION - 0.05 && !info.playing;
  setPlayLabel(info.playing ? 'Pause' : ended ? 'Replay' : 'Play');
  if (els.play) els.play.setAttribute('aria-pressed', info.playing ? 'true' : 'false');
}

function describeFilm() {
  if (!current || !els.canvas) return;
  const stats = wrappedStats(current).map((stat) => `${stat.spoken}: ${stat.value}`).join('. ');
  const total = shortDuration(current.totalSeconds);
  els.canvas.setAttribute('aria-label', `${current.preview ? 'Preview with sample data' : `${current.year} wrapped film`}: ${total} in ${current.year}. ${sentenceText(current)} ${stats}.`);
}

// ---------- states ----------

function resetView() {
  if (film) film.pause();
  film = null;
  played = false;
  current = null;
  setText(els.transcript, '');
  show(els.actions, false);
  show(els.signin, false);
  show(els.retry, false);
  show(els.linkBox, false);
  show(els.stage, false);
  if (els.root) els.root.dataset.state = 'loading';
}

function showSignIn(label, note) {
  show(els.signin, true);
  if (els.signinLink) {
    els.signinLink.setAttribute('href', '/login?next=wrapped');
    const text = els.signinLink.querySelector('.btn__text');
    if (text) text.textContent = label;
  }
  setText(els.signinNote, note);
}

function showPreview() {
  resetView();
  source = 'preview';
  if (els.root) els.root.dataset.state = 'preview';
  setText(els.lead, 'This is a preview with sample data. Sign in with the key from the app to watch your own 2026 wrapped, built only from your real sessions.');
  setText(els.source, 'Preview only. The sample numbers above are not a real player\'s data.');
  showSignIn('Sign in for your 2026 wrapped', 'Your key stays in this browser. You can open the wrapped as often as you like.');
  setText(els.status, '');
  render(wrappedPreview(), 'preview');
}

function showEmpty() {
  resetView();
  source = 'empty';
  if (els.root) els.root.dataset.state = 'empty';
  setText(els.lead, 'No 2026 play time yet.');
  setText(els.source, 'A wrapped needs at least one recorded session between 1 January and 31 December 2026.');
  say('Game Hours has no 2026 sessions for this key yet. Nothing is shown when there is nothing real to count.');
  show(els.retry, true);
  if (els.signinLink) {
    show(els.signin, true);
    els.signinLink.setAttribute('href', '/dashboard');
    const text = els.signinLink.querySelector('.btn__text');
    if (text) text.textContent = 'Open your dashboard';
    setText(els.signinNote, 'Play a game on PC or add a session by hand, then come back.');
  }
}

function showError(message, options = {}) {
  resetView();
  source = 'error';
  if (els.root) els.root.dataset.state = 'error';
  setText(els.lead, options.lead || 'Your 2026 wrapped could not load.');
  setText(els.source, '');
  say(message);
  show(els.retry, options.retry !== false);
  if (options.signIn) showSignIn('Sign in again', 'Sign in with the key from the app.');
}

function render(data, from) {
  current = data;
  source = from;
  const preview = data.preview === true;
  if (els.root) els.root.dataset.state = from === 'preview' ? 'preview' : from === 'shared' ? 'shared' : 'data';
  show(els.stage, true);
  show(els.actions, true);
  show(els.retry, false);

  if (els.tag) els.tag.textContent = preview ? 'Preview · sample data' : from === 'shared' ? `Shared ${data.year} wrapped` : `Your ${data.year} wrapped`;
  if (from === 'shared') {
    setText(els.lead, 'A wrapped its player shared with this link. Every number comes from their real 2026 sessions, 1 January to 31 December 2026.');
    setText(els.source, 'Shared link. The numbers travel in the link itself after the #; the Game Hours server never sees them.');
  } else if (from === 'key') {
    setText(els.lead, 'Every number here comes from your real 2026 sessions, 1 January to 31 December 2026.');
    setText(els.source, 'Built from your sessions stored in Game Hours for 2026. Nothing is published unless you share the link.');
  }

  setText(els.transcript, wrappedText(data));
  describeFilm();

  const support = clipSupport();
  if (support) {
    setText(els.format, `Video clips save as ${support.label} in this browser. Recording plays the ${WRAPPED_DURATION}-second film once in real time, so keep this tab open.`);
  } else {
    setText(els.format, 'This browser cannot record a video clip. Save the still image or share the link instead.');
  }
  if (els.saveVideo) els.saveVideo.disabled = !support;
  show(els.share, typeof navigator.share === 'function');

  // Create the film controller after the fonts are ready so the first frame
  // and any saved clip use the brand typefaces.
  ready.then(() => {
    if (current !== data) return;
    film = createWrappedFilm(els.canvas, data);
    film.onState(updatePlayState);
    film.onEnd(() => say('Finished. Save the clip, save the still or copy the share link.'));
    if (reduceMotion.matches) {
      film.showStill();
      say('Still frame shown because reduced motion is on. Press Play to watch the film.');
    } else {
      say(`Playing your ${data.year} wrapped.`);
      played = true;
      film.play({ from: 0, loop: false });
    }
    setBusy(false);
  });
}

// ---------- signed-in data ----------

async function loadSummary() {
  const id = ++requestId;
  resetView();
  if (els.root) els.root.dataset.state = 'loading';
  setText(els.lead, 'Building your 2026 wrapped from your sessions…');
  setText(els.source, '');
  say('Loading your 2026 sessions…');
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
        anchor: `${WRAPPED_YEAR}-12-31`,
      }),
      signal: controller.signal,
    });
    if (id !== requestId) return;
    if (res.status === 401) {
      clearKey();
      key = '';
      showError('That key did not work. Sign in again to see your wrapped.', {
        lead: 'That key did not work.',
        retry: false,
        signIn: true,
      });
      return;
    }
    if (!res.ok) throw new Error(`status ${res.status}`);
    const summary = await res.json();
    if (id !== requestId) return;
    const result = wrappedFromSummary(summary);
    if (result.state === 'ok') {
      render(result.data, 'key');
    } else if (result.state === 'empty') {
      showEmpty();
    } else {
      showError('The recap for 2026 could not be read from this account.', { lead: 'Your 2026 wrapped is not available right now.' });
    }
  } catch (_) {
    if (id !== requestId) return;
    showError('Could not load your wrapped. Check your connection, then try again.', {
      lead: 'Could not load your 2026 wrapped.',
      retry: true,
    });
  } finally {
    clearTimeout(timer);
  }
}

// ---------- controls ----------

function shareUrl() {
  return current ? wrappedShareUrl(current, location.origin) : '';
}

async function copyShareLink() {
  const url = shareUrl();
  if (!url) return;
  try {
    await navigator.clipboard.writeText(url);
    say('Share link copied. It carries your wrapped numbers after the #; the server never sees them. Anyone with the link can open it.');
    show(els.linkBox, false);
  } catch (_) {
    if (els.linkBox) {
      els.linkBox.value = url;
      show(els.linkBox, true);
      els.linkBox.focus();
      els.linkBox.select();
    }
    say('Copy the share link from the box below.');
  }
}

if (els.play) {
  els.play.addEventListener('click', () => {
    if (!film) return;
    if (film.playing) {
      film.pause();
      say('Paused. Press Play to continue.');
    } else {
      played = true;
      film.play({ from: film.time >= WRAPPED_DURATION ? 0 : undefined, loop: false });
      say(`Playing your ${current ? current.year : WRAPPED_YEAR} wrapped.`);
    }
  });
}

if (els.saveStill) {
  els.saveStill.addEventListener('click', async () => {
    if (!current || !film) return;
    if (film.playing) film.pause();
    film.showStill();
    const base = wrappedFileBase(current);
    const blob = await stillBlob(els.canvas);
    if (blob) {
      downloadBlob(blob, `${base}.png`);
      say(`Saved ${base}.png.`);
    } else if (typeof els.canvas.toDataURL === 'function') {
      const link = document.createElement('a');
      link.href = els.canvas.toDataURL('image/png');
      link.download = `${base}.png`;
      document.body.appendChild(link);
      link.click();
      link.remove();
      say(`Saved ${base}.png.`);
    } else {
      say('This browser could not save the still image.');
    }
  });
}

if (els.saveVideo) {
  els.saveVideo.addEventListener('click', async () => {
    if (!current || recording) return;
    if (!clipSupport()) {
      say('This browser cannot record a video clip. Save the still image instead.');
      return;
    }
    if (film) film.pause();
    recording = true;
    setBusy(true);
    const base = wrappedFileBase(current);
    try {
      const result = await recordWrappedClip(els.canvas, current, {
        onProgress: (part) => say(`Recording the clip… ${Math.round(part * 100)}%`),
      });
      downloadBlob(result.blob, `${base}.${result.ext}`);
      say(`Saved ${base}.${result.ext}.`);
    } catch (error) {
      say(error && error.message === 'unsupported'
        ? 'This browser cannot record a video clip. Save the still image instead.'
        : 'The clip could not be saved. Try again.');
    } finally {
      recording = false;
      setBusy(false);
      if (film) film.showStill();
    }
  });
}

if (els.copyLink) {
  els.copyLink.addEventListener('click', copyShareLink);
}

if (els.share) {
  els.share.addEventListener('click', async () => {
    const url = shareUrl();
    if (!url) return;
    try {
      await navigator.share({
        title: `Game Hours ${current.year} wrapped`,
        text: wrappedShareText(current, ''),
        url,
      });
      say('Shared.');
    } catch (error) {
      if (error && error.name === 'AbortError') return;
      await copyShareLink();
    }
  });
}

if (els.retry) {
  els.retry.addEventListener('click', () => {
    if (key) loadSummary();
    else init();
  });
}

if (typeof reduceMotion.addEventListener === 'function') {
  reduceMotion.addEventListener('change', () => {
    if (!film) return;
    if (reduceMotion.matches) {
      film.showStill();
      say('Still frame shown because reduced motion is on.');
    }
  });
}

// ---------- boot ----------

function init() {
  const hash = new URLSearchParams(String(location.hash || '').replace(/^#/, ''));
  const code = hash.get('s');
  if (code) {
    const shared = decodeWrappedShare(code);
    if (shared) {
      resetView();
      if (els.root) els.root.dataset.state = 'shared';
      render(shared, 'shared');
      return;
    }
    resetView();
    showError('This share link is not valid or was cut short. Ask for a new link, or open /wrapped without the link to see the preview.', {
      lead: 'That share link did not work.',
      retry: false,
    });
    return;
  }
  if (key) {
    loadSummary();
    return;
  }
  showPreview();
}

// A pasted share link can change only the hash in the same tab.
window.addEventListener('hashchange', () => {
  requestId += 1;
  init();
});

setBusy(false);
init();
