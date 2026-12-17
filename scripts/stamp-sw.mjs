#!/usr/bin/env node
// Stamp web/sw.js from the build.
//
// The stamp is the Cargo version plus a hash of every file under web/.
// Any web change therefore gets a new cache name, so an installed service
// worker cannot keep old shell files.
//
// Run `node scripts/stamp-sw.mjs` to write the stamp.
// Run `node scripts/stamp-sw.mjs --check` to fail when the stamp is stale.

import { createHash } from 'node:crypto';
import { readdirSync, readFileSync, statSync, writeFileSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const ROOT = fileURLToPath(new URL('..', import.meta.url));
const SKIP_ROOT = new Set(['sw.js', '_worker.js']);
const SKIP_DIRS = new Set(['.wrangler', 'node_modules']);

function listFiles(dir, base = dir, out = []) {
  const names = readdirSync(dir).sort();
  for (const name of names) {
    const full = join(dir, name);
    const stat = statSync(full);
    if (stat.isDirectory()) {
      if (!SKIP_DIRS.has(name)) listFiles(full, base, out);
      continue;
    }
    if (dir === base && SKIP_ROOT.has(name)) continue;
    out.push(full);
  }
  return out;
}

export function readCargoVersion(cargoFile) {
  const text = readFileSync(cargoFile, 'utf8');
  const match = text.match(/^version\s*=\s*"([^"]+)"/m);
  if (!match) throw new Error(`version missing from ${cargoFile}`);
  return match[1];
}

const TEXT_FILE = /\.(?:html|css|js|mjs|json|webmanifest|txt|vtt|svg|xml|md)$/i;

function isTextFile(rel) {
  const name = rel.split('/').pop();
  return name === '_headers' || TEXT_FILE.test(name);
}

// Text files are hashed with LF line endings so a Windows checkout and a
// Linux checkout of the same commit produce the same stamp.
function stableBytes(file, rel) {
  const raw = readFileSync(file);
  if (!isTextFile(rel)) return raw;
  return Buffer.from(raw.toString('utf8').replace(/\r\n/g, '\n'), 'utf8');
}

export function computeStamp(webDir, version) {
  const hash = createHash('sha256');
  for (const file of listFiles(webDir)) {
    const rel = relative(webDir, file).split(sep).join('/');
    hash.update(rel);
    hash.update('\0');
    hash.update(stableBytes(file, rel));
    hash.update('\0');
  }
  return `${version}-${hash.digest('hex').slice(0, 12)}`;
}

export function stampWeb(webDir, version, { check = false } = {}) {
  const swFile = join(webDir, 'sw.js');
  const source = readFileSync(swFile, 'utf8');
  const next = computeStamp(webDir, version);
  const updated = source.replace(
    /^const VERSION = '[^']*';$/m,
    `const VERSION = '${next}';`,
  );
  if (updated === source) {
    if (!source.includes(`const VERSION = '${next}';`)) {
      throw new Error('version stamp missing from sw.js');
    }
    return { ok: true, stamp: next, changed: false };
  }
  if (check) return { ok: false, stamp: next, changed: true };
  writeFileSync(swFile, updated);
  return { ok: true, stamp: next, changed: true };
}

function parseArgs(argv) {
  const options = {
    web: join(ROOT, 'web'),
    cargo: join(ROOT, 'Cargo.toml'),
    check: false,
  };
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === '--check') options.check = true;
    else if (argv[i] === '--web') options.web = argv[(i += 1)];
    else if (argv[i] === '--cargo') options.cargo = argv[(i += 1)];
    else throw new Error(`unknown argument: ${argv[i]}`);
  }
  return options;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const options = parseArgs(process.argv.slice(2));
  const version = readCargoVersion(options.cargo);
  const result = stampWeb(options.web, version, { check: options.check });
  if (!result.ok) {
    console.error(
      `web/sw.js stamp is stale. Run: node scripts/stamp-sw.mjs (expected ${result.stamp})`,
    );
    process.exit(1);
  }
  console.log(`sw.js stamp ${result.stamp}${result.changed ? ' (written)' : ''}`);
}
