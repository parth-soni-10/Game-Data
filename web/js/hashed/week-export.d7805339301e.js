// Builds the weekly export file the dashboard downloads. One small JSON with
// this week's sessions, made in the browser from the summary already loaded.

function safeDate(value) {
  const text = String(value || '');
  return /^\d{4}-\d{2}-\d{2}$/.test(text) ? text : '';
}

export function buildWeekExport(summary) {
  const source = summary && typeof summary === 'object' ? summary : {};
  const list = Array.isArray(source.weekSessions) ? source.weekSessions : [];
  const sessions = [];
  for (const item of list) {
    if (!item || typeof item !== 'object') continue;
    const game = String(item.game || 'Unnamed game');
    const from = String(item.source || '');
    const startedAt = String(item.startedAt || '');
    const endedAt = String(item.endedAt || '');
    const seconds = Math.max(0, Math.round(Number(item.seconds) || 0));
    if (!startedAt || seconds <= 0) continue;
    sessions.push({ game, source: from, startedAt, endedAt, seconds });
  }
  sessions.sort((a, b) => a.startedAt.localeCompare(b.startedAt) || a.game.localeCompare(b.game));
  return {
    app: 'Game Hours',
    weekStart: safeDate(source.weekStart),
    weekEnd: safeDate(source.today),
    weekSeconds: Math.max(0, Math.round(Number(source.weekSeconds) || 0)),
    sessions,
  };
}

export function weekExportName(summary) {
  const weekStart = safeDate(summary && summary.weekStart);
  return `gamehours-week-${weekStart || 'export'}.json`;
}

export function weekExportText(summary) {
  return `${JSON.stringify(buildWeekExport(summary), null, 2)}\n`;
}
