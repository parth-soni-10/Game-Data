// Guard for the desktop Library "RUNNING NOW" label: it must follow the live
// tracker snapshot, not the cached scan result from scan time.
// Run with: node --test tests/desktop-library.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const source = (path) => readFileSync(new URL(`../${path}`, import.meta.url), 'utf8');
const library = source('src/ui/library.rs');
const scan = source('src/scan.rs');

test('the Library row takes the running state as a parameter, not the old scan flag', () => {
  assert.match(library, /fn library_row\([\s\S]*?running: bool,/);
  assert.match(library, /let note = if running \{/);
  assert.doesNotMatch(library, /if game\.running \{/);
});

test('the Library asks the live snapshot for each row', () => {
  assert.match(scan, /pub fn is_running_now\(\r?\n    game: &ScannedGame,\r?\n    live: &\[crate::detector::LiveSession\],\r?\n    detected: &\[crate::gamedetect::AutoGame\],\r?\n\) -> bool/);
  assert.match(library, /let running_games = snapshot\.detected_running;/);
  assert.match(library, /let running =\s*crate::scan::is_running_now\(game, &live, &running_games\);/);
  assert.doesNotMatch(library, /is_running_now\(game, &live, &detected\)/);
  assert.match(
    library,
    /library_row\(\s*ui,\s*game,\s*running,\s*&mut tracked,\s*poster\.as_ref\(\),\s*icon\.as_ref\(\),\s*LibraryRowOptions\s*\{[\s\S]*?\},?\s*\)/,
  );
});
