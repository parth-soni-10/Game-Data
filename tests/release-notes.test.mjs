// Tests for scripts/release-notes.mjs and the real 2.19.0 changelog notes.
// Run with: node --test tests/release-notes.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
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

test('the current Cargo version has real CHANGELOG notes for copied sessions and the leaderboard banner', () => {
  assert.equal(version, '2.19.0');
  const section = versionSection(changelog, version);
  assert.match(section, /Copied sessions no longer land on a new account/);
  assert.match(section, /same game, start time, end time and length/);
  assert.match(section, /another profile/);
  assert.match(section, /Leaderboard sharing banner/);
  assert.match(section, /Turn sharing|turn it on or off/);
  assert.match(section, /refreshes the public lists in place/);
  assert.match(section, /keeps the previous state/);
  assert.match(section, /only opted-in players appear on the leaderboard/);
  assert.ok((section.match(/^- /gm) || []).length >= 2, 'both shipped changes have notes');
});

test('releaseNotes keeps the real section and adds the build, credit and signature footer', () => {
  const notes = buildReleaseNotes({
    root: new URL('..', import.meta.url).pathname,
    sha: 'abc123',
    signature: 'unsigned',
  });
  assert.match(notes, /^- \*\*Copied sessions no longer land on a new account\.\*\*/);
  assert.match(notes, /Leaderboard sharing banner/);
  assert.match(notes, /same game, start time, end time and length/);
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
