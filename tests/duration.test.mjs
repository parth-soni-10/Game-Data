// Tests for the web duration formatter in web/js/duration.js.
// Run with: node --test tests/duration.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { clampSeconds, formatDuration, formatFull } from '../web/js/duration.js';

test('formatFull keeps full play time with seconds, zero minutes, one hour and long totals', () => {
  assert.equal(formatFull(0), '0s');
  assert.equal(formatFull(45), '45s');
  assert.equal(formatFull(60), '1m 00s');
  assert.equal(formatFull(73), '1m 13s');
  assert.equal(formatFull(3600), '1h 00m 00s');
  assert.equal(formatFull(3605), '1h 00m 05s');
  assert.equal(formatFull(3661), '1h 01m 01s');
  assert.equal(formatFull(6190), '1h 43m 10s');
  assert.equal(formatFull(10390), '2h 53m 10s');
  assert.equal(formatFull(445507), '123h 45m 07s');
});

test('formatFull never rounds seconds up or keeps negative time', () => {
  assert.equal(formatFull(59.9), '59s');
  assert.equal(formatFull(3600.99), '1h 00m 00s');
  assert.equal(formatFull(-5), '0s');
  assert.equal(formatFull(null), '0s');
  assert.equal(formatFull('nope'), '0s');
  assert.equal(clampSeconds(10390.99), 10390);
});

test('formatDuration stays compact for chart labels and small badges', () => {
  assert.equal(formatDuration(0), '0s');
  assert.equal(formatDuration(59), '59s');
  assert.equal(formatDuration(60), '1m');
  assert.equal(formatDuration(6190), '1h 43m');
  assert.equal(formatDuration(10390), '2h 53m');
  assert.equal(formatDuration(445507), '123h 45m');
});
