// Tests for the public open-source page and its real paths and facts.
// Run with: node --test tests/open-source-page.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const html = read('web/open-source.html');
const license = read('LICENSE');
const config = read('src/config.rs');
const main = read('src/main.rs');
const settings = read('src/ui/settings.rs');
const readme = read('README.md');

test('the open-source page carries the real MIT licence and repository links', () => {
  assert.match(license, /^MIT License\n\nCopyright \(c\) 2026 Parth Soni/);
  assert.match(html, /<title>Open source: Game Hours code, licence and data<\/title>/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours.pages.dev\/open-source">/);
  assert.match(html, /<h1>Open source<\/h1>/);
  assert.match(html, /MIT License/);
  assert.match(html, /Copyright \(c\) 2026 Parth Soni/);
  assert.match(html, /https:\/\/github\.com\/parth-soni-10\/Game-Data\/blob\/main\/LICENSE/);
  assert.match(html, /https:\/\/github\.com\/parth-soni-10\/Game-Data\/issues/);
  assert.match(html, /https:\/\/github\.com\/parth-soni-10\/Game-Data\/releases/);
  assert.match(html, /src\//);
  assert.match(html, /web\//);
  assert.match(html, /tests\//);
  assert.match(html, /installer\//);
  assert.match(html, /Made by Parth and Aaradhya/);
});

test('the page lists the real data locations and files from the app code', () => {
  assert.match(config, /env::var_os\("GAMEHOURS_HOME"\)/);
  assert.match(config, /join\("GameHours"\)/);
  assert.match(config, /join\("config\.json"\)/);
  assert.match(config, /join\("sessions\.json"\)/);
  assert.match(config, /join\("extras\.json"\)/);
  assert.match(main, /join\("backups"\)/);
  assert.match(main, /prune_daily_backups\(&mut backups, 30\)/);
  for (const text of [
    '%APPDATA%\\GameHours',
    '%LOCALAPPDATA%\\GameHours',
    'GAMEHOURS_HOME',
    'data/',
    'sessions.db',
    'sessions.json',
    'config.json',
    'games.json',
    'extras.json',
    'backups/sessions-YYYY-MM-DD.json',
    'sessions-export-*.json',
    'sessions-export-*.csv',
    'backups/pre-restore-*.json',
    'backups/pre-restore-*.db',
    'Settings &rarr; Data &amp; maintenance',
  ]) {
    assert.ok(html.includes(text), 'missing real data fact: ' + text);
  }
  assert.match(settings, /"Open folder"/);
  assert.match(settings, /"Export JSON"/);
  assert.match(settings, /"Export CSV"/);
  assert.match(settings, /Restore backup/);
  for (const fact of ['Open folder', 'Export JSON', 'Export CSV', 'Restore backup']) {
    assert.ok(html.includes(fact), 'missing app control: ' + fact);
  }
  assert.match(readme, /Data lives next to the executable when that folder is writable/);
  assert.match(readme, /30 kept/);
});

test('the page explains backups, the daily rotation and the restore safety copy', () => {
  assert.match(html, /the newest 30 dated files/);
  assert.match(html, /quit Game Hours from the tray/);
  assert.match(html, /Closing the app first makes sure SQLite has finished writing its database files\./);
  assert.match(html, /saves a safety copy as <code>backups\/pre-restore-\*\.json<\/code> and <code>backups\/pre-restore-\*\.db<\/code> first/);
  assert.match(html, /not the whole folder, so keep a full folder copy/);
  assert.match(html, /href="\/privacy"/);
  assert.match(html, /href="\/help\/why-is-my-playtime-wrong"/);
  assert.match(html, /<script src="\/js\/hashed\/suggest\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.match(html, /<script src="\/js\/hashed\/tooltip\.[0-9a-f]{12}\.js" defer><\/script>/);
});
