import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const installer = (name) => readFileSync(new URL(`../installer/${name}`, import.meta.url), 'utf8');
const install = installer('install.ps1');
const uninstall = installer('uninstall.ps1');

test('install.ps1 points the shortcuts at the installed copy', () => {
  assert.match(install, /Copy-Item -Force \$Source \$exe/);
  assert.match(install, /\$shortcut\.TargetPath = \$exe/);
  assert.match(install, /\$desktopShortcut\.TargetPath = \$exe/);
});

test('install.ps1 registers autostart with the minimized flag and leaves shortcuts normal', () => {
  const runLine = install.split(/\r?\n/).find((line) => line.includes("-Name 'GameHours'"));
  assert.ok(runLine, 'the Run value must exist');
  assert.ok(runLine.includes('--minimized'), `Run value lacks --minimized: ${runLine}`);
  assert.doesNotMatch(install, /\$shortcut\.Arguments\s*=/);
  assert.doesNotMatch(install, /\$desktopShortcut\.Arguments\s*=/);
});

test('install.ps1 finds the release executable name and stops a running copy first', () => {
  assert.match(install, /gamehours-windows-x64\.exe/);
  assert.match(install, /target\\release\\gamehours\.exe/);
  assert.match(install, /Stop-Process/);
  assert.match(install, /while \(\(Get-Process gamehours/);
  assert.ok(install.indexOf('Stop-Process') < install.indexOf('Copy-Item -Force \$Source \$exe'));
});

test('uninstall.ps1 waits for the app to exit before deleting the exe', () => {
  assert.match(uninstall, /Stop-Process/);
  assert.match(uninstall, /while \(\(Get-Process gamehours/);
  assert.match(uninstall, /Remove-Item -Force \$exe/);
});

test('uninstall.ps1 removes the app but keeps user data', () => {
  assert.doesNotMatch(uninstall, /Remove-Item\s+-Recurse[^\r\n]*GameHours/i);
  assert.match(uninstall, /Get-ChildItem -Force \$dest/);
  assert.match(uninstall, /left in place/);
});

test('uninstall.ps1 removes the shortcuts and the startup entry', () => {
  assert.match(uninstall, /Start Menu\\Programs\\Game Hours\.lnk/);
  assert.match(uninstall, /\[Environment\]::GetFolderPath\('Desktop'\)[^\r\n]*Game Hours\.lnk/);
  assert.match(uninstall, /Remove-ItemProperty[^\r\n]*GameHours/);
});
