// Activate stylesheets that were loaded without blocking first paint.
// These links use media="print" so the browser does not wait for them before
// the critical CSS in the page paints. The script runs with defer after the
// page is parsed and switches them to the screen media once they have loaded,
// so the browser does not fetch the same stylesheet a second time.
(() => {
  'use strict';
  const links = document.querySelectorAll('link[data-async-stylesheet]');
  for (const link of links) {
    const activate = () => {
      if (link.media !== 'all') link.media = 'all';
    };
    if (link.sheet) {
      activate();
    } else {
      link.addEventListener('load', activate, { once: true });
      link.addEventListener('error', activate, { once: true });
    }
  }
})();
