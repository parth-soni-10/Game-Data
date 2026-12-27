#!/usr/bin/env node
// Content-hash the website CSS and JS at deploy time.
//
// Every source file under web/css/ and web/js/ gets a copy in a hashed folder
// (for example web/css/hashed/site.0123456789ab.css). HTML references, JS
// imports, the dynamic extras.css load in insights.js and the service worker
// SHELL point at those hashed files. `_headers` gives /css/hashed/* and
// /js/hashed/* a one-year immutable cache, so old unhashed URLs keep the
// revalidating default.
//
// Run `node scripts/stamp-assets.mjs` to write the hashed files and references.
// Run `node scripts/stamp-assets.mjs --check` to fail when they are stale.

import { createHash } from 'node:crypto';
import { existsSync, mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { minifyCss, minifyJs } from './minify-assets.mjs';

const ROOT = fileURLToPath(new URL('..', import.meta.url));
const HASH_LENGTH = 12;
const HASHED_DIRS = ['css/hashed', 'js/hashed'];
const CRITICAL_DIR = join(ROOT, 'scripts', 'critical-css');
const CRITICAL_PAGES = new Map([
  ['index.html', 'home.css'],
  ['login.html', 'login.css'],
  ['leaderboard.html', 'leaderboard.css'],
]);
const CRITICAL_BLOCK = /<!-- critical-css:start -->[\s\S]*?<!-- critical-css:end -->/;
const REF = /(["'])(\/(?:css|js)\/(?:hashed\/)?([A-Za-z0-9_-]+)(?:\.[0-9a-f]{12})?\.(css|js))\1/g;
const IMPORT = /(\bfrom\s*|\bimport\s*\(\s*)(['"])(\.\/[A-Za-z0-9._-]+\.js)\2/g;
const ABSOLUTE_ASSET = /(["'])(\/(?:css|js)\/[A-Za-z0-9_-]+\.(?:css|js))\1/g;

function readLf(file) {
  return readFileSync(file, 'utf8').replace(/\r\n/g, '\n');
}

export function contentHash(text) {
  return createHash('sha256').update(text, 'utf8').digest('hex').slice(0, HASH_LENGTH);
}

function sourceUrl(url) {
  const match = String(url).match(/^\/(css|js)\/(?:hashed\/)?([A-Za-z0-9_-]+)(?:\.[0-9a-f]{12})?\.(css|js)$/);
  if (!match) return null;
  if (match[1] !== match[3]) return null;
  return `/${match[1]}/${match[2]}.${match[3]}`;
}

export function rewriteAssetReferences(text, mapping) {
  return String(text).replace(REF, (whole, quote, url) => {
    const key = sourceUrl(url);
    const asset = key ? mapping.get(key) : null;
    return asset ? `${quote}${asset.url}${quote}` : whole;
  });
}

function inlineCriticalCss(html, rel) {
  const criticalName = CRITICAL_PAGES.get(rel);
  if (!criticalName) return html;
  const file = join(CRITICAL_DIR, criticalName);
  if (!existsSync(file)) throw new Error(`missing critical CSS: ${file}`);
  const css = minifyCss(readLf(file));
  const block = `<!-- critical-css:start -->\n  <style data-critical-css="${criticalName.slice(0, -4)}">${css}</style>\n  <!-- critical-css:end -->`;
  if (!CRITICAL_BLOCK.test(html)) throw new Error(`critical CSS markers missing in ${rel}`);
  return html.replace(CRITICAL_BLOCK, () => block);
}

function htmlFiles(webDir) {
  const out = [];
  const visit = (dir) => {
    for (const entry of readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
      const full = join(dir, entry.name);
      if (entry.isDirectory()) visit(full);
      else if (entry.name.endsWith('.html')) out.push(full);
    }
  };
  visit(webDir);
  return out;
}

export function computeAssetState(webDir) {
  const cssDir = join(webDir, 'css');
  const jsDir = join(webDir, 'js');
  const mapping = new Map();
  for (const name of readdirSync(cssDir).filter((entry) => entry.endsWith('.css')).sort()) {
    const rel = join('css', name);
    const url = `/css/${name}`;
    const text = minifyCss(readLf(join(webDir, rel)));
    const hash = contentHash(text);
    const base = name.slice(0, -4);
    const hashedName = `${base}.${hash}.css`;
    const asset = {
      url: `/css/hashed/${hashedName}`,
      hashedName,
      kind: 'css',
      rel: join('css', 'hashed', hashedName),
      content: text,
      hash,
      sourceUrl: url,
    };
    mapping.set(url, asset);
  }

  const jsSources = new Map();
  for (const name of readdirSync(jsDir).filter((entry) => entry.endsWith('.js')).sort()) {
    const rel = join('js', name);
    const url = `/js/${name}`;
    jsSources.set(url, { rel, text: minifyJs(readLf(join(webDir, rel))), kind: 'js' });
  }
  const building = new Set();
  function buildJs(url) {
    const existing = mapping.get(url);
    if (existing && existing.content !== undefined) return existing;
    const source = jsSources.get(url);
    if (!source) throw new Error(`unknown JS source: ${url}`);
    if (building.has(url)) throw new Error(`JS import cycle: ${url}`);
    building.add(url);
    let text = source.text;

    const relativeDeps = [...new Set([...text.matchAll(IMPORT)].map((match) => match[3]))];
    for (const spec of relativeDeps) {
      const depUrl = `/js/${spec.slice(2)}`;
      const dep = buildJs(depUrl);
      text = text.replaceAll(`'${spec}'`, `'./${dep.hashedName}'`).replaceAll(`"${spec}"`, `"./${dep.hashedName}"`);
    }

    const absoluteDeps = [...new Set([...text.matchAll(ABSOLUTE_ASSET)].map((match) => match[2]))];
    for (const depUrl of absoluteDeps) {
      const dep = mapping.get(depUrl) || (depUrl.startsWith('/js/') ? buildJs(depUrl) : null);
      if (!dep) throw new Error(`unknown asset ${depUrl} in ${url}`);
      text = text.replaceAll(`'${depUrl}'`, `'${dep.url}'`).replaceAll(`"${depUrl}"`, `"${dep.url}"`);
    }

    const hash = contentHash(text);
    const base = url.slice(url.lastIndexOf('/') + 1, -3);
    const hashedName = `${base}.${hash}.js`;
    const asset = {
      url: `/js/hashed/${hashedName}`,
      hashedName,
      kind: 'js',
      rel: join('js', 'hashed', hashedName),
      content: text,
      hash,
      sourceUrl: url,
    };
    mapping.set(url, asset);
    building.delete(url);
    return asset;
  }
  for (const url of jsSources.keys()) buildJs(url);

  const files = [];
  for (const asset of mapping.values()) {
    files.push({ rel: asset.rel, content: asset.content });
  }
  files.sort((a, b) => a.rel.localeCompare(b.rel));

  const html = new Map();
  for (const full of htmlFiles(webDir)) {
    const rel = relative(webDir, full).split(sep).join('/');
    const source = readFileSync(full, 'utf8');
    html.set(rel, { source, next: inlineCriticalCss(rewriteAssetReferences(source, mapping), rel) });
  }

  const swFile = join(webDir, 'sw.js');
  const swSource = readFileSync(swFile, 'utf8');
  const swNext = rewriteAssetReferences(swSource, mapping);

  return { mapping, files, html, swSource, swNext };
}

export function stampAssets({ webDir = join(ROOT, 'web'), check = false } = {}) {
  const state = computeAssetState(webDir);
  const stale = [];
  const expected = new Map(state.files.map((file) => [file.rel.split(sep).join('/'), file.content]));
  for (const [rel, content] of expected) {
    const full = join(webDir, rel);
    if (!existsSync(full) || readFileSync(full, 'utf8') !== content) stale.push(rel);
  }
  for (const dir of HASHED_DIRS) {
    const fullDir = join(webDir, dir);
    if (!existsSync(fullDir)) continue;
    for (const name of readdirSync(fullDir)) {
      const rel = `${dir}/${name}`;
      if (!expected.has(rel)) stale.push(rel);
    }
  }
  for (const [rel, item] of state.html) {
    if (item.source !== item.next) stale.push(rel);
  }
  if (state.swSource !== state.swNext) stale.push('sw.js');

  if (!stale.length) {
    return { ok: true, changed: false, stale, css: state.files.filter((file) => file.rel.startsWith('css')).length, js: state.files.filter((file) => file.rel.startsWith('js')).length, mapping: state.mapping };
  }
  if (check) return { ok: false, changed: false, stale, mapping: state.mapping };

  for (const dir of HASHED_DIRS) {
    const fullDir = join(webDir, dir);
    rmSync(fullDir, { recursive: true, force: true });
    mkdirSync(fullDir, { recursive: true });
  }
  for (const [rel, content] of expected) {
    writeFileSync(join(webDir, rel), content);
  }
  for (const [rel, item] of state.html) {
    if (item.source !== item.next) writeFileSync(join(webDir, rel), item.next);
  }
  if (state.swSource !== state.swNext) writeFileSync(join(webDir, 'sw.js'), state.swNext);
  return { ok: true, changed: true, stale, css: state.files.filter((file) => file.rel.startsWith('css')).length, js: state.files.filter((file) => file.rel.startsWith('js')).length, mapping: state.mapping };
}

function parseArgs(argv) {
  const options = { web: join(ROOT, 'web'), check: false };
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === '--check') options.check = true;
    else if (argv[i] === '--web') options.web = argv[(i += 1)];
    else throw new Error(`unknown argument: ${argv[i]}`);
  }
  return options;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const options = parseArgs(process.argv.slice(2));
  const result = stampAssets({ webDir: options.web, check: options.check });
  if (!result.ok) {
    console.error(`Hashed assets are stale. Run: node scripts/stamp-assets.mjs\n${result.stale.join('\n')}`);
    process.exit(1);
  }
  console.log(`hashed ${result.css} CSS and ${result.js} JS files${result.changed ? ' (written)' : ''}`);
}
