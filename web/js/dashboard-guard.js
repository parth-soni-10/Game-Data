// Check for a saved key before the dashboard loads its own styles, scripts
// and markup. Without a key the browser stops the dashboard document and goes
// to /login, so none of the dashboard-only assets are requested.
(() => {
  'use strict';

  const search = typeof location.search === 'string' ? location.search : '';
  const demo = /(?:^\?|&)demo=1(?:&|$)/.test(search);
  let key = null;
  if (!demo) {
    try {
      key = localStorage.getItem('gamehours.key');
    } catch (_) {
      key = null;
    }
  }

  if (!demo && !key) {
    try {
      window.stop();
    } catch (_) {
      // window.stop is not available in every test environment.
    }
    location.replace('/login');
    return;
  }

  const head = document.head || document.getElementsByTagName('head')[0];

  function addLink(rel, href, attrs) {
    const link = document.createElement('link');
    link.rel = rel;
    link.href = href;
    if (attrs) {
      for (const name of Object.keys(attrs)) link.setAttribute(name, attrs[name]);
    }
    head.appendChild(link);
  }

  addLink('icon', '/favicon.ico', { sizes: 'any' });
  addLink('icon', '/assets/icon.svg', { type: 'image/svg+xml' });
  addLink('icon', '/assets/icon-256.png', { type: 'image/png', sizes: '256x256' });
  addLink('preload', '/assets/fonts/space-grotesk.woff2', {
    as: 'font',
    type: 'font/woff2',
    crossorigin: '',
  });
  addLink('stylesheet', '/css/site.css');
  addLink('stylesheet', '/css/recap.css');

  const scripts = [
    ...(demo ? [['/js/dashboard-demo.js', false]] : []),
    ['/js/sw-cleanup.js', false],
    ['/js/i18n.js', false],
    ['/js/suggest.js', false],
    ['/js/tooltip.js', false],
    ['/js/profile-popup.js', false],
    ['/js/friends.js', false],
    ['/js/dashboard.js', true],
  ];
  if (demo) {
    try { window.__GAMEHOURS_DEMO__ = true; } catch (_) { /* Demo still runs from the sample responses. */ }
  }

  let started = false;
  function boot() {
    if (started) return;
    started = true;

    const template = document.getElementById('dashboard-shell');
    if (template && template.content && document.body) {
      document.body.appendChild(template.content.cloneNode(true));
    }

    for (const [src, isModule] of scripts) {
      const script = document.createElement('script');
      script.src = src;
      if (isModule) script.type = 'module';
      script.async = false;
      head.appendChild(script);
    }
  }

  if (document.readyState === 'loading' && typeof document.addEventListener === 'function') {
    document.addEventListener('DOMContentLoaded', boot, { once: true });
  } else {
    boot();
  }
})();
