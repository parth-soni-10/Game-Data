// Interactive detection demo logic. The scoring weights, threshold and timers
// are copied from src/gamedetect.rs, src/detector.rs and src/config.rs. The
// sample list is only a small named sample; nothing is read from the PC.

(() => {
  'use strict';

  const DEFAULTS = Object.freeze({
    pollSeconds: 1,
    graceSeconds: 60,
    idlePauseSeconds: 300,
    autoCloseIdleSeconds: 1800,
    activeInputSeconds: 60,
    scoreThreshold: 8,
    focusedThreshold: 6,
    maxCreditGapSeconds: 60,
    countOnlyFocusedDefault: false,
    aggressiveDefault: true,
    sampleMemoryMb: 2200,
    sampleCpuPercent: 20,
    sampleAgeSeconds: 2,
    sampleExeMb: 4,
  });

  const SAMPLE_PROCESSES = Object.freeze([
    {
      id: 'sample-quest',
      name: 'Sample Quest',
      exe: 'samplequest.exe',
      kind: 'sample-game',
      note: 'Sample game used to show the real scoring rules.',
    },
    {
      id: 'chrome',
      name: 'Google Chrome',
      exe: 'chrome.exe',
      kind: 'non-game',
      reason: 'known non-game name (browser)',
    },
    {
      id: 'steam',
      name: 'Steam',
      exe: 'steam.exe',
      kind: 'non-game',
      reason: 'known non-game name (store launcher)',
    },
    {
      id: 'obs',
      name: 'OBS Studio',
      exe: 'obs64.exe',
      kind: 'non-game',
      reason: 'known non-game name (capture and streaming)',
    },
  ]);

  function readSignals() {
    const signals = {};
    for (const key of ['steamPath', 'gameFiles', 'hasWindow', 'foreground', 'fullscreen', 'gameClass', 'threeD', 'engineModule', 'gameRuntime', 'aggressive']) {
      const input = document.querySelector('[data-signal="' + key + '"]');
      signals[key] = Boolean(input && input.checked);
    }
    return signals;
  }

  function evaluateSample(signals) {
    const s = signals || {};
    if (!s.hasWindow) {
      return {
        track: false,
        score: 0,
        threshold: DEFAULTS.scoreThreshold,
        strong: false,
        fallback: false,
        reasons: [],
        title: 'Ignored: no visible window',
        detail: 'The automatic detector returns before scoring when a process has no visible window.',
      };
    }
    const launcher = Boolean(s.steamPath);
    const pathHint = Boolean(s.steamPath);
    let score = 0;
    const reasons = [];
    if (launcher) { score += 5; reasons.push('launcher game folder'); }
    if (pathHint) { score += 5; reasons.push('game folder'); }
    if (s.gameFiles) { score += 3; reasons.push('game files'); }
    if (s.fullscreen) { score += 4; reasons.push('fullscreen'); }
    if (s.gameClass) { score += 3; reasons.push('game window'); }
    if (s.threeD) { score += 4; reasons.push('3D engine'); }
    if (s.engineModule) { score += 2; reasons.push('game engine'); }
    if (s.gameRuntime) { score += 2; reasons.push('game runtime'); }
    // Fixed sample metadata: 2200 MB memory (+3), 20% CPU (+1), version name (+1),
    // 4 MB+ exe (+1), path outside Program Files (+1), age at least 2 seconds.
    score += 3 + 1 + 1 + 1 + 1;
    if (s.foreground) score += 1;
    if (s.hasWindow) score += 1;
    if (s.foreground && !pathHint && !s.fullscreen) {
      score += 2;
      score += 2;
      reasons.push('foreground app');
    }
    if (!launcher) score = Math.floor((score * 2) / 3);
    const strong = launcher || pathHint || Boolean(s.gameFiles) || Boolean(s.fullscreen);
    const threshold = s.foreground && s.hasWindow ? DEFAULTS.focusedThreshold : DEFAULTS.scoreThreshold;
    const strongPass = score >= threshold || (score >= 6 && strong);
    const hasTitle = true;
    const fallbackPass = Boolean(s.aggressive) && Boolean(s.hasWindow) && hasTitle && DEFAULTS.sampleMemoryMb >= 8 && DEFAULTS.sampleAgeSeconds >= 2;
    if (!strongPass && fallbackPass) reasons.push('aggressive: visible window');
    const track = strongPass || fallbackPass;
    return {
      track,
      score,
      threshold,
      strong,
      fallback: !strongPass && fallbackPass,
      reasons,
      title: track ? 'Tracked' : 'Not counted',
      detail: track
        ? (strongPass ? 'Score or strong signal clears the threshold.' : 'Aggressive detection fallback passed on a visible titled window.')
        : 'Detection score is below the threshold and the aggressive fallback is off.',
    };
  }

  function scenarioResult(key) {
    const cases = {
      focused: {
        title: 'Tracking starts',
        text: 'Tracking starts on the first active poll and records the start time plus a heartbeat while the game runs.',
        note: 'Poll every 1 second. The close time is the last poll that saw the game process.',
      },
      'alt-tab-default': {
        title: 'Still tracking',
        text: 'Count only focused is off by default, so losing the foreground window does not pause the session while the game process keeps running.',
        note: 'Sample Quest keeps its session segment open.',
      },
      'alt-tab-focus-only': {
        title: 'Paused in the grace window',
        text: 'With Count only focused on, a running game that is not focused leaves the active set. While the process is still alive the session waits for max(grace, idle pause), which is 5 minutes with the default 60 second grace and 5 minute idle pause.',
        note: 'The gap is not counted. Returning to the game starts a new segment.',
      },
      'idle-2': {
        title: 'Still recording',
        text: 'Two minutes without input is below the 5 minute idle pause, so the session keeps recording.',
        note: 'Active input time stops after 60 seconds without keyboard or mouse input; recorded time continues while the game is active.',
      },
      'idle-5': {
        title: 'Paused by the idle limit',
        text: 'At 5 minutes without keyboard or mouse input the idle pause clears the active game and pauses the session.',
        note: 'Input resumes tracking in a new segment, so the paused gap is not counted.',
      },
      'idle-30': {
        title: 'Auto-closed for being forgotten',
        text: 'If the game stays running with no active input, the session is closed once it has been idle for more than 30 minutes.',
        note: 'The stop is flagged so the app can offer Undo.',
      },
      exit: {
        title: 'Closed at once',
        text: 'A real process exit closes the session immediately at the last sighting; it does not wait for the grace window.',
        note: 'The session ends at the last poll that saw the game.',
      },
      sleep: {
        title: 'Sleep gap excluded',
        text: 'A tick gap longer than 60 seconds means the PC slept or the tracker stalled. The old segment ends at the last sighting and a new one starts on wake.',
        note: 'The sleep time between ticks is not counted as play time.',
      },
    };
    return cases[key] || cases.focused;
  }

  function renderQuest() {
    const signals = readSignals();
    const result = evaluateSample(signals);
    const verdict = document.getElementById('demo-quest-verdict');
    const score = document.getElementById('demo-quest-score');
    const reasons = document.getElementById('demo-quest-reasons');
    const path = document.getElementById('demo-quest-path');
    if (verdict) {
      verdict.textContent = result.title;
      verdict.className = 'demo__verdict ' + (result.track ? 'demo__verdict--tracked' : 'demo__verdict--ignored');
    }
    if (score) {
      score.textContent = result.track
        ? 'Score ' + result.score + ', threshold ' + result.threshold + '. Strong signal: ' + (result.strong ? 'yes' : 'no') + '. ' + result.detail
        : (signals.hasWindow
          ? 'Score ' + result.score + ', threshold ' + result.threshold + '. Strong signal: ' + (result.strong ? 'yes' : 'no') + '. ' + result.detail
          : result.detail);
    }
    if (reasons) {
      reasons.textContent = '';
      const list = result.reasons.length > 0 ? result.reasons : [result.detail];
      for (const reason of list) {
        const item = document.createElement('li');
        item.textContent = reason;
        reasons.appendChild(item);
      }
    }
    if (path) {
      path.textContent = signals.steamPath
        ? 'samplequest.exe — D:\\SteamLibrary\\steamapps\\common\\Sample Quest\\samplequest.exe'
        : 'samplequest.exe — D:\\Games\\Sample Quest\\samplequest.exe';
    }
    return result;
  }

  function renderScenario(key) {
    const result = scenarioResult(key);
    const box = document.getElementById('demo-scenario-result');
    if (!box) return result;
    box.textContent = '';
    const title = document.createElement('p');
    const strong = document.createElement('strong');
    strong.textContent = result.title + '. ';
    title.appendChild(strong);
    title.appendChild(document.createTextNode(result.text));
    const note = document.createElement('p');
    note.textContent = result.note;
    box.appendChild(title);
    box.appendChild(note);
    return result;
  }

  if (typeof window !== 'undefined') {
    window.GHDetectionDemo = { DEFAULTS, SAMPLE_PROCESSES, evaluateSample, scenarioResult };
  }

  if (typeof document === 'undefined') return;
  for (const input of document.querySelectorAll('[data-signal]')) {
    input.addEventListener('change', renderQuest);
  }
  for (const input of document.querySelectorAll('input[name="demo-scenario"]')) {
    input.addEventListener('change', () => {
      if (input.checked) renderScenario(input.value);
    });
  }
  renderQuest();
  const checked = document.querySelector('input[name="demo-scenario"]:checked');
  if (checked) renderScenario(checked.value);
})();
