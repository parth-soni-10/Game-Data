// Sanitizers for the custom shelves and tier list saved by the desktop app.
// They are kept small and shared by /api/upload and /api/summary.

const MAX_SHELVES = 40;
const MAX_TIER_ROWS = 12;
const MAX_GAMES = 300;
const MAX_NAME = 60;

function cleanText(value, max) {
  if (typeof value !== 'string') return '';
  let out = '';
  for (const ch of value) {
    const code = ch.codePointAt(0);
    if (code < 32 || code === 127) continue;
    out += ch;
  }
  return out.trim().slice(0, max);
}

function key(name) {
  return name.trim().toLowerCase();
}

function cleanGameList(list, seen) {
  if (!Array.isArray(list)) return [];
  const out = [];
  for (const raw of list.slice(0, MAX_GAMES)) {
    const name = cleanText(raw, 200);
    const k = key(name);
    if (!name || seen.has(k)) continue;
    seen.add(k);
    out.push(name);
  }
  return out;
}

export function defaultTiers() {
  return {
    rows: ['S', 'A', 'B', 'C', 'D'].map((label) => ({
      id: label.toLowerCase(),
      label,
      games: [],
    })),
    unranked: [],
  };
}

export function cleanShelves(value) {
  if (!Array.isArray(value)) return [];
  const seenGames = new Set();
  const seenIds = new Set();
  const out = [];
  for (const row of value.slice(0, MAX_SHELVES)) {
    if (!row || typeof row !== 'object') continue;
    const name = cleanText(row.name, MAX_NAME);
    if (!name) continue;
    let id = cleanText(row.id, 80) || `shelf-${out.length + 1}`;
    if (seenIds.has(id)) id = `${id}-${out.length + 1}`;
    seenIds.add(id);
    const games = cleanGameList(row.games, seenGames);
    out.push({ id, name, games });
  }
  return out;
}

export function cleanTiers(value) {
  if (!value || typeof value !== 'object' || !Array.isArray(value.rows)) {
    return defaultTiers();
  }
  const seen = new Set();
  const rows = [];
  for (const row of value.rows.slice(0, MAX_TIER_ROWS)) {
    if (!row || typeof row !== 'object') continue;
    const label = cleanText(row.label, 24) || 'Tier';
    const id = cleanText(row.id, 80) || `tier-${rows.length + 1}`;
    rows.push({ id, label, games: cleanGameList(row.games, seen) });
  }
  if (rows.length === 0) return defaultTiers();
  return { rows, unranked: cleanGameList(value.unranked, seen) };
}

export function cleanLayout(shelves, tiers) {
  return { shelves: cleanShelves(shelves), tiers: cleanTiers(tiers) };
}
