// Duration helpers shared by the web dashboard. Totals use formatFull so
// seconds are never dropped or rounded up; compact labels use formatDuration.

export function clampSeconds(value) {
  return Math.max(0, Math.floor(Number(value) || 0));
}

export function formatDuration(seconds) {
  const total = clampSeconds(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) return `${h}h ${String(m).padStart(2, '0')}m`;
  if (m > 0) return `${m}m`;
  return `${s}s`;
}

export function formatFull(seconds) {
  const total = clampSeconds(seconds);
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) return `${h}h ${String(m).padStart(2, '0')}m ${String(s).padStart(2, '0')}s`;
  if (m > 0) return `${m}m ${String(s).padStart(2, '0')}s`;
  return `${s}s`;
}
