// Device list dashboard markup, shared summary rows and formatting checks.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { deviceKindLabel, deviceWhenText } from '../web/js/insights.js';

const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');

test('device kind labels distinguish the web or phone browser from desktop PCs', () => {
  assert.equal(deviceKindLabel({ name: 'Game Hours Web', kind: 'web' }), 'Web or phone');
  assert.equal(deviceKindLabel({ name: 'Game Hours Web', kind: 'pc' }), 'Web or phone');
  assert.equal(deviceKindLabel({ name: 'Parth-PC', kind: 'pc' }), 'Desktop PC');
  assert.equal(deviceKindLabel(null), 'Desktop PC');
  assert.equal(deviceWhenText('not-a-date'), '');
  const when = deviceWhenText('2026-12-16T10:15:00Z');
  assert.ok(when.length > 0);
  assert.match(when, /2026/);
});

test('the dashboard Manage page shows a synced device list with names, kinds and last sync time', () => {
  const html = read('web/dashboard.html');
  const js = read('web/js/insights.js');
  const css = read('web/css/extras.css');
  assert.match(html, /<div class="devices-panel" id="devices-panel" aria-labelledby="devices-title">/);
  assert.match(html, /<h3 id="devices-title">Synced devices<\/h3>/);
  assert.match(html, /Every PC and the web or phone browser that synced with your key/);
  assert.match(html, /<ul class="devices-list" id="devices-list" role="list"><\/ul>/);
  assert.match(html, /id="devices-empty" hidden/);
  const manageStart = html.indexOf('id="manage"');
  const panel = html.indexOf('id="devices-panel"');
  const insightsStart = html.indexOf('id="insights-extra"');
  assert.ok(manageStart >= 0 && panel > manageStart && panel < insightsStart, 'device panel sits in the Manage games section');
  assert.match(js, /function renderDevices\(devices\)/);
  assert.match(js, /renderDevices\(summary\.devices\)/);
  assert.match(js, /Last synced \$\{when\}/);
  assert.match(js, /deviceKindLabel\(device\)/);
  assert.match(css, /\.devices-panel \{/);
  assert.match(css, /\.device-item \{/);
  assert.match(css, /\.device-item__meta \{/);
  assert.match(read('web/help/web-dashboard.html'), /Synced devices|synced devices|device list/i);
});
