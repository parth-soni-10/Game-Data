// The 2026 wrapped film: one deterministic 1080 x 1920 canvas composition.
// The same template runs for every user; only the real data changes. A saved
// clip is recorded in the browser from the canvas with MediaRecorder (MP4/H.264
// where the browser records it, otherwise WebM). No server renders anything.
// Under prefers-reduced-motion the caller draws the final frame as a still.

import {
  WRAPPED_DURATION,
  sentenceParts,
  totalParts,
  wrappedPreview,
  wrappedStats,
} from './wrapped-data.js';

export { WRAPPED_DURATION, wrappedPreview };

export const STAGE_WIDTH = 1080;
export const STAGE_HEIGHT = 1920;

const W = STAGE_WIDTH;
const H = STAGE_HEIGHT;
const PAD = 88;
const CONTENT = W - PAD * 2;

// The film keeps the light paper look in every theme.
const PAPER = '#f4f1e8';
const INK = '#1c2215';
const MUTED = '#535b46';
const UNIT = '#6f8f1f';
const HIGHLIGHT = '#c6ee4a';
const HIGHLIGHT_INK = '#161a0f';

const SANS = '"Space Grotesk", "Segoe UI", system-ui, sans-serif';
const MONO = '"IBM Plex Mono", ui-monospace, Menlo, Consolas, monospace';

// Timeline in seconds. The film is 32 seconds: all motion is settled by about
// 18 seconds, then the finished poster holds so it can be read and recorded.
const T_TOP = 0;
const T_EYEBROW = 1.0;
const T_COUNT = 2.0;
const D_COUNT = 7.4;
const T_SENTENCE = 10.0;
const STEP_WORD = 0.13;
const D_WORD = 0.45;

function clamp01(value) {
  return value <= 0 ? 0 : value >= 1 ? 1 : value;
}

// Ease out: starts with movement and settles softly, like a hand counting.
export function easeOut(value) {
  const t = clamp01(value);
  return 1 - Math.pow(1 - t, 3);
}

function phase(time, start, duration) {
  if (duration <= 0) return time >= start ? 1 : 0;
  return clamp01((time - start) / duration);
}

function easePhase(time, start, duration) {
  return easeOut(phase(time, start, duration));
}

// Waits for the two brand fonts so the saved clip never falls back mid-way.
export const ready = (async () => {
  if (typeof document === 'undefined' || !document.fonts || typeof document.fonts.load !== 'function') return;
  try {
    await Promise.all([
      document.fonts.load(`700 160px ${SANS}`),
      document.fonts.load(`500 50px ${SANS}`),
      document.fonts.load(`400 28px ${MONO}`),
      document.fonts.load(`500 28px ${MONO}`),
    ]);
    await document.fonts.ready;
  } catch (_) {
    // Fallback fonts still render the film.
  }
})();

// ---------- small canvas helpers ----------

function roundRectPath(ctx, x, y, width, height, radius) {
  const r = Math.min(radius, width / 2, height / 2);
  ctx.beginPath();
  ctx.moveTo(x + r, y);
  ctx.lineTo(x + width - r, y);
  ctx.quadraticCurveTo(x + width, y, x + width, y + r);
  ctx.lineTo(x + width, y + height - r);
  ctx.quadraticCurveTo(x + width, y + height, x + width - r, y + height);
  ctx.lineTo(x + r, y + height);
  ctx.quadraticCurveTo(x, y + height, x, y + height - r);
  ctx.lineTo(x, y + r);
  ctx.quadraticCurveTo(x, y, x + r, y);
  ctx.closePath();
}

function spacedWidth(ctx, value, spacing) {
  const chars = Array.from(String(value));
  let width = 0;
  for (let i = 0; i < chars.length; i += 1) {
    width += ctx.measureText(chars[i]).width + (i < chars.length - 1 ? spacing : 0);
  }
  return width;
}

function drawSpaced(ctx, value, x, baseline, spacing, align = 'left') {
  const chars = Array.from(String(value));
  const width = spacedWidth(ctx, value, spacing);
  let cursor = align === 'right' ? x - width : x;
  for (const ch of chars) {
    ctx.fillText(ch, cursor, baseline);
    cursor += ctx.measureText(ch).width + spacing;
  }
  return width;
}

// A little paper grain: a fixed seeded speckle made once, so it stays still
// across frames and never shimmers.
let grainCanvas = null;

function seededRandom(seed) {
  let state = seed >>> 0;
  return () => {
    state = (state * 1664525 + 1013904223) >>> 0;
    return state / 4294967296;
  };
}

function getGrain() {
  if (grainCanvas) return grainCanvas;
  if (typeof document === 'undefined' || !document.createElement) return null;
  const canvas = document.createElement('canvas');
  canvas.width = W;
  canvas.height = H;
  const ctx = canvas.getContext && canvas.getContext('2d');
  if (!ctx) return null;
  const random = seededRandom(20261231);
  for (let i = 0; i < 3600; i += 1) {
    const x = Math.floor(random() * W);
    const y = Math.floor(random() * H);
    const size = random() < 0.75 ? 1 : 2;
    ctx.fillStyle = random() < 0.62 ? 'rgba(28, 34, 21, 0.045)' : 'rgba(255, 255, 255, 0.38)';
    ctx.fillRect(x, y, size, size);
  }
  grainCanvas = canvas;
  return canvas;
}

function drawGrain(ctx) {
  const grain = getGrain();
  if (grain) ctx.drawImage(grain, 0, 0);
}

// ---------- sentence layout ----------

// Turn the sentence parts into words with a highlight flag. Punctuation after
// a highlighted name stays outside the highlight, like the paper mockup.
function sentenceTokens(parts) {
  let full = '';
  const ranges = [];
  for (const part of parts) {
    const text = String((part && part.text) || '');
    if (part && part.highlight) ranges.push([full.length, full.length + text.length]);
    full += text;
  }
  const tokens = [];
  const word = /\S+/g;
  let match;
  while ((match = word.exec(full))) {
    const start = match.index;
    const end = start + match[0].length;
    const range = ranges.find(([a, b]) => start < b && end > a);
    if (!range) {
      tokens.push({ word: match[0], highlight: false, spaceBefore: true });
      continue;
    }
    if (end > range[1]) {
      const kept = match[0].slice(0, range[1] - start);
      const tail = match[0].slice(range[1] - start);
      if (kept) tokens.push({ word: kept, highlight: true, spaceBefore: true });
      if (tail) tokens.push({ word: tail, highlight: false, spaceBefore: false });
    } else {
      tokens.push({ word: match[0], highlight: true, spaceBefore: true });
    }
  }
  return tokens;
}

function layoutSentence(ctx, tokens, maxWidth) {
  const spaceWidth = ctx.measureText(' ').width;
  const lines = [];
  let line = { tokens: [], width: 0 };
  for (const token of tokens) {
    const width = ctx.measureText(token.word).width;
    const gap = line.tokens.length > 0 && token.spaceBefore ? spaceWidth : 0;
    if (line.tokens.length > 0 && line.width + gap + width > maxWidth) {
      lines.push(line);
      line = { tokens: [], width: 0 };
    }
    const leading = line.tokens.length > 0 && token.spaceBefore ? spaceWidth : 0;
    line.tokens.push({ ...token, x: line.width + leading, width });
    line.width += leading + width;
  }
  if (line.tokens.length > 0) lines.push(line);
  return lines;
}

// ---------- the frame ----------

export function drawFrame(ctx, data, time) {
  if (!ctx || !data) return false;
  const t = Math.max(0, Math.min(WRAPPED_DURATION, Number(time) || 0));
  const preview = data.preview === true;
  const year = data.year;

  ctx.save();
  ctx.globalAlpha = 1;
  ctx.textBaseline = 'alphabetic';
  ctx.textAlign = 'left';
  ctx.fillStyle = PAPER;
  ctx.fillRect(0, 0, W, H);
  drawGrain(ctx);

  // Top bar: small mono labels and a rule.
  const topIn = easePhase(t, T_TOP, 0.8);
  ctx.fillStyle = INK;
  ctx.font = `400 28px ${MONO}`;
  ctx.globalAlpha = topIn;
  drawSpaced(ctx, 'GAME HOURS', PAD, 112, 4);

  const rightLabel = preview ? 'PREVIEW · SAMPLE DATA' : `${year} · WRAPPED`;
  if (preview) {
    ctx.font = `500 24px ${MONO}`;
    const tagWidth = spacedWidth(ctx, rightLabel, 2.4) + 44;
    const tagTop = 74;
    ctx.globalAlpha = topIn * 0.96;
    ctx.fillStyle = HIGHLIGHT;
    roundRectPath(ctx, W - PAD - tagWidth, tagTop, tagWidth, 52, 26);
    ctx.fill();
    ctx.fillStyle = HIGHLIGHT_INK;
    ctx.globalAlpha = topIn;
    drawSpaced(ctx, rightLabel, W - PAD - 22, tagTop + 34, 2.4, 'right');
  } else {
    ctx.font = `400 28px ${MONO}`;
    ctx.globalAlpha = topIn;
    drawSpaced(ctx, rightLabel, W - PAD, 112, 4, 'right');
  }
  const topRule = easePhase(t, 0.2, 0.9);
  ctx.globalAlpha = 1;
  ctx.fillStyle = INK;
  ctx.fillRect(PAD, 164, CONTENT * topRule, 4);

  // Eyebrow.
  const eyebrowIn = easePhase(t, T_EYEBROW, 0.8);
  ctx.globalAlpha = eyebrowIn;
  ctx.fillStyle = INK;
  ctx.font = `500 28px ${MONO}`;
  drawSpaced(ctx, `YOUR ${year}, COUNTED`, PAD, 560 + (1 - eyebrowIn) * 14, 3.5);

  // The one huge counted number: value in ink, unit in the accent olive.
  const countIn = easePhase(t, T_COUNT - 0.5, 0.5);
  const count = easePhase(t, T_COUNT, D_COUNT);
  const shown = Math.round(data.totalSeconds * count);
  const finalParts = totalParts(data.totalSeconds);
  const shownParts = finalParts.length === 2
    ? [{ value: Math.floor(shown / 3600), unit: 'h' }, { value: Math.floor((shown % 3600) / 60), unit: 'm' }]
    : finalParts[0].unit === 'm'
      ? [{ value: Math.floor(shown / 60), unit: 'm' }]
      : [{ value: shown, unit: 's' }];
  const labels = shownParts.map((part, index) => ({
    number: finalParts.length === 2 && index === 1
      ? String(part.value).padStart(2, '0')
      : String(part.value),
    unit: part.unit,
  }));
  let size = 168;
  const measureParts = (fontSize) => {
    ctx.font = `700 ${fontSize}px ${SANS}`;
    let width = 0;
    labels.forEach((part, index) => {
      width += ctx.measureText(part.number).width + 4 + ctx.measureText(part.unit).width;
      if (index < labels.length - 1) width += 26;
    });
    return width;
  };
  let partsWidth = measureParts(size);
  while (partsWidth > CONTENT && size > 92) {
    size = Math.max(92, Math.floor(size * (CONTENT / partsWidth)));
    partsWidth = measureParts(size);
  }
  ctx.font = `700 ${size}px ${SANS}`;
  ctx.globalAlpha = countIn;
  let cursor = PAD;
  const bigBaseline = 800;
  for (const part of labels) {
    ctx.fillStyle = INK;
    ctx.fillText(part.number, cursor, bigBaseline);
    cursor += ctx.measureText(part.number).width + 4;
    ctx.fillStyle = UNIT;
    ctx.fillText(part.unit, cursor, bigBaseline);
    cursor += ctx.measureText(part.unit).width + 26;
  }

  // One plain sentence with the top game marked, word by word.
  const tokens = sentenceTokens(sentenceParts(data));
  ctx.font = `500 50px ${SANS}`;
  let lines = layoutSentence(ctx, tokens, CONTENT);
  let sentenceSize = 50;
  let lineHeight = 62;
  if (lines.length > 4) {
    sentenceSize = 44;
    lineHeight = 56;
    ctx.font = `500 ${sentenceSize}px ${SANS}`;
    lines = layoutSentence(ctx, tokens, CONTENT);
  }
  const sentenceStart = T_SENTENCE;
  const sentenceTop = 898;
  let wordIndex = 0;
  lines.forEach((line, lineIndex) => {
    const baseline = sentenceTop + lineIndex * lineHeight;
    for (const token of line.tokens) {
      const p = easePhase(t, sentenceStart + wordIndex * STEP_WORD, D_WORD);
      wordIndex += 1;
      if (p <= 0) continue;
      const x = PAD + token.x;
      ctx.globalAlpha = p;
      if (token.highlight) {
        ctx.fillStyle = HIGHLIGHT;
        roundRectPath(ctx, x - 9, baseline - sentenceSize * 0.86, token.width + 18, sentenceSize * 1.14, 4);
        ctx.fill();
      }
      ctx.fillStyle = INK;
      ctx.font = `500 ${sentenceSize}px ${SANS}`;
      ctx.fillText(token.word, x, baseline + (1 - p) * 14);
    }
  });
  const sentenceEnd = sentenceStart + Math.max(0, wordIndex - 1) * STEP_WORD + D_WORD;
  const lastBaseline = sentenceTop + (Math.max(1, lines.length) - 1) * lineHeight;

  // Rule under the sentence.
  const midRuleTop = lastBaseline + 78;
  const midRule = easePhase(t, sentenceEnd + 0.2, 0.7);
  ctx.globalAlpha = 1;
  ctx.fillStyle = INK;
  ctx.fillRect(PAD, midRuleTop, CONTENT * midRule, 4);

  // Three-stat row: real stats fade in one after another. Missing stats are
  // absent (already filtered out of wrappedStats).
  const stats = wrappedStats(data);
  const statsStart = Math.max(14.4, sentenceEnd + 0.9);
  const valueBaseline = midRuleTop + 112;
  const labelBaseline = valueBaseline + 60;
  stats.forEach((stat, index) => {
    const p = easePhase(t, statsStart + index * 0.7, 0.6);
    if (p <= 0) return;
    const x = PAD + index * 300;
    const lift = (1 - p) * 16;
    ctx.globalAlpha = p;
    ctx.fillStyle = INK;
    ctx.font = `700 88px ${SANS}`;
    ctx.fillText(stat.value, x, valueBaseline + lift);
    ctx.fillStyle = MUTED;
    ctx.font = `500 22px ${MONO}`;
    drawSpaced(ctx, stat.label, x, labelBaseline + lift, 2.4);
  });

  // Bottom row: the site pill and the name with the year.
  const footerStart = statsStart + stats.length * 0.7 + 0.5;
  const footerIn = easePhase(t, footerStart, 0.6);
  if (footerIn > 0) {
    ctx.globalAlpha = footerIn;
    ctx.font = `500 26px ${MONO}`;
    const pillText = 'gamehours.pages.dev';
    const pillWidth = spacedWidth(ctx, pillText, 1.2) + 72;
    const pillTop = 1776 + (1 - footerIn) * 12;
    ctx.strokeStyle = INK;
    ctx.lineWidth = 3;
    roundRectPath(ctx, PAD, pillTop, pillWidth, 70, 35);
    ctx.stroke();
    ctx.fillStyle = INK;
    drawSpaced(ctx, pillText, PAD + 36, pillTop + 45, 1.2);

    ctx.font = `500 24px ${MONO}`;
    const footerRight = preview
      ? 'Preview · sample data'
      : (data.name ? `${data.name} · ${year}` : `Game Hours · ${year}`);
    drawSpaced(ctx, footerRight, W - PAD, pillTop + 45, 1.6, 'right');
  }

  ctx.restore();
  return true;
}

// ---------- playback controller ----------

export function createWrappedFilm(canvas, data) {
  const ctx = canvas && canvas.getContext ? canvas.getContext('2d') : null;
  let time = WRAPPED_DURATION;
  let playing = false;
  let frame = 0;
  let startedAt = 0;
  let from = 0;
  let loop = false;
  let stateListener = null;
  let endListener = null;

  function render(seconds) {
    time = Math.max(0, Math.min(WRAPPED_DURATION, Number(seconds) || 0));
    if (ctx) drawFrame(ctx, data, time);
  }

  function emit() {
    if (typeof stateListener === 'function') stateListener({ playing, time, duration: WRAPPED_DURATION });
  }

  function tick(now) {
    if (!playing) return;
    const elapsed = from + (now - startedAt) / 1000;
    if (elapsed >= WRAPPED_DURATION) {
      render(WRAPPED_DURATION);
      if (loop) {
        from = 0;
        startedAt = now;
        frame = requestAnimationFrame(tick);
        return;
      }
      playing = false;
      emit();
      if (typeof endListener === 'function') endListener();
      return;
    }
    render(elapsed);
    frame = requestAnimationFrame(tick);
  }

  function stop() {
    if (frame) cancelAnimationFrame(frame);
    frame = 0;
    playing = false;
  }

  if (canvas) {
    canvas.width = W;
    canvas.height = H;
    render(time);
  }

  return {
    canvas,
    data,
    duration: WRAPPED_DURATION,
    get playing() {
      return playing;
    },
    get time() {
      return time;
    },
    onState(listener) {
      stateListener = listener;
      emit();
    },
    onEnd(listener) {
      endListener = listener;
    },
    renderAt(seconds) {
      if (playing) return;
      render(seconds);
      emit();
    },
    showStill() {
      stop();
      render(WRAPPED_DURATION);
      emit();
    },
    play(options = {}) {
      if (!ctx || playing) return false;
      if (typeof requestAnimationFrame !== 'function') {
        render(WRAPPED_DURATION);
        return false;
      }
      const requested = Number(options.from);
      if (Number.isFinite(requested)) from = Math.max(0, Math.min(WRAPPED_DURATION, requested));
      else from = time >= WRAPPED_DURATION ? 0 : time;
      loop = options.loop === true;
      playing = true;
      startedAt = typeof performance !== 'undefined' ? performance.now() : Date.now();
      render(from);
      emit();
      frame = requestAnimationFrame(tick);
      return true;
    },
    pause() {
      if (!playing) return;
      stop();
      emit();
    },
    toggle(options = {}) {
      if (playing) {
        this.pause();
      } else {
        this.play({ ...options, loop: options.loop === undefined ? loop : options.loop });
      }
    },
  };
}

// ---------- saving a clip or a still in the browser ----------

// What this browser can record from the canvas. Chrome, Edge and Firefox record
// WebM (VP9 or VP8). Safari 16.4+ can record MP4 (H.264). The first supported
// type wins, so the saved clip is MP4 where the browser records MP4.
export function clipSupport() {
  if (typeof HTMLCanvasElement === 'undefined' || !HTMLCanvasElement.prototype.captureStream) return null;
  if (typeof MediaRecorder === 'undefined') return null;
  const types = [
    'video/mp4;codecs=avc1.42E01E',
    'video/mp4',
    'video/webm;codecs=vp9',
    'video/webm;codecs=vp8',
    'video/webm',
  ];
  let mime = '';
  for (const type of types) {
    try {
      if (MediaRecorder.isTypeSupported(type)) {
        mime = type;
        break;
      }
    } catch (_) {
      // Keep trying the next type.
    }
  }
  if (!mime) return null;
  const ext = mime.indexOf('video/mp4') === 0 ? 'mp4' : 'webm';
  return {
    mime,
    ext,
    label: ext === 'mp4' ? 'MP4 (H.264)' : 'WebM (VP9/VP8)',
  };
}

// Record the real 32-second film from the canvas in real time. Resolves with
// the recorded blob; rejects with Error('unsupported') when the browser has no
// MediaRecorder or canvas capture.
export async function recordWrappedClip(canvas, data, options = {}) {
  const support = clipSupport();
  if (!support) throw new Error('unsupported');
  const ctx = canvas && canvas.getContext ? canvas.getContext('2d') : null;
  if (!ctx) throw new Error('unsupported');
  await ready;
  canvas.width = W;
  canvas.height = H;
  const capture = canvas.captureStream(30);
  const track = capture.getVideoTracks()[0];
  const recorder = new MediaRecorder(capture, { mimeType: support.mime, videoBitsPerSecond: 8_000_000 });
  const chunks = [];
  const finished = new Promise((resolve, reject) => {
    recorder.addEventListener('dataavailable', (event) => {
      if (event.data && event.data.size > 0) chunks.push(event.data);
    });
    recorder.addEventListener('stop', () => {
      for (const item of capture.getTracks()) {
        try {
          item.stop();
        } catch (_) {
          // Track already stopped.
        }
      }
      resolve(new Blob(chunks, { type: support.ext === 'mp4' ? 'video/mp4' : 'video/webm' }));
    });
    recorder.addEventListener('error', () => reject(new Error('recorder')));
  });

  drawFrame(ctx, data, 0);
  if (track && track.requestFrame) track.requestFrame();
  recorder.start(1000);

  try {
    await new Promise((resolve, reject) => {
      const start = typeof performance !== 'undefined' ? performance.now() : Date.now();
      const step = (now) => {
        if (options.signal && options.signal.aborted) {
          reject(new Error('cancelled'));
          return;
        }
        const t = Math.min(WRAPPED_DURATION, (now - start) / 1000);
        drawFrame(ctx, data, t);
        if (track && track.requestFrame) track.requestFrame();
        if (typeof options.onProgress === 'function') options.onProgress(t / WRAPPED_DURATION, t);
        if (t < WRAPPED_DURATION) requestAnimationFrame(step);
        else resolve();
      };
      requestAnimationFrame(step);
    });
  } catch (error) {
    try {
      if (recorder.state !== 'inactive') recorder.stop();
    } catch (_) {
      // Recorder already stopped.
    }
    throw error;
  }

  // Keep the last frame on screen for a moment so the clip ends on the poster.
  await new Promise((resolve) => setTimeout(resolve, 250));
  if (recorder.state !== 'inactive') recorder.stop();
  const blob = await finished;
  return { blob, ext: support.ext, mime: support.mime };
}

// PNG still of the canvas as it is right now (call showStill first for the
// finished poster).
export function stillBlob(canvas) {
  return new Promise((resolve) => {
    if (!canvas) {
      resolve(null);
      return;
    }
    if (typeof canvas.toBlob === 'function') {
      canvas.toBlob((blob) => resolve(blob || null), 'image/png');
      return;
    }
    resolve(null);
  });
}
