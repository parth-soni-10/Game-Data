// Builds the shareable year recap image data and draws it on a canvas.
// The dashboard uses the loaded yearly recap: total hours, top games and the
// player's name. No network call and no external service.
import { formatDuration, formatFull, clampSeconds } from './duration.77b66e4131f8.js';

export function recapImageData(summary) {
  const recap = summary && summary.recap;
  const year = recap && recap.year;
  if (!year || !year.hasSessions) return null;
  const games = (Array.isArray(year.games) ? year.games : [])
    .filter((game) => game && String(game.name || '').trim() && clampSeconds(game.seconds) > 0)
    .slice(0, 5)
    .map((game) => ({ name: String(game.name).trim(), seconds: clampSeconds(game.seconds) }));
  const label = String(year.label || (recap.anchor ? String(recap.anchor).slice(0, 4) : '')).trim() || 'Year';
  const rawName = String((summary.profile && summary.profile.name) || '').trim();
  const name = rawName === 'Player' ? '' : rawName;
  return {
    label,
    name,
    totalSeconds: clampSeconds(year.totalSeconds),
    totalText: formatFull(year.totalSeconds),
    gamesPlayed: clampSeconds(year.gamesPlayed),
    sessionsText: `${clampSeconds(year.gamesPlayed)} ${clampSeconds(year.gamesPlayed) === 1 ? 'game' : 'games'}`,
    topGames: games,
    site: 'gamehours.pages.dev',
  };
}

export function recapImageName(data) {
  const year = String((data && data.label) || 'year').replace(/[^0-9A-Za-z-]+/g, '-');
  return `gamehours-recap-${year}.png`;
}

export function drawRecapImage(ctx, data, width = 1200, height = 630) {
  if (!ctx || !data) return false;
  const pad = 72;
  ctx.fillStyle = '#0d1117';
  ctx.fillRect(0, 0, width, height);
  ctx.fillStyle = '#e9b25d';
  ctx.fillRect(pad, pad, 84, 8);
  ctx.textBaseline = 'alphabetic';
  ctx.fillStyle = '#e6edf3';
  ctx.font = '600 58px "Space Grotesk", sans-serif';
  ctx.fillText('Game Hours', pad, pad + 84);
  ctx.fillStyle = '#8b949e';
  ctx.font = '500 30px "Space Grotesk", sans-serif';
  ctx.fillText(data.label, pad, pad + 140);

  ctx.fillStyle = '#e9b25d';
  ctx.font = '700 104px "Space Grotesk", sans-serif';
  ctx.fillText(data.totalText, pad, height - 170);
  ctx.fillStyle = '#e6edf3';
  ctx.font = '500 26px "Space Grotesk", sans-serif';
  ctx.fillText(`${data.sessionsText} in ${data.label}`, pad, height - 120);
  if (data.name) ctx.fillText(data.name, pad, height - 76);

  let y = pad + 210;
  ctx.fillStyle = '#8b949e';
  ctx.font = '500 24px "Space Grotesk", sans-serif';
  ctx.fillText('Top games', width * 0.52, y);
  y += 46;
  for (const game of data.topGames) {
    ctx.fillStyle = '#e6edf3';
    ctx.font = '600 28px "Space Grotesk", sans-serif';
    ctx.fillText(game.name.slice(0, 30), width * 0.52, y);
    ctx.fillStyle = '#e9b25d';
    ctx.font = '500 24px "Plex Mono", monospace';
    ctx.fillText(formatDuration(game.seconds), width - pad - 96, y);
    y += 52;
  }
  ctx.fillStyle = '#8b949e';
  ctx.font = '500 22px "Plex Mono", monospace';
  ctx.fillText(data.site, pad, height - 28);
  return true;
}
