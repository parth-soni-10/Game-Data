// Controller and TV full-screen view for the dashboard.
//
// Works with keyboard (arrows, Enter, Escape, T) and a gamepad (D-pad, A/B,
// Start). The pure helpers are exported for tests; DOM wiring only runs in a
// browser. All numbers come from /api/summary for the signed-in key.
import { tvSlides } from './insights-model.js';

const KEY = 'gamehours.key';

export function nextSlide(current, delta, total) {
  if (!Number.isFinite(total) || total <= 0) return 0;
  const step = Math.trunc(delta);
  return ((Math.trunc(current) + step) % total + total) % total;
}

// Turns one gamepad snapshot into an action name. `previous` is the previous
// button state so a held button does not repeat every animation frame.
export function gamepadAction(pad, previous = {}) {
  if (!pad || !Array.isArray(pad.buttons)) return null;
  const pressed = (index) => {
    const button = pad.buttons[index];
    if (!button) return false;
    return typeof button === 'object' ? button.pressed === true : button > 0.5;
  };
  const fresh = (index) => pressed(index) && !previous[index];
  if (fresh(9)) return 'toggle';
  if (fresh(12) || fresh(14)) return 'prev';
  if (fresh(13) || fresh(15)) return 'next';
  if (fresh(0)) return 'next';
  if (fresh(1)) return 'prev';
  const axisX = Array.isArray(pad.axes) ? Number(pad.axes[0]) || 0 : 0;
  if (axisX < -0.6 && !(previous.axisX < -0.6)) return 'prev';
  if (axisX > 0.6 && !(previous.axisX > 0.6)) return 'next';
  return null;
}

export function tvSlidesFromSummary(summary) {
  return tvSlides(summary);
}

function initTvMode() {
  const overlay = document.getElementById('tv-mode');
  const button = document.getElementById('tv-toggle');
  if (!overlay) return;
  let slides = [];
  let index = 0;
  let open = false;
  let loading = false;

  const canvas = overlay.querySelector('#tv-canvas');
  const kicker = overlay.querySelector('#tv-kicker');
  const title = overlay.querySelector('#tv-title');
  const body = overlay.querySelector('#tv-body');
  const counter = overlay.querySelector('#tv-counter');

  function draw() {
    if (!canvas) return;
    if (loading) {
      kicker.textContent = 'Game Hours';
      title.textContent = 'Loading your real play time…';
      body.textContent = '';
      counter.textContent = '';
      return;
    }
    if (!slides.length) {
      kicker.textContent = 'Game Hours';
      title.textContent = 'No play time yet';
      body.textContent = 'Play a game and open TV mode again.';
      counter.textContent = '';
      return;
    }
    const slide = slides[index];
    kicker.textContent = slide.kicker;
    title.textContent = slide.title;
    body.textContent = slide.body;
    counter.textContent = `${index + 1} / ${slides.length}`;
  }

  async function loadSlides() {
    loading = true;
    draw();
    let key = '';
    try { key = localStorage.getItem(KEY) || ''; } catch (_) { key = ''; }
    try {
      const res = await fetch('/api/summary', {
        method: 'POST',
        headers: { 'content-type': 'application/json', accept: 'application/json' },
        body: JSON.stringify({
          key,
          tzOffset: new Date().getTimezoneOffset(),
          timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone || '',
        }),
      });
      if (!res.ok) throw new Error('summary failed');
      slides = tvSlidesFromSummary(await res.json());
    } catch (_) {
      slides = [];
    }
    loading = false;
    index = 0;
    draw();
  }

  function setOpen(next) {
    open = next;
    overlay.hidden = !open;
    document.body.classList.toggle('tv-open', open);
    if (button) button.setAttribute('aria-pressed', String(open));
    if (open) {
      loadSlides();
      if (canvas && typeof canvas.focus === 'function') canvas.focus();
    }
  }

  function move(delta) {
    if (!slides.length) return;
    index = nextSlide(index, delta, slides.length);
    draw();
  }

  if (button) button.addEventListener('click', () => setOpen(!open));
  if (overlay) overlay.addEventListener('click', (event) => {
    if (event.target === overlay || event.target === canvas) move(1);
  });
  document.addEventListener('keydown', (event) => {
    const key = event.key;
    if (key === 't' || key === 'T') {
      if (event.target && /^(INPUT|TEXTAREA|SELECT)$/.test(event.target.tagName)) return;
      event.preventDefault();
      setOpen(!open);
      return;
    }
    if (!open) return;
    if (key === 'Escape' || key === 'Backspace') { event.preventDefault(); setOpen(false); }
    else if (key === 'ArrowRight' || key === 'ArrowDown' || key === ' ' || key === 'Enter') { event.preventDefault(); move(1); }
    else if (key === 'ArrowLeft' || key === 'ArrowUp') { event.preventDefault(); move(-1); }
  });

  let previous = { axisX: 0 };
  function pollGamepads() {
    const pads = typeof navigator.getGamepads === 'function' ? navigator.getGamepads() : [];
    for (const pad of pads) {
      if (!pad) continue;
      const action = gamepadAction(pad, previous);
      if (action === 'toggle') setOpen(!open);
      else if (open && action === 'next') move(1);
      else if (open && action === 'prev') move(-1);
      const state = {};
      (pad.buttons || []).forEach((b, i) => { state[i] = b && b.pressed; });
      const axisX = Number(pad.axes && pad.axes[0]) || 0;
      previous = Object.assign(state, { axisX });
    }
    if (typeof requestAnimationFrame === 'function') requestAnimationFrame(pollGamepads);
  }
  if (typeof navigator !== 'undefined' && typeof navigator.getGamepads === 'function'
    && typeof requestAnimationFrame === 'function') {
    requestAnimationFrame(pollGamepads);
  }
}

if (typeof document !== 'undefined') {
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', initTvMode);
  else initTvMode();
}
