// Site activity counts: two numbers only. Fetches /api/stats and fills the
// strip on the page. If the request fails, the strip stays hidden so the page
// never shows a wrong or made-up number. No names are fetched or drawn.

(() => {
  'use strict';

  const root = document.getElementById('site-stats');
  if (!root) return;
  const activeEl = document.getElementById('stat-active');
  const totalEl = document.getElementById('stat-total');

  function format(value) {
    const n = Number(value);
    return Number.isFinite(n) && n >= 0 ? Math.trunc(n).toLocaleString('en-US') : '';
  }

  function hide() {
    root.hidden = true;
    if (typeof root.setAttribute === 'function') root.setAttribute('data-settled', '');
    if (activeEl) activeEl.textContent = '';
    if (totalEl) totalEl.textContent = '';
  }

  async function load() {
    const controller = new AbortController();
    const timer = setTimeout(() => controller.abort(), 10000);
    try {
      const res = await fetch('/api/stats', {
        method: 'GET',
        headers: { accept: 'application/json' },
        signal: controller.signal,
      });
      if (!res.ok) {
        hide();
        return;
      }
      const data = await res.json();
      const active = format(data && data.activeThisWeek);
      const total = format(data && data.totalAccounts);
      if (!data || data.ok !== true || active === '' || total === '') {
        hide();
        return;
      }
      if (activeEl) activeEl.textContent = active;
      if (totalEl) totalEl.textContent = total;
      root.hidden = false;
    } catch (_) {
      hide();
    } finally {
      clearTimeout(timer);
    }
  }

  load();
})();
