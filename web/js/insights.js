// Renders the play-style archetype and weekly/monthly challenges from the
// player's own real recap data. Read-only: it asks /api/summary with the key
// already stored in this browser and writes only textContent.
import { playStyleArchetype, buildChallenges, fmtHours, activeSplit } from './insights-model.js';

const KEY = 'gamehours.key';

function text(tag, className, value) {
  const node = document.createElement(tag);
  if (className) node.className = className;
  node.textContent = value;
  return node;
}

function renderArchetype(root, summary) {
  if (!root) return;
  root.textContent = '';
  const archetype = playStyleArchetype(summary);
  if (!archetype) {
    root.append(text('p', 'recap-note', 'Play a session to see your play style from your real history.'));
    return;
  }
  root.append(text('p', 'insight-label', 'Your play style'));
  root.append(text('p', 'insight-title', archetype.label));
  root.append(text('p', 'recap-note', archetype.summary));
  const list = document.createElement('ul');
  list.className = 'insight-evidence';
  for (const item of archetype.evidence) list.append(text('li', '', item));
  root.append(list);
}

function renderChallenges(root, summary) {
  if (!root) return;
  root.textContent = '';
  const challenges = buildChallenges(summary);
  if (challenges.length === 0) {
    root.append(text('p', 'recap-note', 'Play a session to start real weekly and monthly challenges.'));
    return;
  }
  root.append(text('p', 'insight-label', 'Weekly and monthly challenges'));
  for (const item of challenges) {
    const row = document.createElement('div');
    row.className = `challenge${item.done ? ' is-done' : ''}`;
    const head = document.createElement('div');
    head.className = 'challenge__head';
    head.append(text('strong', '', item.title));
    head.append(text('span', 'challenge__status', item.done ? 'Done' : `${item.pct}%`));
    const bar = document.createElement('div');
    bar.className = 'challenge__bar';
    bar.setAttribute('role', 'progressbar');
    bar.setAttribute('aria-label', item.title);
    bar.setAttribute('aria-valuemin', '0');
    bar.setAttribute('aria-valuemax', '100');
    bar.setAttribute('aria-valuenow', String(item.pct));
    const fill = document.createElement('span');
    fill.style.setProperty('--pct', `${item.pct}%`);
    bar.append(fill);
    const detail = item.kind === 'seconds'
      ? `${fmtHours(item.progress)} of ${fmtHours(item.target)}`
      : `${Math.round(item.progress)} of ${item.target}`;
    row.append(head, bar, text('p', 'challenge__detail', `${item.period} · ${detail}`));
    root.append(row);
  }
}

function renderActive(root, summary) {
  if (!root) return;
  root.textContent = '';
  root.append(text('p', 'insight-label', 'Active input time vs recorded time'));
  const split = activeSplit(summary);
  if (!split || !split.hasData) {
    root.append(text('p', 'recap-note', 'Active input time has not been recorded for these sessions yet. New sessions from the updated desktop app fill this in next to recorded time.'));
    return;
  }
  root.append(text('p', 'insight-title', `${fmtHours(split.activeSeconds)} active`));
  root.append(text('p', 'recap-note', `${split.pct}% of ${fmtHours(split.recordedSeconds)} recorded · ${split.sessions} sessions with active input data.`));
  const list = document.createElement('ul');
  list.className = 'insight-evidence';
  list.append(text('li', '', `Recorded: ${fmtHours(split.recordedSeconds)} · Active input: ${fmtHours(split.activeSeconds)}`));
  if (split.weekRecordedSeconds > 0) {
    list.append(text('li', '', `This week: ${fmtHours(split.weekActiveSeconds)} active of ${fmtHours(split.weekRecordedSeconds)} recorded`));
  }
  list.append(text('li', '', 'Active input means keyboard or mouse input within the last minute while the game was open.'));
  root.append(list);
}

async function loadInsights() {
  if (typeof document === 'undefined') return;
  const root = document.getElementById('insights-extra');
  if (!root) return;
  const key = (() => {
    try { return localStorage.getItem(KEY) || ''; } catch (_) { return ''; }
  })();
  if (!key) return;
  try {
    const res = await fetch('/api/summary', {
      method: 'POST',
      headers: { 'content-type': 'application/json', accept: 'application/json' },
      body: JSON.stringify({
        key,
        tzOffset: new Date().getTimezoneOffset(),
        timeZone: Intl.DateTimeFormat().resolvedOptions().timeZone || '',
      }),
    });
    if (!res.ok) return;
    const summary = await res.json();
    renderArchetype(document.getElementById('archetype-panel'), summary);
    renderChallenges(document.getElementById('challenge-panel'), summary);
    renderActive(document.getElementById('active-panel'), summary);
    root.hidden = false;
  } catch (_) {
    // The insights panel stays with its honest empty note when loading fails.
  }
}

if (typeof document !== 'undefined') {
  if (document.readyState === 'loading') {
    document.addEventListener('DOMContentLoaded', () => { loadInsights(); });
  } else {
    loadInsights();
  }
}
