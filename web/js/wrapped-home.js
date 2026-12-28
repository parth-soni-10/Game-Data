// Home page: the 2026 wrapped section. When a key is saved in this browser
// the main button says "Your 2026 wrapped" and opens /wrapped. The preview
// plays the real film template with clearly marked sample data. Nothing is
// fetched here and no figure is shown as a real user's.

(() => {
  'use strict';

  const root = document.getElementById('wrapped-home');
  if (!root) return;

  const cta = document.getElementById('wrapped-cta');
  const ctaLabel = cta ? cta.querySelector('.btn__text') : null;
  const state = document.getElementById('wrapped-state');
  let savedKey = '';
  try {
    savedKey = localStorage.getItem('gamehours.key') || '';
  } catch (_) {
    savedKey = '';
  }
  if (savedKey) {
    if (cta) cta.setAttribute('href', '/wrapped');
    if (ctaLabel) ctaLabel.textContent = 'Your 2026 wrapped';
    if (state) state.textContent = 'Signed in on this browser. Your wrapped uses only your sessions, and nothing is posted unless you share the link.';
  }

  const canvas = root.querySelector('[data-wrapped-canvas]');
  const button = root.querySelector('[data-wrapped-play]');
  const buttonLabel = button ? button.querySelector('.btn__text') : null;
  const status = root.querySelector('[data-wrapped-status]');
  if (!canvas || !button) return;

  const idleNote = 'Preview with sample data, 32 seconds.';
  const playingNote = 'Preview playing. Sample data, not a real player.';
  let mod = null;
  let film = null;
  let loading = null;

  function load() {
    if (film) return Promise.resolve(film);
    if (!loading) {
      loading = import('./wrapped-film.js')
        .then(async (loaded) => {
          mod = loaded;
          await loaded.ready;
          film = loaded.createWrappedFilm(canvas, loaded.wrappedPreview());
          film.onState((info) => {
            if (buttonLabel) buttonLabel.textContent = info.playing ? 'Pause preview' : 'Play preview';
            button.setAttribute('aria-pressed', info.playing ? 'true' : 'false');
            if (status) status.textContent = info.playing ? playingNote : idleNote;
          });
          return film;
        })
        .catch((error) => {
          loading = null;
          throw error;
        });
    }
    return loading;
  }

  const reduceMotion = window.matchMedia && window.matchMedia('(prefers-reduced-motion: reduce)');

  // Draw the finished frame as a poster when the section comes near the view.
  // Under reduced motion this still frame is all a visitor sees until Play.
  if ('IntersectionObserver' in window && 'requestAnimationFrame' in window) {
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (!entry.isIntersecting) continue;
          observer.disconnect();
          load().catch(() => {
            if (status) status.textContent = 'The preview could not load. Open /wrapped to try again.';
          });
        }
      },
      { rootMargin: '320px 0px' },
    );
    observer.observe(root);
  }

  button.addEventListener('click', () => {
    button.disabled = true;
    load()
      .then((instance) => {
        if (instance.playing) instance.pause();
        else if (reduceMotion && reduceMotion.matches && instance.time === instance.duration) {
          // Under reduced motion the first press still starts only on purpose.
          instance.play({ from: 0, loop: true });
        } else {
          instance.play({ loop: true });
        }
      })
      .catch(() => {
        if (status) status.textContent = 'The preview could not play in this browser.';
      })
      .finally(() => {
        button.disabled = false;
      });
  });
})();
