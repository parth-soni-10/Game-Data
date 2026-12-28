// Public profile page client and markup checks.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import { SITEMAP_PAGES } from '../scripts/stamp-sitemap.mjs';
import { initProfilePage } from '../web/js/profile.js';
const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');
const html = read('web/profile.html');
class El {
  constructor(tag = 'div') {
    this.tagName = tag.toUpperCase();
    this.children = [];
    this.hidden = false;
    this.className = '';
    this.textContent = '';
    this.listeners = {};
    this.attrs = {};
    this.value = '';
    this.src = '';
    this.alt = '';
    this.href = '';
    const classes = new Set();
    this.classList = {
      add: (...names) => { for (const name of names) classes.add(name); },
      remove: (...names) => { for (const name of names) classes.delete(name); },
      contains: (name) => classes.has(name),
      toggle: (name, force) => {
        const on = force === undefined ? !classes.has(name) : Boolean(force);
        if (on) classes.add(name); else classes.delete(name);
        return on;
      },
    };
  }
  appendChild(child) { this.children.push(child); return child; }
  setAttribute(key, value) { this.attrs[key] = String(value); }
  getAttribute(key) { return this.attrs[key] ?? null; }
  addEventListener(type, fn) { this.listeners[type] = fn; }
  select() {}
}
function runProfile(search, data, fetchImpl) {
  const ids = ['profile-loading', 'profile-error', 'profile-error-text', 'profile-retry', 'profile-private', 'profile-private-text', 'profile-lookup', 'profile-lookup-input', 'profile-lookup-note', 'profile-view', 'profile-name', 'profile-avatar', 'profile-total', 'profile-sessions', 'profile-week', 'profile-games', 'profile-games-empty', 'profile-recent', 'profile-recent-empty', 'profile-wrapped', 'profile-wrapped-empty', 'profile-reviews', 'profile-reviews-empty', 'profile-reviews-title', 'profile-card-player', 'profile-card-week', 'profile-card-top10', 'profile-card-markdown', 'profile-copy-card', 'profile-copy-note', 'profile-top10-markdown', 'profile-copy-top10', 'profile-top10-note', 'profile-beats', 'profile-beats-empty', 'profile-beats-title'];
  const els = Object.fromEntries(ids.map((id) => [id, new El()]));
  for (const id of ids) els[id].id = id;
  els['profile-view'].hidden = true;
  els['profile-error'].hidden = true;
  els['profile-private'].hidden = true;
  const doc = {
    getElementById: (id) => els[id] || null,
    createElement: (tag) => new El(tag),
    execCommand() {},
    readyState: 'complete',
  };
  const loc = { search, assign(url) { this.assigned = url; } };
  const fetcher = fetchImpl || (async () => ({ ok: true, status: 200, json: async () => data }));
  const calls = [];
  const wrapped = async (url, init) => { calls.push({ url, init }); return fetcher(url, init); };
  return { promise: initProfilePage(doc, wrapped, loc), els, calls, doc, loc };
}
test('the public profile page has its own metadata, canonical URL, sitemap entry and real card links', () => {
  assert.match(html, /<title>Public Game Hours profile: hours, games and wrapped<\/title>/);
  assert.match(html, /<link rel="canonical" href="https:\/\/gamehours\.pages\.dev\/profile">/);
  assert.match(html, /<meta name="description" content="[^"]{130,160}">/);
  assert.match(html, /<h1>Public profile<\/h1>/);
  assert.match(html, /<form class="profile-lookup" id="profile-lookup"/);
  assert.match(html, /id="profile-wrapped"/);
  assert.match(html, /<section aria-labelledby="profile-reviews-title">/);
  assert.match(html, /id="profile-reviews"/);
  assert.match(html, /href="\/dashboard\/leaderboard#shared-reviews"/);
  assert.match(html, /id="profile-card-player"/);
  assert.match(html, /<script type="module" src="\/js\/hashed\/profile\.[0-9a-f]{12}\.js"><\/script>/);
  assert.ok(SITEMAP_PAGES.some((entry) => entry.loc === 'https://gamehours.pages.dev/profile' && entry.file === 'web/profile.html'));
  assert.match(html, /href="\/privacy"/);
});
test('a public profile renders real hours, library, activity, wrapped card and cards text safely', async () => {
  const profile = {
    displayName: 'Parth<script>',
    totalSeconds: 9000,
    sessionCount: 12,
    weekSeconds: 4500,
    topGames: [{ name: 'Hades <b>II</b>', seconds: 7200 }, { name: 'Celeste', seconds: 1800 }],
    recentActivity: [{ game: 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 600 }],
    playDays: [{ date: '2026-12-19', seconds: 600 }, { date: '2026-12-20', seconds: 8400 }],
  };
  const page = runProfile('?name=Parth_7', { ok: true, public: true, profile });
  const result = await page.promise;
  assert.equal(result.public, true);
  assert.equal(page.calls.length, 1);
  assert.equal(page.calls[0].url, '/api/profile?name=Parth_7&include=library');
  assert.equal(page.els['profile-view'].hidden, false);
  assert.equal(page.els['profile-name'].textContent, 'Parth<script>');
  assert.equal(page.els['profile-total'].textContent, '2h 30m');
  assert.equal(page.els['profile-week'].textContent, '1h 15m');
  assert.equal(page.els['profile-sessions'].textContent, '12');
  assert.equal(page.els['profile-games'].children.length, 2);
  assert.match(page.els['profile-games'].children[0].children[1].textContent, /Hades <b>II<\/b>/);
  assert.equal(page.els['profile-games'].children[0].children[2].textContent, '2h');
  assert.equal(page.els['profile-recent'].children.length, 1);
  assert.match(page.els['profile-wrapped'].children.map((child) => child.textContent).join(' '), /Top game: Hades <b>II<\/b>/);
  assert.match(page.els['profile-wrapped'].children.map((child) => child.textContent).join(' '), /Busiest day: 20 Dec 2026/);
  assert.equal(page.els['profile-card-player'].src, '/api/card?name=Parth_7');
  assert.equal(page.els['profile-card-week'].src, '/api/card?name=Parth_7&kind=week');
  assert.match(page.els['profile-card-markdown'].textContent, /api\/card\?name=Parth_7/);
  assert.match(page.els['profile-card-top10'].src, /^\/api\/card\?name=Parth_7&kind=top10$/);
  assert.match(page.els['profile-top10-markdown'].textContent, /Game%20Hours%20top%2010|Game Hours top 10 grid card/);
  assert.equal(page.els['profile-games-empty'].hidden, true);
  assert.equal(page.els['profile-beats-empty'].hidden, false);
  assert.equal(page.els['profile-beats'].children.length, 0);
});
test('finished games on the public profile show beat-it cards with safe Markdown code', async () => {
  const profile = {
    displayName: 'Parth_7',
    totalSeconds: 9000,
    sessionCount: 12,
    weekSeconds: 4500,
    topGames: [{ name: 'Hades II', seconds: 7200 }],
    recentActivity: [],
    playDays: [],
    finishedGames: [
      { name: 'Hades (II)', seconds: 7200, status: 'finished', finishedOn: '2026-12-20', halfStars: 9, verdict: 'Great bosses' },
    ],
  };
  const page = runProfile('?name=Parth_7', { ok: true, public: true, profile });
  await page.promise;
  assert.equal(page.els['profile-beats-empty'].hidden, true);
  assert.equal(page.els['profile-beats'].children.length, 1);
  const item = page.els['profile-beats'].children[0];
  const img = item.children[0];
  const caption = item.children[1];
  const code = item.children[2];
  assert.equal(img.src, '/api/card?name=Parth_7&kind=beat&game=Hades%20%28II%29');
  assert.equal(img.alt, 'Game Hours beat-it card for Hades (II)');
  assert.match(caption.textContent, /Hades \(II\) · finished 20 Dec 2026/);
  assert.match(code.textContent, /kind=beat&game=Hades%20%28II%29/);
  assert.match(code.textContent, /profile\?name=Parth_7/);
});
test('shared reviews render on the public profile with a spoiler blur and reveal toggle', async () => {
  const profile = {
    displayName: 'Parth_7',
    totalSeconds: 9000,
    sessionCount: 12,
    weekSeconds: 4500,
    topGames: [{ name: 'Hades II', seconds: 7200 }],
    recentActivity: [],
    playDays: [],
    reviews: [
      { game: 'Hades II', gameKey: 'hades ii', halfStars: 9, verdict: 'Great bosses', notes: 'The hidden twist is real', spoiler: true, updatedAt: '2026-12-28T10:00:00.000Z' },
      { game: 'Celeste', gameKey: 'celeste', halfStars: 10, verdict: 'Perfect', notes: 'No spoilers here', spoiler: false, updatedAt: '2026-12-27T10:00:00.000Z' },
    ],
  };
  const page = runProfile('?name=Parth_7', { ok: true, public: true, profile });
  await page.promise;
  const list = page.els['profile-reviews'];
  assert.equal(page.els['profile-reviews-empty'].hidden, true);
  assert.equal(list.children.length, 2);
  const first = list.children[0];
  assert.equal(first.className, 'profile-review');
  assert.equal(first.children[0].children[0].textContent, 'Hades II');
  assert.match(first.children[0].children[1].textContent, /4\.5 \/ 5 stars · Spoiler notes/);
  assert.equal(first.children[1].textContent, 'Great bosses');
  const spoiler = first.children[2];
  assert.equal(spoiler.className, 'review-spoiler');
  const button = spoiler.children[0];
  const notes = spoiler.children[1];
  assert.equal(button.textContent, 'Reveal spoiler');
  assert.equal(button.getAttribute('aria-expanded'), 'false');
  assert.equal(notes.textContent, 'The hidden twist is real');
  assert.equal(notes.classList.contains('is-spoiler'), true);
  assert.equal(notes.classList.contains('is-revealed'), false);
  await button.listeners.click();
  assert.equal(notes.classList.contains('is-revealed'), true);
  assert.equal(button.textContent, 'Hide spoiler');
  assert.equal(button.getAttribute('aria-expanded'), 'true');
  await button.listeners.click();
  assert.equal(notes.classList.contains('is-revealed'), false);
  assert.equal(button.getAttribute('aria-expanded'), 'false');
  const second = list.children[1];
  assert.equal(second.children[2].className, 'review-notes');
  assert.equal(second.children[2].classList.contains('is-spoiler'), false);
  assert.equal(second.children[2].textContent, 'No spoilers here');
});
test('private or unknown profiles show no stats, and lookup and failure states are honest', async () => {
  const privatePage = runProfile('?name=Private_One', { ok: true, public: false });
  const privateResult = await privatePage.promise;
  assert.equal(privateResult.public, false);
  assert.equal(privatePage.els['profile-private'].hidden, false);
  assert.equal(privatePage.els['profile-view'].hidden, true);
  assert.match(privatePage.els['profile-private-text'].textContent, /private or does not exist/);
  const missing = runProfile('', { ok: true, public: false });
  await missing.promise;
  assert.equal(missing.els['profile-private'].hidden, false);
  assert.equal(missing.calls.length, 0);
  const failed = runProfile('?name=Parth_7', null, async () => { throw new Error('offline'); });
  await failed.promise;
  assert.equal(failed.els['profile-error'].hidden, false);
  assert.match(failed.els['profile-error-text'].textContent, /Could not load/);
  const lookup = runProfile('', { ok: true, public: false });
  await lookup.promise;
  lookup.els['profile-lookup-input'].value = 'New_Name';
  await lookup.els['profile-lookup'].listeners.submit({ preventDefault() {} });
  assert.equal(lookup.loc.assigned, '/profile?name=New_Name');
});
