// Real store links for game tiles. A link exists only when the game data
// carries a real https store URL or a real Steam app id (saved on the game or
// already present in its Steam cover URL). Nothing is guessed from the name;
// a game with no real link stays plain and not clickable.
export function safeStoreUrl(value) {
  const text = typeof value === 'string' ? value.trim() : '';
  if (!/^https:\/\/[^\s]+$/i.test(text)) return '';
  try {
    const url = new URL(text);
    return url.protocol === 'https:' && url.hostname ? url.href : '';
  } catch (_) {
    return '';
  }
}

export function gameStoreUrl(game) {
  if (!game || typeof game !== 'object') return '';
  const explicit = safeStoreUrl(game.storeUrl ?? game.store_url);
  if (explicit) return explicit;
  const rawId = game.steamAppId ?? game.steam_app_id;
  const id = Number(rawId);
  if (rawId !== null && rawId !== undefined && rawId !== '' && Number.isInteger(id) && id > 0) {
    return `https://store.steampowered.com/app/${id}/`;
  }
  for (const url of [game.posterUrl, game.iconUrl, game.artworkUrl]) {
    const text = typeof url === 'string' ? url.trim() : '';
    const match = text.match(/^https:\/\/cdn(?:\.cloudflare|\.akamai)\.steamstatic\.com\/steam\/apps\/(\d+)\//i);
    if (match) {
      const fromArt = Number(match[1]);
      if (Number.isInteger(fromArt) && fromArt > 0) return `https://store.steampowered.com/app/${fromArt}/`;
    }
  }
  return '';
}
