#!/usr/bin/env node
// Design-token guard for the site CSS.
//
// Raw colour literals are never allowed outside token declarations. Raw spacing
// and radius values are frozen in scripts/css-raw-baseline.json so a new
// one-off value fails this check; tokenising an old rule removes its entry.
//
// Run `node scripts/check-css-tokens.mjs` to check, or add --write-baseline to
// refresh the frozen list after a deliberate, reviewed change.
import { readFileSync, readdirSync, writeFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = fileURLToPath(new URL('..', import.meta.url));
const WEB_DIR = join(ROOT, 'web');
const CSS_DIR = join(WEB_DIR, 'css');
const BASELINE_FILE = join(ROOT, 'scripts', 'css-raw-baseline.json');
const COLOR_RE = /(#[0-9a-fA-F]{3,8}\b|rgba?\(|hsla?\()/;
const SPACING_PROP = /^(margin|padding|gap|row-gap|column-gap)(-|$)/;
const LENGTH_RE = /\b\d*\.?\d+(?:px|rem|em|vh|vw|%)/;

function stripComments(text) {
  return text.replace(/\/\*[\s\S]*?\*\//g, '');
}

function ruleBlocks(css) {
  const blocks = [];
  const re = /([^{}]+)\{([^{}]*)\}/g;
  let match;
  while ((match = re.exec(css))) {
    const selector = match[1].trim().replace(/\s+/g, ' ');
    if (!selector || selector.startsWith('@')) continue;
    blocks.push({ selector, body: match[2] });
  }
  return blocks;
}

function rawLength(value) {
  const stripped = value
    .replace(/var\([^)]*\)/g, '')
    .replace(/\b(?:0|auto|inherit|initial|unset|50%|100%)\b/g, '');
  return LENGTH_RE.test(stripped);
}

export function scanCss({ webDir = WEB_DIR } = {}) {
  const cssDir = join(webDir, 'css');
  const files = readdirSync(cssDir).filter((name) => name.endsWith('.css')).sort();
  const colors = [];
  const raw = [];
  for (const file of files) {
    const source = stripComments(readFileSync(join(cssDir, file), 'utf8'));
    for (const { selector, body } of ruleBlocks(source)) {
      for (const declaration of body.split(';')) {
        const colon = declaration.indexOf(':');
        if (colon < 0) continue;
        const property = declaration.slice(0, colon).trim();
        const value = declaration.slice(colon + 1).trim().replace(/\s+/g, ' ');
        if (!property || property.startsWith('--')) continue;
        const colorChannelToken = /rgba?\(\s*var\(--[a-z0-9-]+\)/.test(value);
        if (COLOR_RE.test(value) && !colorChannelToken) {
          const hexes = [...value.matchAll(/#[0-9a-fA-F]{3,8}\b/g)].map((match) => match[0].toLowerCase());
          const noOtherColor = !/rgba?\(|hsla?\(/i.test(value) && hexes.every((hex) => hex === '#000' || hex === '#000000');
          const grayscaleMask = /mask/.test(property) && noOtherColor;
          if (!grayscaleMask) {
            colors.push({ file, selector, property, value, id: `${file}|${selector}|${property}:${value}` });
          }
        }
        if (SPACING_PROP.test(property) || property === 'border-radius') {
          if (rawLength(value)) {
            const id = `${file}|${selector}|${property}:${value}`;
            raw.push({ file, selector, property, value, id });
          }
        }
      }
    }
  }
  return { colors, raw };
}

export function loadBaseline(file = BASELINE_FILE) {
  try {
    const parsed = JSON.parse(readFileSync(file, 'utf8'));
    return new Set(Array.isArray(parsed) ? parsed : []);
  } catch (_) {
    return new Set();
  }
}

export function checkTokens({ webDir = WEB_DIR, baselineFile = BASELINE_FILE } = {}) {
  const baseline = loadBaseline(baselineFile);
  const { colors, raw } = scanCss({ webDir });
  const newRaw = raw.filter((item) => !baseline.has(item.id));
  return { colors, newRaw, raw, baseline };
}

function main(argv = process.argv.slice(2)) {
  const write = argv.includes('--write-baseline');
  const list = argv.includes('--list');
  if (write) {
    const { colors, raw } = scanCss();
    if (colors.length > 0) {
      console.error(`Refusing to write baseline with ${colors.length} raw colour literal(s):`);
      for (const item of colors) console.error(`  ${item.file}: ${item.selector} { ${item.property}: ${item.value} }`);
      process.exit(1);
    }
    const ids = [...new Set(raw.map((item) => item.id))].sort();
    writeFileSync(BASELINE_FILE, `${JSON.stringify(ids, null, 2)}\n`);
    console.log(`wrote ${ids.length} legacy one-off spacing/radius declarations to ${relative(ROOT, BASELINE_FILE).split(sep).join('/')}`);
    return;
  }
  const { colors, newRaw, raw, baseline } = checkTokens();
  if (list) {
    for (const id of [...baseline].sort()) console.log(id);
    console.log(`# ${baseline.size} legacy entries, ${raw.length} current raw declarations`);
    return;
  }
  let failed = false;
  if (colors.length > 0) {
    failed = true;
    console.error(`Raw colour literals found (${colors.length}). Use a token from site.css or recap.css:`);
    for (const item of colors) console.error(`  ${item.file}: ${item.selector} { ${item.property}: ${item.value} }`);
  }
  if (newRaw.length > 0) {
    failed = true;
    console.error(`New raw spacing/radius values found (${newRaw.length}). Use --space-*/--radius* tokens or review a baseline update:`);
    for (const item of newRaw) console.error(`  ${item.file}: ${item.selector} { ${item.property}: ${item.value} }`);
  }
  if (failed) process.exit(1);
  console.log(`design tokens ok: 0 raw colours, ${raw.length} frozen legacy one-off spacing/radius declarations, 0 new raw values`);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  main();
}
