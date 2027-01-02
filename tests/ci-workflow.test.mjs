// Tests for the CI workflow files.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const workflow = (name) => readFileSync(new URL(`../.github/workflows/${name}`, import.meta.url), 'utf8');
const ci = workflow('ci.yml');
const release = workflow('release.yml');

// The indented block of one top-level job in a workflow file.
function jobBlock(text, name) {
  const lines = text.split(/\r?\n/);
  const start = lines.findIndex((line) => line === `  ${name}:`);
  assert.ok(start >= 0, `job ${name} must exist`);
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((line) => /^  \S/.test(line));
  return rest.slice(0, end === -1 ? rest.length : end).join('\n');
}

test('the push CI run has no macOS job that can be cancelled while queued', () => {
  assert.doesNotMatch(ci, /runs-on:\s*macos/);
  assert.doesNotMatch(ci, /^\s+portable-macos:/m);
});

test('the push CI run still checks Windows and the web tests', () => {
  for (const job of ['check', 'web']) {
    assert.ok(jobBlock(ci, job).length > 0);
  }
  assert.match(ci, /on:\s*\n\s+pull_request:/);
  assert.match(ci, /branches:\s*\[main\]/);
});

test('the Linux x86_64 release job sits beside the Windows release and CI dry-runs the same build', () => {
  const linux = jobBlock(release, 'linux-release');
  assert.match(linux, /needs:\s*\[gate, windows-release\]/);
  assert.match(linux, /runs-on:\s*ubuntu-latest/);
  assert.match(linux, /libgtk-3-dev libayatana-appindicator3-dev librsvg2-dev/);
  assert.match(linux, /cargo test --locked/);
  assert.match(linux, /cargo build --release --locked/);
  for (const asset of ['gamehours-linux-x64', 'gamehours-linux-x64.tar.gz', 'gamehours-linux-x64.sha256']) {
    assert.ok(linux.includes(asset), `Linux release job must handle ${asset}`);
  }
  assert.match(linux, /gh release upload/);
  const portable = jobBlock(ci, 'portable');
  assert.match(portable, /cargo build --release --locked/);
  assert.match(portable, /gamehours-linux-x64\.tar\.gz/);
  assert.match(portable, /gamehours-linux-x64\.sha256/);
});
