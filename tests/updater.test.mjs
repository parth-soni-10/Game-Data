// Tests for the desktop updater check: a failed check must retry soon instead
// of hiding a new release until the next launch a day later.
// Run with: node --test tests/updater.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const updates = source('src/shared/updates.rs');
const updater = source('src/updater.rs');

test('a failed update check retries in minutes instead of waiting a day', () => {
  assert.match(updates, /UPDATE_RETRY_AFTER_FAILURE: Duration = Duration::from_secs\(15 \* 60\)/);
  assert.match(updates, /UPDATE_RECHECK_AFTER: Duration = Duration::from_secs\(24 \* 60 \* 60\)/);
  assert.match(updates, /fn recheck_interval\(failed: bool\)/);
  assert.match(updates, /recheck_interval\(shared\.update_check_failed\.load\(Ordering::SeqCst\)\)/);
  assert.match(updates, /failed\.store\(result\.is_err\(\), Ordering::SeqCst\)/);
});

test('update check results and failures are written to the app log', () => {
  assert.match(updates, /info!\("update available: \{version\}"\)/);
  assert.match(updates, /info!\("update check: up to date"\)/);
  assert.match(updates, /warn!\("update check failed: \{err\}"\)/);
});

test('the update check request has a bounded timeout', () => {
  assert.match(updater, /\.timeout\(Duration::from_secs\(20\)\)/);
});
