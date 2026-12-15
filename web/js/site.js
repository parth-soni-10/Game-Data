// Landing page: scroll reveals and the downloads counter.
// If any request fails the counter stays hidden. A download never waits on it
// for more than 2.5 seconds.

(() => {
  'use strict';

  // Reveal sections on scroll, only when the visitor allows motion.
  if (window.matchMedia('(prefers-reduced-motion: no-preference)').matches && 'IntersectionObserver' in window) {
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

  const button = document.getElementById('download');
  const counter = document.getElementById('download-count');
  if (!button || !counter) return;

  const numberFormat = new Intl.NumberFormat();
  let known = null;

  function show(value) {
    if (!Number.isFinite(value) || value < 0) return;
    known = value;
    counter.textContent = value === 1 ? '1 download' : `${numberFormat.format(value)} downloads`;
    counter.hidden = false;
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

  // First read of the total. Read only: it does not add a download.
  requestCount('GET', 4000).then(show).catch(() => { if (known === null) counter.hidden = true; });

  button.addEventListener('click', (event) => {
    // Let ctrl, cmd, shift and middle clicks open the plain link.
    if (event.metaKey || event.ctrlKey || event.shiftKey || event.altKey || event.button !== 0) return;
    event.preventDefault();

    const href = button.href;
    const label = button.querySelector('.btn__text');
    const restLabel = label.textContent;
    let started = false;

    const startDownload = () => {
      if (started) return;
      started = true;
      label.textContent = restLabel;
      button.classList.remove('is-busy');
      button.removeAttribute('aria-busy');
      const link = document.createElement('a');
      link.href = href;
      link.setAttribute('download', '');
      document.body.appendChild(link);
      link.click();
      link.remove();
    };

    button.classList.add('is-busy');
    button.setAttribute('aria-busy', 'true');
    label.textContent = 'Starting download…';

    requestCount('POST', 2500)
      .then((value) => show(value))
      .catch(() => { if (known === null) counter.hidden = true; })
      .finally(startDownload);
  });
})();
