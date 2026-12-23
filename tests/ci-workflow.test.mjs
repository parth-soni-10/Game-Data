// Tests for the CI workflow files. GitHub cancels a hosted macOS job that
// waits about 15 minutes for a runner, so the macOS check must not be part of
// the push CI run.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync, existsSync } from 'node:fs';

const workflow = (name) => readFileSync(new URL(`../.github/workflows/${name}`, import.meta.url), 'utf8');
const ci = workflow('ci.yml');
const macos = workflow('macos-portable.yml');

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

test('the push CI run still checks Windows, portable Ubuntu and the web tests', () => {
  for (const job of ['check', 'portable', 'web']) {
    assert.ok(jobBlock(ci, job).length > 0);
  }
  assert.match(ci, /on:\s*\n\s+pull_request:/);
  assert.match(ci, /branches:\s*\[main\]/);
});

test('the macOS check runs only on demand and is allowed to fail', () => {
  const macosFile = '.github/workflows/macos-portable.yml';
  assert.ok(existsSync(new URL(`../${macosFile}`, import.meta.url)));
  assert.match(macos, /^on:\s*\n\s+workflow_dispatch:\s*$/m);
  assert.doesNotMatch(macos, /^\s+push:/m);
  const job = jobBlock(macos, 'portable-macos');
  assert.match(job, /runs-on:\s*macos-latest/);
  assert.match(job, /continue-on-error:\s*true/);
  assert.match(job, /cargo check --all-targets --locked/);
});
