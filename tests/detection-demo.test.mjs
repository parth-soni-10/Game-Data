// Tests for the interactive "How detection works" demo page.
// Run with: node --test tests/detection-demo.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const html = readFileSync(new URL('../web/how-detection-works.html', import.meta.url), 'utf8');
const source = readFileSync(new URL('../web/js/detection-demo.js', import.meta.url), 'utf8');
const config = readFileSync(new URL('../src/config.rs', import.meta.url), 'utf8');
const detector = readFileSync(new URL('../src/detector.rs', import.meta.url), 'utf8');
const gamedetect = readFileSync(new URL('../src/gamedetect.rs', import.meta.url), 'utf8');

function makeEl(tag = 'div') {
  let text = '';
  const listeners = new Map();
  const classes = new Set();
  const attrs = new Map();
  const el = {
    tagName: tag.toUpperCase(),
    id: '',
    value: '',
    checked: false,
    children: [],
    dataset: {},
    classList: {
      add(...names) { for (const name of names) classes.add(name); },
      remove(...names) { for (const name of names) classes.delete(name); },
      contains(name) { return classes.has(name); },
    },
    addEventListener(type, fn) {
      if (!listeners.has(type)) listeners.set(type, []);
      listeners.get(type).push(fn);
    },
    dispatch(type) { for (const fn of listeners.get(type) || []) fn({ target: el }); },
    setAttribute(name, value) { attrs.set(name, String(value)); },
    getAttribute(name) { return attrs.has(name) ? attrs.get(name) : null; },
    appendChild(child) { this.children.push(child); return child; },
    append(...items) { this.children.push(...items); },
  };
  Object.defineProperty(el, 'className', {
    get() { return [...classes].join(' '); },
    set(value) {
      classes.clear();
      for (const name of String(value).split(/\s+/).filter(Boolean)) classes.add(name);
    },
  });
  Object.defineProperty(el, 'textContent', {
    get() { return text; },
    set(value) { text = String(value); if (text === '') this.children = []; },
  });
  return el;
}

function runDemo() {
  const signals = {};
  for (const key of ['steamPath', 'gameFiles', 'hasWindow', 'foreground', 'fullscreen', 'gameClass', 'threeD', 'engineModule', 'gameRuntime', 'aggressive']) {
    const input = makeEl('input');
    input.checked = true;
    input.setAttribute('data-signal', key);
    signals[key] = input;
  }
  const ids = ['demo-quest-verdict', 'demo-quest-score', 'demo-quest-reasons', 'demo-quest-path', 'demo-scenario-result'];
  const els = Object.fromEntries(ids.map((id) => [id, makeEl()]));
  const radios = ['focused', 'alt-tab-default', 'alt-tab-focus-only', 'idle-2', 'idle-5', 'idle-30', 'exit', 'sleep'].map((value) => {
    const input = makeEl('input');
    input.value = value;
    input.checked = value === 'focused';
    return input;
  });
  const document = {
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
    createTextNode(text) { return { nodeType: 3, textContent: String(text) }; },
    querySelector(selector) {
      const signal = /^\[data-signal="([^"]+)"\]$/.exec(selector);
      if (signal) return signals[signal[1]] || null;
      if (selector === 'input[name="demo-scenario"]:checked') return radios.find((input) => input.checked) || null;
      return null;
    },
    querySelectorAll(selector) {
      if (selector === '[data-signal]') return Object.values(signals);
      if (selector === 'input[name="demo-scenario"]') return radios;
      return [];
    },
  };
  const window = {};
  vm.runInNewContext(source, { window, document, console }, { filename: 'detection-demo.js' });
  return { window, document, signals, els, radios };
}

function flatten(node, out = []) {
  if (!node) return out;
  if (node.textContent) out.push(node.textContent);
  for (const child of node.children || []) flatten(child, out);
  return out;
}

test('the demo page states the real defaults from the Rust source', () => {
  const poll = Number(config.match(/poll_seconds:\s*(\d+)/)?.[1]);
  const grace = Number(config.match(/grace_seconds:\s*(\d+)/)?.[1]);
  const idle = Number(config.match(/idle_pause_seconds:\s*(\d+)/)?.[1]);
  const autoClose = Number(detector.match(/AUTO_CLOSE_IDLE_SECONDS: i64 = (\d+)/)?.[1]);
  const activeInput = Number(detector.match(/ACTIVE_INPUT_SECONDS: u64 = (\d+)/)?.[1]);
  const maxGap = Number(detector.match(/MAX_CREDIT_GAP_SECONDS: i64 = (\d+)/)?.[1]);
  const threshold = Number(gamedetect.match(/SCORE_THRESHOLD: i32 = (\d+)/)?.[1]);
  assert.equal(poll, 1);
  assert.equal(grace, 60);
  assert.equal(idle, 300);
  assert.equal(autoClose, 1800);
  assert.equal(activeInput, 60);
  assert.equal(maxGap, 60);
  assert.equal(threshold, 8);
  assert.match(config, /Setting::CountOnlyFocused/);
  assert.match(config, /!config\.enabled\(Setting::CountOnlyFocused\)/);
  const demo = runDemo();
  const d = demo.window.GHDetectionDemo.DEFAULTS;
  assert.equal(d.pollSeconds, poll);
  assert.equal(d.graceSeconds, grace);
  assert.equal(d.idlePauseSeconds, idle);
  assert.equal(d.autoCloseIdleSeconds, autoClose);
  assert.equal(d.activeInputSeconds, activeInput);
  assert.equal(d.maxCreditGapSeconds, maxGap);
  assert.equal(d.scoreThreshold, threshold);
  assert.equal(d.countOnlyFocusedDefault, false);
  assert.equal(d.aggressiveDefault, true);

  assert.match(html, /<title>How Game Hours detects games: interactive demo<\/title>/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours.pages.dev\/how-detection-works">/);
  assert.match(html, /<h1>How detection works<\/h1>/);
  assert.match(html, /Every 1 second/);
  assert.match(html, /60 seconds/);
  assert.match(html, /5 minutes/);
  assert.match(html, /30 minutes idle/);
  assert.match(html, /<script src="\/js\/hashed\/detection-demo\.[0-9a-f]{12}\.js" defer><\/script>/);
  assert.match(html, /It reads nothing from your PC and sends nothing anywhere\./);
  assert.match(html, /It never reads your running processes\./);
  assert.match(html, /href="\/help\/why-is-my-playtime-wrong"/);
  assert.match(html, /Made by Parth and Aaradhya/);
});

test('the sample scorer uses the real weights, threshold and strong-signal rule', () => {
  const demo = runDemo();
  const { evaluateSample } = demo.window.GHDetectionDemo;
  const all = { steamPath: true, gameFiles: true, hasWindow: true, foreground: true, fullscreen: true, gameClass: true, threeD: true, engineModule: true, gameRuntime: true, aggressive: true };
  const tracked = evaluateSample(all);
  assert.equal(tracked.track, true);
  assert.equal(tracked.score, 37);
  assert.equal(tracked.threshold, 6);
  assert.equal(tracked.strong, true);
  assert.deepEqual([...tracked.reasons], ['launcher game folder', 'game folder', 'game files', 'fullscreen', 'game window', '3D engine', 'game engine', 'game runtime']);

  const hidden = evaluateSample({ ...all, hasWindow: false });
  assert.equal(hidden.track, false);
  assert.match(hidden.title, /no visible window/);
  assert.match(hidden.detail, /returns before scoring/);

  const bare = evaluateSample({ hasWindow: true, foreground: false, aggressive: false });
  assert.equal(bare.track, false);
  assert.equal(bare.score, 5);
  assert.equal(bare.threshold, 8);

  const foregroundOnly = evaluateSample({ hasWindow: true, foreground: true, aggressive: false });
  assert.equal(foregroundOnly.track, true);
  assert.equal(foregroundOnly.score, 8);
  assert.equal(foregroundOnly.threshold, 6);
  assert.ok([...foregroundOnly.reasons].includes('foreground app'));

  const fallback = evaluateSample({ hasWindow: true, foreground: false, aggressive: true });
  assert.equal(fallback.track, true);
  assert.equal(fallback.strong, false);
  assert.equal(fallback.fallback, true);
  assert.ok([...fallback.reasons].includes('aggressive: visible window'));

  assert.equal(demo.window.GHDetectionDemo.SAMPLE_PROCESSES.filter((p) => p.kind === 'non-game').length, 3);
  assert.ok(demo.window.GHDetectionDemo.SAMPLE_PROCESSES.some((p) => p.id === 'chrome' && /browser/.test(p.reason)));
});

test('the scenario panel explains the real tracker rules from the source constants', () => {
  const demo = runDemo();
  const { scenarioResult } = demo.window.GHDetectionDemo;
  assert.match(scenarioResult('focused').text, /first active poll/);
  assert.match(scenarioResult('alt-tab-default').text, /Count only focused is off by default/);
  assert.match(scenarioResult('alt-tab-focus-only').text, /max\(grace, idle pause\)/);
  assert.match(scenarioResult('alt-tab-focus-only').text, /5 minutes/);
  assert.match(scenarioResult('idle-2').text, /below the 5 minute idle pause/);
  assert.match(scenarioResult('idle-2').note, /60 seconds without keyboard or mouse input/);
  assert.match(scenarioResult('idle-5').text, /5 minutes without keyboard or mouse input/);
  assert.match(scenarioResult('idle-30').text, /more than 30 minutes/);
  assert.match(scenarioResult('idle-30').note, /Undo/);
  assert.match(scenarioResult('exit').text, /immediately at the last sighting/);
  assert.match(scenarioResult('sleep').text, /longer than 60 seconds/);
  assert.match(scenarioResult('sleep').note, /not counted as play time/);
});

test('toggling sample signals and scenarios updates the visible demo', () => {
  const demo = runDemo();
  assert.equal(demo.els['demo-quest-verdict'].textContent, 'Tracked');
  assert.match(demo.els['demo-quest-score'].textContent, /Score 37, threshold 6\. Strong signal: yes\./);
  assert.match(flatten(demo.els['demo-quest-reasons']).join(' '), /launcher game folder game folder/);
  assert.match(flatten(demo.els['demo-scenario-result'].children[0]).join(' '), /Tracking starts\.\s+Tracking starts on the first active poll/);

  demo.signals.hasWindow.checked = false;
  demo.signals.hasWindow.dispatch('change');
  assert.equal(demo.els['demo-quest-verdict'].textContent, 'Ignored: no visible window');
  assert.match(demo.els['demo-quest-score'].textContent, /returns before scoring/);

  demo.signals.hasWindow.checked = true;
  demo.signals.steamPath.checked = false;
  demo.signals.aggressive.checked = false;
  for (const key of ['gameFiles', 'foreground', 'fullscreen', 'gameClass', 'threeD', 'engineModule', 'gameRuntime']) demo.signals[key].checked = false;
  demo.signals.steamPath.dispatch('change');
  assert.equal(demo.els['demo-quest-verdict'].textContent, 'Not counted');
  assert.match(demo.els['demo-quest-score'].textContent, /Score 5, threshold 8\./);
  assert.match(demo.els['demo-quest-path'].textContent, /D:\\Games\\Sample Quest/);

  for (const radio of demo.radios) radio.checked = radio.value === 'exit';
  const exit = demo.radios.find((radio) => radio.value === 'exit');
  exit.dispatch('change');
  assert.match(flatten(demo.els['demo-scenario-result'].children[0]).join(' '), /Closed at once\.\s+A real process exit closes the session immediately/);
  assert.match(flatten(demo.els['demo-scenario-result']).join(' '), /last poll that saw the game/);
});
