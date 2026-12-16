// Landing page: scroll reveals, the number ticks, the downloads counter and the film.
// If any request fails the counter stays hidden. A download never waits on it
// for more than 2.5 seconds. Every animation is skipped when the visitor asks
// for reduced motion.

(() => {
  'use strict';

  const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
  const canObserve = 'IntersectionObserver' in window && 'requestAnimationFrame' in window;

  // Reveal sections on scroll, only when the visitor allows motion.
  if (!reduceMotion.matches && canObserve) {
    const items = document.querySelectorAll('[data-reveal]');
    if (items.length) {
      for (const el of items) el.classList.add('reveal');
      const observer = new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            if (entry.isIntersecting) {
              entry.target.classList.add('is-in');
              observer.unobserve(entry.target);
            }
          }
        },
        { rootMargin: '0px 0px -8% 0px' },
      );
      for (const el of items) observer.observe(el);
    }
  }

  // The three facts count up from zero the first time the section is seen.
  // The final numbers are already in the HTML, so this only animates them.
  const facts = document.querySelector('.facts');
  const ticks = facts ? facts.querySelectorAll('.tick') : [];
  if (facts && ticks.length && !reduceMotion.matches && canObserve) {
    let started = false;
    const run = () => {
      if (started) return;
      started = true;
      for (const el of ticks) {
        const to = Number(el.dataset.to);
        if (!Number.isFinite(to) || to <= 1) continue;
        const start = performance.now();
        const duration = 750;
        const step = (now) => {
          const t = Math.min(1, (now - start) / duration);
          const eased = 1 - Math.pow(1 - t, 3);
          el.textContent = String(Math.round(to * eased));
          if (t < 1) requestAnimationFrame(step);
          else el.textContent = String(to);
        };
        requestAnimationFrame(step);
      }
    };
    const tickObserver = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (entry.isIntersecting) {
            run();
            tickObserver.disconnect();
          }
        }
      },
      { threshold: 0.25 },
    );
    tickObserver.observe(facts);
  }

  // The film: looped, with sound, and started only by the Play button or a click
  // on the picture. The button stays usable as Pause while it plays.
  const film = document.getElementById('film');
  if (film) {
    const video = film.querySelector('video');
    const button = document.getElementById('film-btn');
    const label = button ? button.querySelector('.film__btn-text') : null;
    const setState = (playing) => {
      if (!button || !label) return;
      button.dataset.state = playing ? 'playing' : 'paused';
      label.textContent = playing ? 'Pause' : 'Play';
      button.setAttribute('aria-label', playing ? 'Pause the Game Hours video' : 'Play the Game Hours video');
    };
    const fail = () => {
      if (!button || !label) return;
      setState(false);
      label.textContent = 'Video unavailable';
      button.disabled = true;
    };
    const toggle = () => {
      if (!video || button.disabled) return;
      if (video.paused) {
        const played = video.play();
        if (played && typeof played.catch === 'function') played.catch(fail);
      } else {
        video.pause();
      }
    };
    if (video && button && label) {
      setState(false);
      button.addEventListener('click', toggle);
      video.addEventListener('click', toggle);
      video.addEventListener('play', () => setState(true));
      video.addEventListener('pause', () => setState(false));
      video.addEventListener('error', fail);
      const source = video.querySelector('source');
      if (source) source.addEventListener('error', fail);
    }
  }

  const button = document.getElementById('download');
  const counter = document.getElementById('download-count');
  if (!button || !counter) return;

  const numberFormat = new Intl.NumberFormat();
  let known = null;
  let tickFrame = 0;

  function counterText(value) {
    return value === 1 ? '1 download' : `${numberFormat.format(value)} downloads`;
  }

  function paint(value) {
    counter.textContent = counterText(value);
  }

  // Count from the last shown value to the new one. The first value counts up
  // from zero. Reduced motion prints the number straight away.
  function show(value, instant) {
    if (!Number.isFinite(value) || value < 0) return;
    const from = known === null ? 0 : known;
    known = value;
    counter.hidden = false;
    cancelAnimationFrame(tickFrame);
    if (instant || reduceMotion.matches || from === value || !('requestAnimationFrame' in window)) {
      paint(value);
      return;
    }
    const start = performance.now();
    const duration = 650;
    const step = (now) => {
      const t = Math.min(1, (now - start) / duration);
      const eased = 1 - Math.pow(1 - t, 3);
      paint(Math.round(from + (value - from) * eased));
      if (t < 1) tickFrame = requestAnimationFrame(step);
      else paint(value);
    };
    tickFrame = requestAnimationFrame(step);
  }

  async function requestCount(method, timeoutMs) {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), timeoutMs);
    try {
      const res = await fetch('/api/downloads', {
        method,
        headers: { accept: 'application/json' },
        signal: controller.signal,
      });
      if (!res.ok) throw new Error(`status ${res.status}`);
      const data = await res.json();
      const value = Number(data && data.downloads);
      if (!Number.isFinite(value) || value < 0) throw new Error('bad value');
      return value;
    } finally {
      clearTimeout(timer);
    }
  }

  // Only the newest answer is shown: an earlier GET must not overwrite the
  // total that a download click just returned.
  let newestRequest = 0;
  function refresh(method, timeoutMs) {
    const request = ++newestRequest;
    return requestCount(method, timeoutMs)
      .then((value) => { if (request === newestRequest) show(value); })
      .catch(() => { if (known === null) counter.hidden = true; });
  }

  // First read of the total. Read only: it does not add a download.
  refresh('GET', 4000);

  let downloadBusy = false;
  button.addEventListener('click', (event) => {
    // Let ctrl, cmd, shift and middle clicks open the plain link.
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return;
    event.preventDefault();
    if (downloadBusy) return;
    downloadBusy = true;

    const href = button.href;
    const text = button.querySelector('.btn__text');
    const restLabel = text.textContent;
    let started = false;

    const startDownload = () => {
      if (started) return;
      started = true;
      downloadBusy = false;
      text.textContent = restLabel;
      button.classList.remove('is-busy');
      button.removeAttribute('aria-busy');
      button.removeAttribute('aria-disabled');
      const link = document.createElement('a');
      link.href = href;
      link.setAttribute('download', '');
      document.body.appendChild(link);
      link.click();
      link.remove();
    };

    button.classList.add('is-busy');
    button.setAttribute('aria-busy', 'true');
    button.setAttribute('aria-disabled', 'true');
    text.textContent = 'Starting download…';

    refresh('POST', 2500).finally(startDownload);
  });
})();
