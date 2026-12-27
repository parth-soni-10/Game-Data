// Tests for scripts/release-notes.mjs and the real 2.19.0 changelog notes.
// Run with: node --test tests/release-notes.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import {
  buildReleaseNotes,
  cargoVersion,
  normalizeSignature,
  releaseNotes,
  versionSection,
} from '../scripts/release-notes.mjs';

const root = new URL('..', import.meta.url);
const changelog = readFileSync(new URL('../CHANGELOG.md', import.meta.url), 'utf8');
const toml = readFileSync(new URL('../Cargo.toml', import.meta.url), 'utf8');
const workflow = readFileSync(new URL('../.github/workflows/release.yml', import.meta.url), 'utf8');
const version = cargoVersion(toml);

test('the current Cargo version has real CHANGELOG notes for the shipped features', () => {
  assert.equal(version, '2.21.0');
  const section = versionSection(changelog, version);
  const expected = [
    'AI session notes',
    'Shelves and tier lists',
    'Discord Rich Presence and external alerts',
    'Launcher, favourites and game details',
    'Wider emulator detection',
    'Manual web and phone sessions',
    'Daily limits and break reminders',
    'Screenshot markup and HDR capture',
    'Encrypted device pairing',
    'Away auto-pause',
    'Sleep, hibernate and lid guard',
    'Crash-safe sessions',
    'Splash-screen game chaining',
    'Xbox, Microsoft Store, Game Pass and Amazon libraries',
    'Launcher and helper exclusion',
    'Per-game private mode',
    'Hours from before Game Hours',
    'Recorded vs active input',
    'Save-file calibration',
    'Detection log for bug reports',
  ];
  for (const title of expected) {
    assert.ok(section.includes(`**${title}.`), `missing 2.21.0 notes for ${title}`);
  }
  assert.ok((section.match(/^- /gm) || []).length >= 20, 'every batch item has notes');
});

test('releaseNotes keeps the real section and adds the build, credit and signature footer', () => {
  const notes = buildReleaseNotes({
    root: fileURLToPath(new URL('..', import.meta.url)),
    sha: 'abc123',
    signature: 'unsigned',
  });
  assert.match(notes, /^- \*\*AI session notes\.\*\*/);
  assert.match(notes, /Shelves and tier lists/);
  assert.match(notes, /Sessions can draft a note from real facts on this PC/);
  assert.match(notes, /Save-file calibration/);
  assert.match(notes, /Detection log for bug reports/);
  assert.match(notes, /Automated Windows build from main at commit abc123\./);
  assert.match(notes, /Aarson13 \(Aaradhya\)/);
  assert.match(notes, /Parth Soni \(parth-soni-10\)/);
  assert.match(notes, /Code signature: unsigned\./);
  assert.equal(notes.endsWith('\n'), true);
});

test('missing or empty changelog sections fail loudly and signatures normalize', () => {
  assert.throws(() => versionSection('## 1.0.0\n\n- Old\n', '2.19.0'), /no section for 2\.19\.0/);
  assert.throws(() => versionSection('## 2.19.0\n\n## 2.18.0\n- Old\n', '2.19.0'), /section for 2\.19\.0 is empty/);
  assert.throws(() => cargoVersion('name = "x"'), /no package version/);
  assert.equal(normalizeSignature('Signed'), 'signed');
  assert.equal(normalizeSignature('weird'), 'not stated');
  const notes = releaseNotes({ markdown: '## 1.0.0\n\n- One\n', version: '1.0.0', signature: 'signed' });
  assert.match(notes, /Code signature: signed\./);
});

test('the Release workflow uses the changelog notes file instead of generic automated notes', () => {
  assert.match(workflow, /node scripts\/release-notes\.mjs --sha "\$\{\{ github\.sha \}\}" --signature "\$signature" --output \$notesPath/);
  assert.match(workflow, /--notes-file \$notesPath/);
  assert.doesNotMatch(workflow, /--notes "Automated Windows build/);
});
