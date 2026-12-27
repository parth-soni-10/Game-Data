// Tests for the public footer pixel strip: markup and labels on every public
// footer, layout limits at phone width, theme tokens, and the reduced-motion
// still frame.
// Run with: node --test tests/footer-pixels.test.mjs
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import vm from "node:vm";

const root = new URL("../", import.meta.url);
const read = (path) => readFileSync(new URL(path, root), "utf8");
const css = read("web/css/site.css");
const source = read("web/js/footer-pixels.js");
const pages = ["index.html", "about.html", "contact.html", "privacy.html", "changelog.html", "login.html", "404.html", "compare.html"];

function blockAfter(text, start) {
  const open = text.indexOf("{", start);
  assert.notEqual(open, -1, "missing opening brace");
  let depth = 0;
  for (let i = open; i < text.length; i += 1) {
    if (text[i] === "{") depth += 1;
    else if (text[i] === "}") {
      depth -= 1;
      if (depth === 0) return text.slice(open + 1, i);
    }
  }
  assert.fail("unclosed block");
}

function tokensIn(block) {
  const tokens = {};
  for (const match of block.matchAll(/--([a-z0-9-]+):\s*([^;]+);/g)) {
    tokens[match[1]] = match[2].replace(/\s+/g, " ").trim();
  }
  return tokens;
}

function siteTokens(theme) {
  if (theme === "light") {
    const start = css.indexOf(":root {");
    assert.ok(start >= 0, "site light token block exists");
    return tokensIn(blockAfter(css, start));
  }
  const media = css.indexOf("@media (prefers-color-scheme: dark)");
  assert.ok(media >= 0, "site dark media block exists");
  const start = css.indexOf(":root {", media);
  assert.ok(start >= 0, "site dark token block exists");
  return tokensIn(blockAfter(css, start));
}

function rule(text, selector) {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");
  const match = text.match(new RegExp(`${escaped}\\s*\\{([^}]*)\\}`));
  assert.ok(match, `missing rule: ${selector}`);
  return match[1];
}

const LIGHT = ["#eae7da", "#c9c5b0", "#b5b29e", "#e8a15c", "#c6ee4a", "#8fae3a", "#535b46"];
const DARK = ["#191d13", "#3d4a2c", "#535b46", "#8fae3a", "#c6ee4a", "#e8a15c", "#fff6d8"];

test("the approved footer pixel palette is in the real light and dark site token blocks", () => {
  const light = siteTokens("light");
  const dark = siteTokens("dark");
  assert.equal(light.paper, "#f4f1e8");
  assert.equal(dark.paper, "#12150e");
  for (let i = 0; i < 7; i += 1) {
    assert.equal(light[`footer-pixel-${i + 1}`], LIGHT[i], `light footer-pixel-${i + 1}`);
    assert.equal(dark[`footer-pixel-${i + 1}`], DARK[i], `dark footer-pixel-${i + 1}`);
  }
  assert.doesNotMatch(source, /#[0-9a-fA-F]{6}\b/, "the module must read palette tokens, not hard-code hex colours");
  assert.match(source, /COLS = 60/);
  assert.match(source, /ROWS = 15/);
  assert.match(source, /--footer-pixel-/);
  assert.match(source, /--paper/);
  assert.doesNotMatch(source, /createLinearGradient|createRadialGradient|shadowBlur|filter\s*=/);
});

test("every public site footer carries the labelled canvas and loads the module", () => {
  for (const page of pages) {
    const html = read(`web/${page}`);
    assert.match(html, /<script src="\/js\/footer-pixels\.js" defer><\/script>/, `${page}: module script`);
    const footer = html.match(/<footer\b[\s\S]*?<\/footer>/)?.[0] ?? "";
    assert.ok(footer, `${page}: footer exists`);
    assert.match(footer, /site-footer--pixels/, `${page}: footer strip modifier`);
    const row = footer.indexOf('site-footer__row');
    const canvas = footer.indexOf('<canvas class="site-footer__pixels"');
    assert.ok(row !== -1 && canvas > row, `${page}: strip sits after the footer row`);
    assert.match(
      footer,
      /<canvas class="site-footer__pixels" data-footer-pixels width="480" height="120" role="img" aria-label="Slow flowing pixel-art gradient in lime, peach, olive and cream\.">Slow flowing pixel-art gradient in lime, peach, olive and cream\.<\/canvas>/,
      `${page}: canvas label and fallback text`,
    );
  }
});

test("the footer strip keeps a 4:1 canvas, stretches to the footer width and caps at 60rem on wide screens", () => {
  const wrap = rule(css, ".site-footer__pixels");
  assert.match(wrap, /display:\s*block/);
  assert.match(wrap, /width:\s*100%/);
  assert.match(wrap, /max-width:\s*60rem/);
  assert.match(wrap, /height:\s*auto/);
  assert.match(wrap, /aspect-ratio:\s*4\s*\/\s*1/);
  assert.match(wrap, /margin-inline:\s*auto/);
  assert.match(wrap, /background:\s*var\(--paper\)/);
  assert.match(wrap, /image-rendering:\s*pixelated/);
  assert.match(rule(css, ".site-footer__strip"), /margin-top:\s*var\(--space-6\)/);
  assert.match(rule(css, ".site-footer--pixels"), /padding-bottom:\s*var\(--space-4\)/);
  assert.match(rule(css, ".site-footer__row"), /flex-direction:\s*column/);
  assert.match(css, /@media \(min-width: 56rem\) \{\s*\.site-footer__row\s*\{[^}]*flex-direction:\s*row/);
});

function renderFixture({ reduce = false } = {}) {
  const fills = [];
  const ctx = {
    fillStyle: "",
    fillRect(x, y, w, h) {
      fills.push({ x, y, w, h, style: this.fillStyle });
    },
  };
  const canvas = {
    width: 0,
    height: 0,
    getContext(kind) {
      return kind === "2d" ? ctx : null;
    },
  };
  const listeners = { change: [], visibility: [] };
  const frames = new Map();
  let nextFrame = 1;
  const io = { instances: [] };
  const light = siteTokens("light");
  const palette = { "--paper": light.paper };
  for (let i = 1; i <= 7; i += 1) palette[`--footer-pixel-${i}`] = light[`footer-pixel-${i}`];
  const reduceQuery = {
    matches: reduce,
    addEventListener(type, fn) {
      if (type === "change") listeners.change.push(fn);
    },
  };
  const darkQuery = { matches: false, addEventListener() {} };
  class FakeIntersectionObserver {
    constructor(callback) {
      this.callback = callback;
      io.instances.push(this);
    }
    observe(target) {
      this.target = target;
    }
  }
  const win = {
    matchMedia(query) {
      return query.includes("prefers-reduced-motion") ? reduceQuery : darkQuery;
    },
    getComputedStyle() {
      return {
        getPropertyValue(name) {
          return palette[name] || "";
        },
      };
    },
    requestAnimationFrame(fn) {
      const id = nextFrame;
      nextFrame += 1;
      frames.set(id, fn);
      return id;
    },
    cancelAnimationFrame(id) {
      frames.delete(id);
    },
    IntersectionObserver: FakeIntersectionObserver,
  };
  const doc = {
    hidden: false,
    querySelectorAll(selector) {
      return selector === "canvas[data-footer-pixels]" ? [canvas] : [];
    },
    addEventListener(type, fn) {
      if (type === "visibilitychange") listeners.visibility.push(fn);
    },
  };
  const sandbox = {
    window: win,
    document: doc,
    performance: { now: () => 0 },
    Math,
    console,
  };
  vm.runInNewContext(source, sandbox, { filename: "footer-pixels.js" });
  return { canvas, fills, frames, listeners, io, ctx, reduceQuery };
}

test("reduced motion paints one still frame and never schedules a loop", () => {
  const fx = renderFixture({ reduce: true });
  assert.equal(fx.canvas.width, 480);
  assert.equal(fx.canvas.height, 120);
  assert.equal(fx.fills.length, 901, "one background fill and 60x15 tiles");
  assert.equal(fx.fills[0].style, "#f4f1e8");
  assert.equal(fx.fills[0].w, 480);
  assert.equal(fx.fills[0].h, 120);
  const tiles = fx.fills.slice(1);
  assert.equal(tiles.length, 900);
  for (const tile of tiles) {
    assert.equal(tile.w, 6, "square tile width");
    assert.equal(tile.h, 6, "square tile height");
    assert.ok(LIGHT.includes(tile.style), `tile uses a palette token: ${tile.style}`);
  }
  const usedBands = [...new Set(tiles.map((tile) => tile.style))];
  assert.ok(usedBands.length >= 6, `the still frame shows the banded ramp: ${usedBands.length} bands`);
  assert.equal(fx.frames.size, 0, "no animation frame is scheduled under reduced motion");
  fx.io.instances[0].callback([{ target: fx.canvas, isIntersecting: true }]);
  assert.equal(fx.frames.size, 0, "becoming visible under reduced motion stays still");
});

test("without reduced motion the loop runs only while the canvas is visible", () => {
  const fx = renderFixture({ reduce: false });
  assert.equal(fx.frames.size, 0, "no loop before intersection");
  fx.io.instances[0].callback([{ target: fx.canvas, isIntersecting: true }]);
  assert.equal(fx.frames.size, 1, "visible canvas schedules a frame");
  const [id, frame] = [...fx.frames.entries()][0];
  fx.frames.delete(id);
  frame(1000);
  assert.equal(fx.frames.size, 1, "the loop queues its next frame");
  assert.equal(fx.fills.length, 1802, "a frame repaints the background and all 900 tiles");
  fx.io.instances[0].callback([{ target: fx.canvas, isIntersecting: false }]);
  assert.equal(fx.frames.size, 0, "off-screen canvas stops the loop");
});

test("a reduced-motion change stops the loop and returns to the still frame", () => {
  const fx = renderFixture({ reduce: false });
  fx.io.instances[0].callback([{ target: fx.canvas, isIntersecting: true }]);
  assert.equal(fx.frames.size, 1);
  fx.reduceQuery.matches = true;
  for (const fn of fx.listeners.change) fn();
  assert.equal(fx.frames.size, 0, "loop cancelled when reduced motion turns on");
  assert.equal(fx.fills.length, 1802, "still frame repainted after the change");
});
