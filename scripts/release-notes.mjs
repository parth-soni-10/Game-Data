#!/usr/bin/env node
// Builds the GitHub Release notes from the current version section of
// CHANGELOG.md, followed by the build and credit footer. The Release workflow
// runs this before `gh release create --notes-file`.
import { readFileSync, writeFileSync } from 'node:fs';
import { fileURLToPath, pathToFileURL } from 'node:url';
import path from 'node:path';

const ROOT = fileURLToPath(new URL('..', import.meta.url));

export function cargoVersion(toml) {
  const match = String(toml || '').match(/^version\s*=\s*"([^"]+)"/m);
  const version = match ? match[1].trim() : '';
  if (!version) throw new Error('Cargo.toml has no package version');
  return version;
}

export function versionSection(markdown, version) {
  const lines = String(markdown || '').split(/\r?\n/);
  const wanted = String(version || '').trim();
  if (!wanted) throw new Error('Missing version for changelog notes');
  const start = lines.findIndex((line) => {
    const trimmed = line.trim();
    return trimmed === `## ${wanted}` || trimmed.startsWith(`## ${wanted} `);
  });
  if (start === -1) throw new Error(`CHANGELOG.md has no section for ${wanted}`);
  let end = lines.length;
  for (let index = start + 1; index < lines.length; index += 1) {
    if (/^##\s/.test(lines[index])) {
      end = index;
      break;
    }
  }
  const body = lines.slice(start + 1, end).join('\n').trim();
  if (!body) throw new Error(`CHANGELOG.md section for ${wanted} is empty`);
  return body;
}

export function normalizeSignature(value) {
  const text = String(value || '').trim().toLowerCase();
  return text === 'signed' || text === 'unsigned' ? text : 'not stated';
}

export function releaseNotes({ markdown, version, sha = '', signature = 'not stated' }) {
  const notes = versionSection(markdown, version);
  const commit = String(sha || '').trim();
  const at = commit ? ` at commit ${commit}` : '';
  return [
    notes,
    '',
    '---',
    '',
    `Automated Windows build from main${at}. The app is general: it reads the Windows and store records of the PC it runs on and is not tied to one PC. This app began as a Python project by Aarson13 (Aaradhya). The Rust version is built and kept by Parth Soni (parth-soni-10). Code signature: ${normalizeSignature(signature)}.`,
    '',
  ].join('\n');
}

function parseArgs(argv) {
  const options = { version: '', sha: '', signature: 'not stated', changelog: '', output: '' };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === '--version') options.version = String(argv[++i] ?? '');
    else if (arg === '--sha') options.sha = String(argv[++i] ?? '');
    else if (arg === '--signature') options.signature = String(argv[++i] ?? 'not stated');
    else if (arg === '--changelog') options.changelog = String(argv[++i] ?? '');
    else if (arg === '--output') options.output = String(argv[++i] ?? '');
    else throw new Error(`Unknown option: ${arg}`);
  }
  return options;
}

export function buildReleaseNotes({ root = ROOT, version = '', sha = '', signature = 'not stated' } = {}) {
  const changelog = readFileSync(path.join(root, 'CHANGELOG.md'), 'utf8');
  const toml = readFileSync(path.join(root, 'Cargo.toml'), 'utf8');
  return releaseNotes({
    markdown: changelog,
    version: version || cargoVersion(toml),
    sha,
    signature,
  });
}

function main() {
  const options = parseArgs(process.argv.slice(2));
  const changelogPath = options.changelog ? path.resolve(options.changelog) : '';
  const toml = readFileSync(path.join(ROOT, 'Cargo.toml'), 'utf8');
  const markdown = changelogPath ? readFileSync(changelogPath, 'utf8') : readFileSync(path.join(ROOT, 'CHANGELOG.md'), 'utf8');
  const text = releaseNotes({
    markdown,
    version: options.version || cargoVersion(toml),
    sha: options.sha,
    signature: options.signature,
  });
  if (options.output) writeFileSync(options.output, text, 'utf8');
  else process.stdout.write(text);
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  try {
    main();
  } catch (error) {
    console.error(error.message);
    process.exitCode = 1;
  }
}
