// Small performance budgets and regressions guards for the website.
// Run with: node --test tests/performance-budget.test.mjs
import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, readdirSync, statSync } from "node:fs";
import { join, extname } from "node:path";
import { fileURLToPath } from "node:url";
import { gzipSync } from "node:zlib";

const web = fileURLToPath(new URL("../web/", import.meta.url));
const read = (path) => readFileSync(join(web, path === "/" ? "index.html" : path.replace(/^\//, "")));
const gz = (path) => gzipSync(read(path), { level: 9 }).length;

const BUDGETS = {
  "/js/site.js": 4050,
  "/js/pwa.js": 2700,
  "/js/suggest.js": 3700,
  "/js/tooltip.js": 1850,
  "/js/stats.js": 800,
  "/js/i18n.js": 1200,
  "/js/leaderboard.js": 10500,
  "/js/dashboard.js": 25500,
  "/css/site.css": 10200,
  "/css/recap.css": 15500,
  "/css/leaderboard.css": 10000,
  "/assets/icons/hugeicons.svg": 7000,
  "/assets/icons/lucide.svg": 400,
  "/assets/icons/phosphor.svg": 300,
  "/assets/icons/solar.svg": 900,
};

test("critical scripts and styles stay inside their gzip budgets", () => {
  for (const [path, max] of Object.entries(BUDGETS)) {
    const bytes = gz(path);
    assert.ok(bytes <= max, `${path} is ${bytes} gzip bytes; budget is ${max}`);
  }
});

function pageAssets(page) {
  const html = readFileSync(join(web, page), "utf8");
  const scripts = [...html.matchAll(/<script[^>]+src="(\/js\/[^"]+)"/g)].map((m) => m[1]);
  const styles = [...html.matchAll(/<link[^>]+rel="stylesheet"[^>]+href="(\/css\/[^"]+)"/g)].map((m) => m[1]);
  return [...new Set([...scripts, ...styles])];
}

function pageBytes(page) {
  return pageAssets(page).reduce((sum, path) => sum + gz(path), 0);
}

test("public pages keep their critical JS and CSS inside the gzip budget", () => {
  const pageBudgets = {
    "index.html": 24000,
    "leaderboard.html": 32000,
    "dashboard.html": 64500,
  };
  for (const [page, max] of Object.entries(pageBudgets)) {
    const bytes = pageBytes(page);
    assert.ok(bytes <= max, `${page} critical JS+CSS is ${bytes} gzip bytes; budget is ${max}`);
  }
});

test("the service worker precache stays under its byte budget", () => {
  const source = read("/sw.js").toString("utf8");
  const shell = source.match(/const SHELL = \[([\s\S]*?)\];/);
  assert.ok(shell, "SHELL missing from sw.js");
  const paths = [...shell[1].matchAll(/'([^']+)'/g)].map((m) => m[1]);
  const text = new Set([".html", ".css", ".js", ".json", ".svg", ".webmanifest"]);
  let total = 0;
  for (const path of paths) {
    const bytes = read(path);
    const rel = path === "/" ? "index.html" : path;
    total += text.has(extname(rel)) ? gzipSync(bytes, { level: 9 }).length : bytes.length;
  }
  assert.ok(paths.length <= 45, `SHELL has ${paths.length} entries; budget is 45`);
  assert.ok(total <= 330000, `SHELL is ${total} gzip-equivalent bytes; budget is 330000`);
});

test("the leaderboard loads one compact stylesheet instead of the public and dashboard sheets", () => {
  const leaderboard = read("/leaderboard.html").toString("utf8");
  assert.match(leaderboard, /<link rel="stylesheet" href="\/css\/hashed\/leaderboard\.[0-9a-f]{12}\.css">/);
  assert.doesNotMatch(leaderboard, /href="\/css\/(?:site|recap)\.css"/);
  const css = read("/css/leaderboard.css").toString("utf8");
  assert.match(css, /--paper:/, "keeps the shared site tokens");
  assert.match(css, /\.leaderboard-player-row\s*\{/, "keeps the leaderboard rules");
  assert.doesNotMatch(css, /\.weekbars\s*\{/, "does not ship dashboard-only charts");
});

test("icon sprites keep only symbols that pages and scripts reference", () => {
  const walk = (dir) => readdirSync(dir, { withFileTypes: true }).flatMap((entry) => {
    const full = join(dir, entry.name);
    return entry.isDirectory() ? walk(full) : [full];
  });
  const used = new Map();
  for (const file of walk(web)) {
    if (!/\.(?:html|js|css)$/.test(file) || /[\\/]assets[\\/]/.test(file)) continue;
    const text = readFileSync(file, "utf8");
    for (const match of text.matchAll(/\/assets\/icons\/([a-z]+)\.svg#([\w-]+)/g)) {
      if (!used.has(match[1])) used.set(match[1], new Set());
      used.get(match[1]).add(match[2]);
    }
    for (const match of text.matchAll(/makeIcon\('([a-z]+)',\s*'([\w-]+)'\)/g)) {
      if (!used.has(match[1])) used.set(match[1], new Set());
      used.get(match[1]).add(match[2]);
    }
  }
  for (const name of ["hugeicons", "lucide", "phosphor", "solar"]) {
    const svg = read(`/assets/icons/${name}.svg`).toString("utf8");
    const symbols = new Set([...svg.matchAll(/<symbol\b[^>]*\bid="([^"]+)"/g)].map((m) => m[1]));
    const referenced = used.get(name) || new Set();
    assert.deepEqual([...symbols].sort(), [...referenced].sort(), `${name}.svg matches its references`);
  }
});

test("the service worker no longer precaches the unused tabler sprite", () => {
  const source = read("/sw.js").toString("utf8");
  assert.ok(!source.includes("'/assets/icons/tabler.svg'"), "tabler.svg has no page or stylesheet reference");
  const pages = readdirSync(web).filter((name) => name.endsWith(".html"));
  const refs = pages.map((name) => readFileSync(join(web, name), "utf8")).join("\n");
  assert.ok(!refs.includes("/assets/icons/tabler.svg"), "the sprite is still unused, so it stays out of the shell");
});

test("the tooltip does not create its DOM node during init", () => {
  const source = read("/js/tooltip.js").toString("utf8");
  const init = source.match(/function init\(\) \{([\s\S]*?)\n  \}/);
  assert.ok(init, "init missing from tooltip.js");
  assert.ok(!init[1].includes("ensureTip()"), "init must not append the tooltip node on load");
  assert.match(source, /get tip\(\) \{ return tip \|\| ensureTip\(\); \}/);
});
