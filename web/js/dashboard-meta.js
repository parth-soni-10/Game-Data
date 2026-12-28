// Dashboard game status/review lines and the weekday by hour heatmap.
// Kept in its own small module so the main dashboard stays inside its gzip budget.
const HEATMAP_DAYS = ['Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday', 'Sunday'];
const GAME_STATUS_LABELS = {
  backlog: 'Backlog',
  playing: 'Playing',
  on_hold: 'On hold',
  finished: 'Beaten',
  completed: 'Completed',
  dropped: 'Dropped',
};

export function gameStatusLine(game) {
  if (!game) return '';
  const status = GAME_STATUS_LABELS[String(game.status || '').toLowerCase()] || '';
  const parts = [];
  if (status) parts.push(status);
  if (game.startedOn) parts.push(`started ${game.startedOn}`);
  if (game.finishedOn) parts.push(`finished ${game.finishedOn}`);
  return parts.join(' · ');
}

export function gameReviewLine(game) {
  if (!game) return '';
  const half = Math.max(0, Math.min(10, Math.round(Number(game.halfStars) || 0)));
  const parts = [];
  if (half > 0) parts.push(`${(half / 2).toFixed(1)} / 5 stars`);
  const verdict = String(game.verdict || '').trim();
  if (verdict) parts.push(verdict);
  return parts.join(' · ');
}

export function appendGameMeta(parent, game, prefix, doc) {
  if (!parent || !game || !doc) return;
  const tag = prefix === 'poster-tile' ? 'p' : 'span';
  const add = (suffix, text) => {
    if (!text) return;
    const node = doc.createElement(tag);
    node.className = `${prefix}__${suffix}`;
    node.textContent = text;
    parent.appendChild(node);
  };
  add('meta', gameStatusLine(game));
  add('review', gameReviewLine(game));
  add('notes', String(game.notes || '').trim());
}

function make(doc, tag, className, text) {
  const node = doc.createElement(tag);
  node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}

function heatLevel(seconds, max) {
  if (!(seconds > 0) || !(max > 0)) return 0;
  const ratio = seconds / max;
  if (ratio <= 0.25) return 1;
  if (ratio <= 0.5) return 2;
  if (ratio <= 0.75) return 3;
  return 4;
}

export function renderPlayHeatmap({ root, note, empty, data, formatDuration, doc }) {
  if (!root || !doc) return;
  root.textContent = '';
  const raw = data && Array.isArray(data.heatmap) ? data.heatmap : [];
  const values = [];
  let max = 0;
  let total = 0;
  for (let day = 0; day < 7; day += 1) {
    const source = Array.isArray(raw[day]) ? raw[day] : [];
    const row = [];
    for (let hour = 0; hour < 24; hour += 1) {
      const seconds = Math.max(0, Math.round(Number(source[hour]) || 0));
      row.push(seconds);
      total += seconds;
      if (seconds > max) max = seconds;
    }
    values.push(row);
  }
  if (total <= 0) {
    root.hidden = true;
    if (empty) empty.hidden = false;
    if (note) note.textContent = 'No play time recorded yet. The weekday by hour heatmap appears after your real sessions upload.';
    return;
  }
  root.hidden = false;
  if (empty) empty.hidden = true;
  if (note) note.textContent = 'All play time by weekday and local hour from every uploaded session. Darker cells mean more time. Use arrow keys or tap a cell for the exact time.';
  const header = make(doc, 'div', 'week-heatmap__row week-heatmap__row--hours');
  header.setAttribute('aria-hidden', 'true');
  header.appendChild(make(doc, 'span', 'week-heatmap__corner', ''));
  for (let hour = 0; hour < 24; hour += 1) {
    header.appendChild(make(doc, 'span', 'week-heatmap__hour', hour % 3 === 0 ? String(hour).padStart(2, '0') : ''));
  }
  root.appendChild(header);
  const cells = [];
  let busiest = { day: 0, hour: 0, seconds: 0 };
  for (let day = 0; day < 7; day += 1) {
    for (let hour = 0; hour < 24; hour += 1) {
      const seconds = values[day][hour];
      if (seconds > busiest.seconds) busiest = { day, hour, seconds };
    }
  }
  HEATMAP_DAYS.forEach((dayName, day) => {
    const row = make(doc, 'div', 'week-heatmap__row');
    row.setAttribute('role', 'row');
    const dayLabel = make(doc, 'span', 'week-heatmap__day', dayName.slice(0, 3));
    dayLabel.setAttribute('role', 'rowheader');
    row.appendChild(dayLabel);
    for (let hour = 0; hour < 24; hour += 1) {
      const seconds = values[day][hour];
      const cell = doc.createElement('button');
      cell.type = 'button';
      cell.className = `week-heatmap__cell is-level-${heatLevel(seconds, max)}`;
      if (seconds > 0) cell.classList.add('is-played');
      const label = `${dayName} ${String(hour).padStart(2, '0')}:00: ${formatDuration(seconds)}`;
      cell.setAttribute('role', 'gridcell');
      cell.setAttribute('aria-label', label);
      cell.setAttribute('data-tooltip', label);
      cell.setAttribute('tabindex', '-1');
      cell.addEventListener('keydown', (event) => {
        const key = event && event.key;
        const index = day * 24 + hour;
        let target = -1;
        if (key === 'ArrowRight') target = index + 1;
        else if (key === 'ArrowLeft') target = index - 1;
        else if (key === 'ArrowDown') target = index + 24;
        else if (key === 'ArrowUp') target = index - 24;
        else if (key === 'Home') target = 0;
        else if (key === 'End') target = cells.length - 1;
        if (target < 0 || target >= cells.length || target === index) return;
        if (typeof event.preventDefault === 'function') event.preventDefault();
        cells.forEach((node, i) => node.setAttribute('tabindex', i === target ? '0' : '-1'));
        if (typeof cells[target].focus === 'function') cells[target].focus();
      });
      cells.push(cell);
      row.appendChild(cell);
    }
    root.appendChild(row);
  });
  const focus = cells[busiest.day * 24 + busiest.hour];
  if (focus) focus.setAttribute('tabindex', '0');
  root.setAttribute('aria-label', `Weekday by hour play heatmap, Monday to Sunday, hours 0 to 23. Busiest: ${HEATMAP_DAYS[busiest.day]} ${String(busiest.hour).padStart(2, '0')}:00, ${formatDuration(busiest.seconds)}. Use arrow keys to move between cells.`);
}
