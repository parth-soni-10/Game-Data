// Footer pixel strip: a small, quiet 60 by 15 tile gradient drawn on a
// canvas. The colours come from the public site tokens. It paints one still
// frame under prefers-reduced-motion and only runs the loop while the strip
// is on screen.

(() => {
  'use strict';

  const win = window;
  const doc = document;
  const canvases = doc.querySelectorAll('canvas[data-footer-pixels]');
  if (!canvases.length) return;

  const COLS = 60;
  const ROWS = 15;
  const CELL = 8;
  const GAP = 1;
  const TILE = CELL - GAP * 2;
  const WIDTH = COLS * CELL;
  const HEIGHT = ROWS * CELL;
  const BANDS = 7;
  const STILL_TIME = 5;
  const FRAME_MS = 80;
  const timeNow = () => (typeof performance !== 'undefined' && performance.now ? performance.now() : Date.now());
  const reduceMotion = win.matchMedia ? win.matchMedia('(prefers-reduced-motion: reduce)') : { matches: false };
  const darkScheme = win.matchMedia ? win.matchMedia('(prefers-color-scheme: dark)') : null;

  // The liquid field from the approved mockup. Normalised cell centres keep
  // the same shapes at every display size.
  function bandAt(cx, cy, t) {
    const nx = (cx + 0.5) / COLS;
    const ny = (cy + 0.5) / ROWS;
    const u = 0.5 + 0.34 * (nx * 0.8 + ny * 0.55) - 0.1
      + 0.26 * Math.sin(nx * 5.2 - t * 0.30 + 1.4 * Math.sin(ny * 3.1 + t * 0.18))
      + 0.15 * Math.sin(ny * 6.0 + nx * 2.2 + t * 0.24)
      + 0.08 * Math.sin((nx + ny) * 9.0 - t * 0.42);
    const clamped = Math.max(0, Math.min(0.999, u * 0.82 + 0.09));
    return Math.floor(clamped * BANDS);
  }

  function listen(query, fn) {
    if (!query) return;
    if (typeof query.addEventListener === 'function') query.addEventListener('change', fn);
    else if (typeof query.addListener === 'function') query.addListener(fn);
  }

  function setup(canvas) {
    const ctx = canvas.getContext && canvas.getContext('2d');
    if (!ctx || !win.getComputedStyle) return;

    let bg = '';
    let stops = [];
    let style = win.getComputedStyle(canvas);
    const read = (name) => String(style.getPropertyValue(name) || '').trim();
    function readPalette() {
      style = win.getComputedStyle(canvas);
      bg = read('--paper');
      stops = [];
      for (let i = 1; i <= BANDS; i += 1) stops.push(read(`--footer-pixel-${i}`));
      return Boolean(bg) && stops.every(Boolean);
    }
    if (!readPalette()) return;

    if (canvas.width !== WIDTH) canvas.width = WIDTH;
    if (canvas.height !== HEIGHT) canvas.height = HEIGHT;

    let rafId = 0;
    let lastPaint = -Infinity;
    let origin = timeNow();
    let visible = false;
    let started = false;

    function draw(t) {
      ctx.fillStyle = bg;
      ctx.fillRect(0, 0, WIDTH, HEIGHT);
      const cells = Array.from({ length: BANDS }, () => []);
      for (let cy = 0; cy < ROWS; cy += 1) {
        for (let cx = 0; cx < COLS; cx += 1) {
          cells[bandAt(cx, cy, t)].push(cx, cy);
        }
      }
      for (let b = 0; b < BANDS; b += 1) {
        const list = cells[b];
        if (!list.length) continue;
        ctx.fillStyle = stops[b];
        for (let i = 0; i < list.length; i += 2) {
          ctx.fillRect(list[i] * CELL + GAP, list[i + 1] * CELL + GAP, TILE, TILE);
        }
      }
    }

    const paintStill = () => draw(STILL_TIME);

    function stop() {
      if (rafId && typeof win.cancelAnimationFrame === 'function') win.cancelAnimationFrame(rafId);
      rafId = 0;
      started = false;
    }

    function loop(now) {
      rafId = 0;
      started = false;
      if (reduceMotion.matches || !visible || doc.hidden) return;
      if (typeof win.requestAnimationFrame !== 'function') return;
      if (now - lastPaint >= FRAME_MS) {
        lastPaint = now;
        draw(STILL_TIME + (now - origin) / 140);
      }
      started = true;
      rafId = win.requestAnimationFrame(loop);
    }

    function startLoop() {
      if (reduceMotion.matches || !visible || doc.hidden) return;
      if (typeof win.requestAnimationFrame !== 'function') return;
      if (!started) {
        started = true;
        rafId = win.requestAnimationFrame(loop);
      }
    }

    function setVisible(value) {
      visible = Boolean(value);
      if (!visible) {
        stop();
        return;
      }
      lastPaint = -Infinity;
      startLoop();
    }

    function refresh() {
      stop();
      if (!readPalette()) return;
      paintStill();
      lastPaint = -Infinity;
      if (visible) startLoop();
    }

    paintStill();

    listen(reduceMotion, () => {
      if (reduceMotion.matches) {
        stop();
        paintStill();
      } else if (visible) {
        origin = timeNow();
        startLoop();
      }
    });
    if (darkScheme) listen(darkScheme, refresh);

    if (typeof win.IntersectionObserver === 'function') {
      const observer = new win.IntersectionObserver((entries) => {
        for (const entry of entries) {
          if (entry.target === canvas) setVisible(entry.isIntersecting);
        }
      });
      observer.observe(canvas);
    } else {
      setVisible(true);
    }

    if (typeof doc.addEventListener === 'function') {
      doc.addEventListener('visibilitychange', () => {
        if (doc.hidden) {
          stop();
        } else if (visible) {
          lastPaint = -Infinity;
          startLoop();
        }
      });
    }
  }

  for (const canvas of canvases) setup(canvas);
})();
