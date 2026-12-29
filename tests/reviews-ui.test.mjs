// Shared review UI rendering and dashboard wiring checks.
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import {
  createReviewNotes,
  renderOwnReviews,
  renderPublicReviews,
  reviewRatingText,
} from '../web/js/reviews-ui.js';

const read = (path) => readFileSync(new URL('../' + path, import.meta.url), 'utf8');

class El {
  constructor(tag = 'div') {
    this.tagName = tag.toUpperCase();
    this.children = [];
    this.hidden = false;
    this.className = '';
    this._text = '';
    this.listeners = {};
    this.attrs = {};
    this.value = '';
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
  get textContent() { return this._text; }
  set textContent(value) {
    this._text = String(value ?? '');
    if (this._text === '') this.children = [];
  }
  appendChild(child) { this.children.push(child); return child; }
  setAttribute(key, value) { this.attrs[key] = String(value); }
  getAttribute(key) { return this.attrs[key] ?? null; }
  addEventListener(type, fn) { this.listeners[type] = fn; }
}
const doc = { createElement: (tag) => new El(tag) };

test('review ratings and spoiler notes render safely with a reveal toggle', async () => {
  assert.equal(reviewRatingText(9), '4.5 / 5 stars');
  assert.equal(reviewRatingText(0), '');
  assert.equal(reviewRatingText(99), '5.0 / 5 stars');
  const plain = createReviewNotes(doc, ' A real note ', false);
  assert.equal(plain.className, 'review-notes');
  assert.equal(plain.textContent, 'A real note');
  assert.equal(plain.classList.contains('is-spoiler'), false);
  assert.equal(createReviewNotes(doc, '   ', false), null);
  const wrap = createReviewNotes(doc, 'The twist <script>', true);
  assert.equal(wrap.className, 'review-spoiler');
  const button = wrap.children[0];
  const notes = wrap.children[1];
  assert.equal(button.textContent, 'Reveal spoiler');
  assert.equal(notes.textContent, 'The twist <script>');
  assert.equal(notes.classList.contains('is-spoiler'), true);
  await button.listeners.click();
  assert.equal(notes.classList.contains('is-revealed'), true);
  assert.equal(button.textContent, 'Hide spoiler');
  assert.equal(button.getAttribute('aria-expanded'), 'true');
  await button.listeners.click();
  assert.equal(notes.classList.contains('is-revealed'), false);
  assert.equal(button.getAttribute('aria-expanded'), 'false');
});

test('the public and own review lists empty honestly and call edit and delete actions', async () => {
  const publicRoot = new El('div');
  const publicEmpty = new El('p');
  publicEmpty.hidden = true;
  renderPublicReviews(doc, publicRoot, publicEmpty, []);
  assert.equal(publicEmpty.hidden, false);
  assert.equal(publicRoot.children.length, 0);
  renderPublicReviews(doc, publicRoot, publicEmpty, [
    { game: 'Hades II', halfStars: 9, verdict: 'Great bosses', notes: 'Secret', spoiler: true },
    { game: 'Celeste', halfStars: 10, verdict: 'Perfect', notes: '', spoiler: false },
  ]);
  assert.equal(publicEmpty.hidden, true);
  assert.equal(publicRoot.children.length, 2);
  assert.equal(publicRoot.children[0].children[0].children[0].textContent, 'Hades II');
  assert.match(publicRoot.children[0].children[0].children[1].textContent, /Spoiler notes/);

  const ownRoot = new El('ul');
  const ownEmpty = new El('p');
  ownEmpty.hidden = true;
  const seen = [];
  renderOwnReviews(doc, ownRoot, ownEmpty, [
    { game: 'Hades II', halfStars: 9, verdict: 'Great bosses', notes: 'Secret', spoiler: true },
  ], {
    onEdit: (review) => seen.push(['edit', review.game]),
    onDelete: (review) => seen.push(['delete', review.game]),
  });
  assert.equal(ownEmpty.hidden, true);
  const item = ownRoot.children[0];
  assert.equal(item.className, 'review-item');
  const actions = item.children[1];
  await actions.children[0].listeners.click();
  await actions.children[1].listeners.click();
  assert.deepEqual(seen, [['edit', 'Hades II'], ['delete', 'Hades II']]);
  renderOwnReviews(doc, ownRoot, ownEmpty, [], {});
  assert.equal(ownEmpty.hidden, false);
  assert.equal(ownRoot.children.length, 0);
});

test('the dashboard has the shared review form with a spoiler option wired to /api/review', () => {
  const html = read('web/dashboard.html');
  const js = read('web/js/insights.js');
  const profileHtml = read('web/profile.html');
  assert.match(html, /id="shared-reviews" aria-labelledby="reviews-title"/);
  assert.match(html, /<form class="reviews-form" id="review-form" novalidate>/);
  assert.match(html, /id="review-game" name="game" type="text" maxlength="200" list="review-game-list"/);
  assert.match(html, /<datalist id="review-game-list"><\/datalist>/);
  assert.match(html, /id="review-stars" name="halfStars"/);
  assert.match(html, /id="review-verdict" name="verdict" type="text" maxlength="120"/);
  assert.match(html, /id="review-notes" name="notes" maxlength="2000"/);
  assert.match(html, /id="review-spoiler" name="spoiler"/);
  assert.match(html, /id="review-note" role="status" aria-live="polite" hidden/);
  assert.match(html, /id="review-list" role="list"/);
  assert.match(js, /import \{ renderOwnReviews \} from '\.\/reviews-ui\.js';/);
  assert.match(js, /fetch\('\/api\/review'/);
  assert.match(js, /function wireReviews\(\)/);
  assert.match(js, /action: 'save'/);
  assert.match(js, /action: 'delete'/);
  assert.match(js, /body\.available === false/);
  assert.match(js, /review-game-list/);
  assert.match(read('web/css/extras.css'), /\.review-notes\.is-spoiler \{/);
  assert.match(read('web/css/extras.css'), /filter: blur\(6px\)/);
  assert.match(profileHtml, /profile-note--flush/);
  assert.match(read('web/css/pages.css'), /filter: blur\(6px\)/);
  assert.match(read('web/functions/api/account.js'), /shared_reviews\?profile_id=eq\./);
});
