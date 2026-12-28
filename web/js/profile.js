// Public profile page: reads /api/profile for one opted-in username and
// draws only what the API returns. Missing/private profiles show a plain
// privacy message and no stats. All text uses textContent.
import { renderPublicReviews } from './reviews-ui.js';
const MONTHS = ['January','February','March','April','May','June','July','August','September','October','November','December'];

function make(doc, tag, className, text) {
  const node = doc.createElement(tag);
  if (className) node.className = className;
  if (text !== undefined) node.textContent = text;
  return node;
}
function setText(el, text) { if (el) el.textContent = text; }
function initials(name) {
  const words = String(name || '').trim().split(/\s+/).filter(Boolean);
  return (words.slice(0, 2).map((w) => Array.from(w)[0] || '').join('') || '?').toUpperCase();
}
function fmt(seconds) {
  const total = Math.max(0, Math.round(Number(seconds) || 0));
  const h = Math.floor(total / 3600);
  const m = Math.floor((total % 3600) / 60);
  const s = total % 60;
  if (h > 0) return m > 0 ? h + 'h ' + m + 'm' : h + 'h';
  if (m > 0) return s > 0 ? m + 'm ' + s + 's' : m + 'm';
  return s + 's';
}
function dateLabel(iso) {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return '';
  return d.getUTCDate() + ' ' + MONTHS[d.getUTCMonth()].slice(0, 3) + ' ' + d.getUTCFullYear();
}
export function normalizeProfileName(raw) {
  return String(raw || '').trim().slice(0, 60);
}
export async function initProfilePage(doc = document, fetchImpl = globalThis.fetch, loc = typeof location !== 'undefined' ? location : null) {
  const get = (id) => (doc && typeof doc.getElementById === 'function' ? doc.getElementById(id) : null);
  const mk = (tag, className, text) => make(doc, tag, className, text);
  const view = get('profile-view');
  const loading = get('profile-loading');
  const error = get('profile-error');
  const privateView = get('profile-private');
  const privateText = get('profile-private-text');
  const errorText = get('profile-error-text');
  const search = loc && typeof loc.search === 'string' ? loc.search : '';
  const name = normalizeProfileName(new URLSearchParams(search).get('name') || '');
  const show = (node, on) => { if (node) node.hidden = !on; };
  const lookupForm = get('profile-lookup');
  const lookupInput = get('profile-lookup-input');
  if (lookupForm) {
    lookupForm.addEventListener('submit', (event) => {
      if (event && typeof event.preventDefault === 'function') event.preventDefault();
      const wanted = normalizeProfileName(lookupInput ? lookupInput.value : '');
      if (!wanted) { setText(get('profile-lookup-note'), 'Type a public username first.'); return; }
      if (loc && typeof loc.assign === 'function') loc.assign('/profile?name=' + encodeURIComponent(wanted));
    });
  }
  show(loading, true); show(error, false); show(privateView, false); show(view, false);
  if (!name) {
    show(loading, false);
    show(privateView, true);
    setText(privateText, 'Add ?name=username to the link, or type a public username above. Only opted-in public profiles show stats.');
    return { ok: false, public: false, reason: 'missing_name' };
  }
  if (typeof fetchImpl !== 'function') {
    show(loading, false); show(error, true); setText(errorText, 'Could not load this profile. Try again.'); return { ok: false, error: 'offline' };
  }
  try {
    const res = await fetchImpl('/api/profile?name=' + encodeURIComponent(name) + '&include=library', { headers: { accept: 'application/json' }, cache: 'no-store' });
    if (!res || !res.ok) throw new Error('status');
    const data = await res.json();
    if (!data || data.ok !== true) throw new Error('bad answer');
    show(loading, false);
    if (data.public !== true || !data.profile) {
      show(privateView, true);
      setText(privateText, 'This profile is private or does not exist. Public profiles are opt-in: turn on Public profile in the dashboard and choose a username.');
      return { ok: true, public: false };
    }
    const profile = data.profile;
    const displayName = String(profile.displayName || name);
    show(view, true);
    setText(get('profile-name'), displayName);
    setText(get('profile-avatar'), initials(displayName));
    setText(get('profile-total'), fmt(profile.totalSeconds));
    setText(get('profile-sessions'), String(profile.sessionCount || 0));
    setText(get('profile-week'), fmt(profile.weekSeconds || 0));
    const games = Array.isArray(profile.topGames) ? profile.topGames : [];
    const gamesList = get('profile-games');
    if (gamesList) {
      gamesList.textContent = '';
      games.forEach((game, index) => {
        const li = mk('li', 'profile-game');
        li.appendChild(mk('span', 'profile-game__rank', String(index + 1)));
        li.appendChild(mk('span', 'profile-game__name', String(game.name || 'Unnamed game')));
        li.appendChild(mk('span', 'profile-game__time', fmt(game.seconds)));
        gamesList.appendChild(li);
      });
    }
    show(get('profile-games-empty'), games.length === 0);
    const recent = Array.isArray(profile.recentActivity) ? profile.recentActivity : [];
    const recentList = get('profile-recent');
    if (recentList) {
      recentList.textContent = '';
      recent.forEach((row) => {
        const li = mk('li', 'profile-recent__item');
        li.appendChild(mk('span', 'profile-recent__game', String(row.game || 'Game')));
        li.appendChild(mk('span', 'profile-recent__meta', (dateLabel(row.startedAt) ? dateLabel(row.startedAt) + ' · ' : '') + fmt(row.seconds)));
        recentList.appendChild(li);
      });
    }
    show(get('profile-recent-empty'), recent.length === 0);
    const days = Array.isArray(profile.playDays) ? profile.playDays : [];
    const wrapped = get('profile-wrapped');
    if (wrapped) {
      wrapped.textContent = '';
      if (days.length) {
        const totalDays = days.length;
        const busiest = days.reduce((best, day) => ((Number(day.seconds) || 0) > (Number(best.seconds) || 0) ? day : best), days[0]);
        wrapped.appendChild(mk('p', 'profile-wrapped__eyebrow', 'WRAPPED CARD · REAL PUBLIC DATA'));
        wrapped.appendChild(mk('p', 'profile-wrapped__big', fmt(profile.totalSeconds) + ' played across ' + totalDays + ' ' + (totalDays === 1 ? 'day' : 'days')));
        wrapped.appendChild(mk('p', 'profile-wrapped__line', 'Top game: ' + (games[0] ? games[0].name : 'none recorded') + '. Busiest day: ' + dateLabel(busiest.date) + ' with ' + fmt(busiest.seconds) + '.'));
        wrapped.appendChild(mk('a', 'profile-wrapped__link', 'Open the 2026 wrapped page'));
        const link = wrapped.children[wrapped.children.length - 1];
        if (link && link.tagName === 'A') link.href = '/wrapped';
      }
    }
    show(get('profile-wrapped-empty'), days.length === 0);
    renderPublicReviews(doc, get('profile-reviews'), get('profile-reviews-empty'), profile.reviews);
    const encoded = encodeURIComponent(name);
    const playerUrl = '/api/card?name=' + encoded;
    const weekUrl = '/api/card?name=' + encoded + '&kind=week';
    const cardPlayer = get('profile-card-player');
    const cardWeek = get('profile-card-week');
    if (cardPlayer) { cardPlayer.src = playerUrl; cardPlayer.alt = 'Game Hours player card for ' + displayName; }
    if (cardWeek) { cardWeek.src = weekUrl; cardWeek.alt = 'Game Hours weekly card for ' + displayName; }
    const markdown = '[![Game Hours player card](https://gamehours.pages.dev/api/card?name=' + encoded + ')](https://gamehours.pages.dev/profile?name=' + encoded + ')';
    const cardLink = get('profile-card-markdown');
    if (cardLink) cardLink.textContent = markdown;
    const copy = get('profile-copy-card');
    if (copy) {
      copy.addEventListener('click', async () => {
        try {
          if (typeof navigator !== 'undefined' && navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
            await navigator.clipboard.writeText(markdown);
          } else if (cardLink && typeof cardLink.select === 'function' && doc && typeof doc.execCommand === 'function') {
            cardLink.select();
            doc.execCommand('copy');
          }
          setText(get('profile-copy-note'), 'Copied the README card code.');
        } catch (_) {
          setText(get('profile-copy-note'), 'Could not copy automatically. Select the code and copy it.');
        }
      });
    }
    const top10Url = '/api/card?name=' + encoded + '&kind=top10';
    const cardTop10 = get('profile-card-top10');
    if (cardTop10) { cardTop10.src = top10Url; cardTop10.alt = 'Game Hours top 10 grid card for ' + displayName; }
    const top10Markdown = '[![Game Hours top 10 grid card](https://gamehours.pages.dev' + top10Url + ')](https://gamehours.pages.dev/profile?name=' + encoded + ')';
    const top10Link = get('profile-top10-markdown');
    if (top10Link) top10Link.textContent = top10Markdown;
    const copyTop10 = get('profile-copy-top10');
    if (copyTop10) {
      copyTop10.addEventListener('click', async () => {
        try {
          if (typeof navigator !== 'undefined' && navigator.clipboard && typeof navigator.clipboard.writeText === 'function') {
            await navigator.clipboard.writeText(top10Markdown);
          } else if (top10Link && typeof top10Link.select === 'function' && doc && typeof doc.execCommand === 'function') {
            top10Link.select();
            doc.execCommand('copy');
          }
          setText(get('profile-top10-note'), 'Copied the top 10 grid card code.');
        } catch (_) {
          setText(get('profile-top10-note'), 'Could not copy automatically. Select the code and copy it.');
        }
      });
    }
    const finished = Array.isArray(profile.finishedGames) ? profile.finishedGames : [];
    const beatsList = get('profile-beats');
    if (beatsList) {
      beatsList.textContent = '';
      finished.forEach((game) => {
        const gameName = String(game && game.name || '').trim();
        if (!gameName) return;
        const queryName = encodeURIComponent(gameName).replace(/\(/g, '%28').replace(/\)/g, '%29');
        const beatPath = '/api/card?name=' + encoded + '&kind=beat&game=' + queryName;
        const item = mk('div', 'profile-beat');
        const img = mk('img', 'profile-beat__img');
        img.src = beatPath;
        img.alt = 'Game Hours beat-it card for ' + gameName;
        img.setAttribute('width', '600');
        img.setAttribute('height', '240');
        img.setAttribute('loading', 'lazy');
        img.setAttribute('decoding', 'async');
        item.appendChild(img);
        const finishedOn = typeof game.finishedOn === 'string' ? dateLabel(game.finishedOn) : '';
        item.appendChild(mk('p', 'profile-beat__caption', gameName + (finishedOn ? ' · finished ' + finishedOn : '')));
        const safeLabel = gameName.replace(/[\[\]]/g, '');
        item.appendChild(mk('code', 'profile-beat__code', '[![Game Hours beat-it card for ' + safeLabel + '](https://gamehours.pages.dev' + beatPath + ')](https://gamehours.pages.dev/profile?name=' + encoded + ')'));
        beatsList.appendChild(item);
      });
    }
    show(get('profile-beats-empty'), finished.length === 0);
    return { ok: true, public: true, profile };
  } catch (_) {
    show(loading, false);
    show(error, true);
    setText(errorText, 'Could not load this public profile right now. Check the connection and try again.');
    return { ok: false, error: 'unavailable' };
  }
}
if (typeof document !== 'undefined') {
  const boot = () => initProfilePage(document, typeof fetch === 'function' ? fetch : undefined);
  if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', boot, { once: true });
  else boot();
}
