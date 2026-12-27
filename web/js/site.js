// Landing page: the number ticks, the downloads counter and the film.
// The download link starts at once. The click count is sent in the background
// and the counter says unavailable if that request fails. The release line
// reads the latest GitHub release and says unavailable if that request fails.
// Every animation is skipped when the visitor asks for reduced motion.

(() => {
  'use strict';

  const reduceMotion = window.matchMedia('(prefers-reduced-motion: reduce)');
  const canObserve = 'IntersectionObserver' in window && 'requestAnimationFrame' in window;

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
      button.setAttribute('aria-label', 'Video unavailable');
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

  // FAQ accordion: one answer open at a time. Without JavaScript every answer
  // stays visible in the page; this only hides the closed ones and keeps the
  // button state in step. The chevron turns when motion is allowed.
  const accordions = document.querySelectorAll('[data-accordion]');
  for (const accordion of accordions) {
    const triggers = [...accordion.querySelectorAll('.faq__trigger')];
    const setOpen = (trigger, open) => {
      const panelId = trigger.getAttribute('aria-controls');
      const panel = panelId ? document.getElementById(panelId) : null;
      trigger.setAttribute('aria-expanded', open ? 'true' : 'false');
      if (panel) panel.hidden = !open;
    };
    for (const trigger of triggers) {
      setOpen(trigger, trigger.getAttribute('aria-expanded') === 'true');
      trigger.addEventListener('click', () => {
        const isOpen = trigger.getAttribute('aria-expanded') === 'true';
        for (const other of triggers) setOpen(other, other === trigger ? !isOpen : false);
      });
    }
  }

  const releaseInfo = document.getElementById('release-info');
  let releaseDateFormat = null;
  // The deploy bakes a real release line into the HTML. It stays in place when
  // /api/release fails, so the line never reads "unavailable".
  const bakedRelease = releaseInfo ? releaseInfo.textContent.trim() : '';
  const releaseUnavailable = 'Version: unavailable · Release date: unavailable · Signature: not stated';

  function formatReleaseDate(value) {
    if (!value) return null;
    const date = new Date(value);
    if (Number.isNaN(date.getTime())) return null;
    if (!releaseDateFormat) {
      releaseDateFormat = new Intl.DateTimeFormat('en-GB', {
        day: 'numeric',
        month: 'short',
        year: 'numeric',
        timeZone: 'UTC',
      });
    }
    return releaseDateFormat.format(date);
  }

  function releaseSignature(body) {
    const match = String(body || '').match(/\bCode signature:\s*(signed|unsigned)\b/i);
    return match ? match[1].toLowerCase() : 'not stated';
  }

  function releaseText(data) {
    if (!data || typeof data !== 'object') return null;
    const tag = typeof data.tag_name === 'string' && data.tag_name.trim() ? data.tag_name.trim() : null;
    const date = formatReleaseDate(data.published_at);
    if (!tag || !date) return null;
    return `Version: ${tag} · Release date: ${date} · Signature: ${releaseSignature(data.body)}`;
  }

  // Keep each release item with its trailing dot in one unbreakable span, so a
  // narrow screen never leaves a dot alone or splits a label from its value.
  function renderRelease(text) {
    if (!releaseInfo) return;
    const value = String(text || '').trim();
    if (!value) return;
    const parts = value.split(/\s+·\s+/).filter(Boolean);
    const canBuild = parts.length > 1
      && typeof document.createElement === 'function'
      && typeof document.createTextNode === 'function'
      && typeof releaseInfo.append === 'function';
    if (!canBuild) {
      releaseInfo.textContent = value;
      return;
    }
    const nodes = [];
    parts.forEach((part, index) => {
      const item = document.createElement('span');
      item.className = 'hero__release-item';
      item.textContent = part;
      if (index < parts.length - 1) {
        const separator = document.createElement('span');
        separator.className = 'hero__release-sep';
        separator.setAttribute('aria-hidden', 'true');
        separator.textContent = ' ·';
        item.appendChild(separator);
      }
      nodes.push(item);
      if (index < parts.length - 1) nodes.push(document.createTextNode(' '));
    });
    releaseInfo.textContent = '';
    releaseInfo.append(...nodes);
  }

  // The deploy usually bakes the three item spans already; avoid replacing
  // that markup on load. Plain fallback text and test mocks still get built.
  const bakedItems = releaseInfo && releaseInfo.children
    ? [...releaseInfo.children]
    : [];
  const hasBakedItems = bakedItems.length === 3
    && bakedItems.every((child) => String(child.className || '').includes('hero__release-item'));
  if (!hasBakedItems) renderRelease(bakedRelease);

  async function loadRelease() {
    if (!releaseInfo) return;
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 4000);
    try {
      const res = await fetch('/api/release', {
        method: 'GET',
        headers: { accept: 'application/json' },
        signal: controller.signal,
      });
      if (!res.ok) throw new Error(`status ${res.status}`);
      const text = releaseText(await res.json());
      if (text) renderRelease(text);
      else if (!bakedRelease) renderRelease(releaseUnavailable);
    } catch {
      if (!bakedRelease) renderRelease(releaseUnavailable);
    } finally {
      clearTimeout(timer);
    }
  }
  loadRelease();

  const button = document.getElementById('download');
  const counter = document.getElementById('download-count');
  if (!button || !counter) return;

  let numberFormat = null;
  let known = null;
  let tickFrame = 0;

  function counterText(value) {
    if (!numberFormat) numberFormat = new Intl.NumberFormat();
    return `Downloads: ${numberFormat.format(value)}`;
  }

  function paint(value) {
    const text = counterText(value);
    // Count-up frames often repeat the same rounded total. Skip the DOM write
    // and the layout it would dirty when the text has not changed.
    if (counter.textContent === text) return;
    counter.textContent = text;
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

  async function requestCount(method, timeoutMs, keepalive) {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), timeoutMs);
    try {
      const init = {
        method,
        headers: {
          accept: 'application/json',
          ...(method === 'POST' ? { 'content-type': 'application/json' } : {}),
        },
        signal: controller.signal,
      };
      if (keepalive) init.keepalive = true;
      const res = await fetch('/api/downloads', init);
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
  function refresh(method, timeoutMs, keepalive) {
    const request = ++newestRequest;
    return requestCount(method, timeoutMs, keepalive)
      .then((value) => { if (request === newestRequest) show(value); })
      .catch(() => { if (known === null) counter.textContent = 'Downloads: unavailable'; });
  }

  // First read of the total. Read only: it does not add a download.
  refresh('GET', 4000, false);

  let downloadBusy = false;
  button.addEventListener('click', (event) => {
    // Let ctrl, cmd, shift and middle clicks open the plain link.
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return;
    if (downloadBusy) {
      // Do not count a rapid second click, but never block the native link.
      return;
    }
    downloadBusy = true;
    // Confirm the tap on the button itself with a short pulse.
    if (button.classList) {
      button.classList.remove('is-pulsing');
      if (typeof setTimeout === 'function') {
        setTimeout(() => button.classList.remove('is-pulsing'), 280);
      }
      button.classList.add('is-pulsing');
    }
    // The native download link starts now. Count the click in the background.
    refresh('POST', 4000, true).finally(() => { downloadBusy = false; });
  });
})();
