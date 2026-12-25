// Tests for scripts/release-notes.mjs and the real 2.18.0 changelog notes.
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

test('the current Cargo version has real CHANGELOG notes for UI details, friends and screenshots', () => {
  assert.equal(version, '2.18.0');
  const section = versionSection(changelog, version);
  assert.match(section, /UI details pass/);
  assert.match(section, /account menu opens from the click point/);
  assert.match(section, /theme toggle wipes/);
  assert.match(section, /Friends and live presence/);
  assert.match(section, /adds friends by public username/);
  assert.match(section, /presence heartbeat|sends a heartbeat/);
  assert.match(section, /Local game screenshots/);
  assert.match(section, /Ctrl\+Alt\+S/);
  assert.match(section, /never uploaded/);
  assert.ok((section.match(/^- /gm) || []).length >= 4, 'older local-only notes stay in the same section');
});

test('releaseNotes keeps the real section and adds the build, credit and signature footer', () => {
  const notes = buildReleaseNotes({
    root: new URL('..', import.meta.url).pathname,
    sha: 'abc123',
    signature: 'unsigned',
  });
  assert.match(notes, /^- \*\*UI details pass\.\*\*/);
  assert.match(notes, /Friends and live presence/);
  assert.match(notes, /Local game screenshots/);
  assert.match(notes, /Automated Windows build from main at commit abc123\./);
  assert.match(notes, /Aarson13 \(Aaradhya\)/);
  assert.match(notes, /Parth Soni \(parth-soni-10\)/);
  assert.match(notes, /Code signature: unsigned\./);
  assert.equal(notes.endsWith('\n'), true);
});

test('missing or empty changelog sections fail loudly and signatures normalize', () => {
  assert.throws(() => versionSection('## 1.0.0\n\n- Old\n', '2.18.0'), /no section for 2\.18\.0/);
  assert.throws(() => versionSection('## 2.18.0\n\n## 2.17.0\n- Old\n', '2.18.0'), /section for 2\.18\.0 is empty/);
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
