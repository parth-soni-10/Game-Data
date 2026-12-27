#!/usr/bin/env node
// Minify the website CSS and JS with esbuild.
//
// The minified copies are written to .min/css and .min/js for the build. They
// are intermediates only and stay out of git. scripts/stamp-assets.mjs uses the
// same minifyCss and minifyJs helpers, then hashes the minified text into
// web/css/hashed and web/js/hashed.
//
// Run `node scripts/minify-assets.mjs` to write the minified intermediates.

import { mkdirSync, readFileSync, readdirSync, rmSync, writeFileSync } from 'node:fs';
import { join } from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';
import { transformSync } from 'esbuild';

const ROOT = fileURLToPath(new URL('..', import.meta.url));

function readLf(file) {
  return readFileSync(file, 'utf8').replace(/\r\n/g, '\n');
}

export function minifyCss(text) {
  return transformSync(text, {
    loader: 'css',
    minify: true,
    legalComments: 'none',
    charset: 'utf8',
  }).code.trimEnd();
}

export function minifyJs(text) {
  return transformSync(text, {
    loader: 'js',
    minify: true,
    legalComments: 'none',
    charset: 'utf8',
  }).code.trimEnd();
}

function minifyFolder(dir, minify) {
  const files = [];
  const names = readdirSync(dir)
    .filter((name) => name.endsWith(dir.endsWith('css') ? '.css' : '.js'))
    .sort();
  for (const name of names) {
    const source = readLf(join(dir, name));
    const content = minify(source);
    files.push({ name, sourceBytes: Buffer.byteLength(source), content, bytes: Buffer.byteLength(content) });
  }
  return files;
}

// Compute the minified CSS and JS without writing anything.
export function minifiedSources(webDir) {
  const css = minifyFolder(join(webDir, 'css'), minifyCss);
  const js = minifyFolder(join(webDir, 'js'), minifyJs);
  const before = [...css, ...js].reduce((sum, file) => sum + file.sourceBytes, 0);
  const after = [...css, ...js].reduce((sum, file) => sum + file.bytes, 0);
  return { css, js, before, after };
}

// Write the minified intermediates to outDir/css and outDir/js.
export function minifyAssets({ webDir = join(ROOT, 'web'), outDir = join(ROOT, '.min') } = {}) {
  const { css, js, before, after } = minifiedSources(webDir);
  rmSync(outDir, { recursive: true, force: true });
  for (const folder of ['css', 'js']) {
    mkdirSync(join(outDir, folder), { recursive: true });
  }
  for (const file of css) writeFileSync(join(outDir, 'css', file.name), file.content);
  for (const file of js) writeFileSync(join(outDir, 'js', file.name), file.content);
  return { css: css.length, js: js.length, before, after, outDir };
}

function parseArgs(argv) {
  const options = { web: join(ROOT, 'web'), out: join(ROOT, '.min') };
  for (let i = 0; i < argv.length; i += 1) {
    if (argv[i] === '--web') options.web = argv[(i += 1)];
    else if (argv[i] === '--out') options.out = argv[(i += 1)];
    else throw new Error(`unknown argument: ${argv[i]}`);
  }
  return options;
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  const options = parseArgs(process.argv.slice(2));
  const result = minifyAssets({ webDir: options.web, outDir: options.out });
  console.log(`minified ${result.css} CSS and ${result.js} JS files: ${result.before} -> ${result.after} bytes`);
}
