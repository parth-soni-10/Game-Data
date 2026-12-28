// Shared review rendering for the public profile and the signed-in dashboard.
// Every value is written with textContent. Spoiler notes start blurred and are
// revealed only when the reader presses the reveal button.
export function reviewRatingText(halfStars) {
  const half = Math.max(0, Math.min(10, Math.round(Number(halfStars) || 0)));
  return half > 0 ? `${(half / 2).toFixed(1)} / 5 stars` : '';
}

export function createReviewNotes(doc, notes, spoiler) {
  if (!doc) return null;
  const text = String(notes || '').trim();
  if (!text) return null;
  const p = doc.createElement('p');
  p.className = 'review-notes';
  p.textContent = text;
  if (spoiler !== true) return p;
  p.classList.add('is-spoiler');
  const wrap = doc.createElement('div');
  wrap.className = 'review-spoiler';
  const button = doc.createElement('button');
  button.type = 'button';
  button.className = 'review-spoiler__button';
  button.textContent = 'Reveal spoiler';
  button.setAttribute('aria-expanded', 'false');
  button.addEventListener('click', () => {
    const on = p.classList.toggle('is-revealed');
    button.textContent = on ? 'Hide spoiler' : 'Reveal spoiler';
    button.setAttribute('aria-expanded', on ? 'true' : 'false');
  });
  wrap.appendChild(button);
  wrap.appendChild(p);
  return wrap;
}

function reviewMeta(review) {
  const parts = [];
  const rating = reviewRatingText(review && review.halfStars);
  if (rating) parts.push(rating);
  if (review && review.spoiler === true && String(review.notes || '').trim()) parts.push('Spoiler notes');
  return parts.join(' · ');
}

export function renderPublicReviews(doc, root, empty, reviews) {
  const list = Array.isArray(reviews) ? reviews : [];
  if (empty) empty.hidden = list.length > 0;
  if (!root || !doc) return;
  root.textContent = '';
  list.forEach((review) => {
    if (!review || typeof review !== 'object') return;
    const game = String(review.game || '').trim();
    if (!game) return;
    const article = doc.createElement('article');
    article.className = 'profile-review';
    const head = doc.createElement('div');
    head.className = 'profile-review__head';
    const title = doc.createElement('h3');
    title.className = 'profile-review__game';
    title.textContent = game;
    head.appendChild(title);
    const metaText = reviewMeta(review);
    if (metaText) {
      const meta = doc.createElement('span');
      meta.className = 'profile-review__meta';
      meta.textContent = metaText;
      head.appendChild(meta);
    }
    article.appendChild(head);
    const verdict = String(review.verdict || '').trim();
    if (verdict) {
      const v = doc.createElement('p');
      v.className = 'profile-review__verdict';
      v.textContent = verdict;
      article.appendChild(v);
    }
    const notes = createReviewNotes(doc, review.notes, review.spoiler === true);
    if (notes) article.appendChild(notes);
    root.appendChild(article);
  });
}

export function renderOwnReviews(doc, root, empty, reviews, actions = {}) {
  const list = Array.isArray(reviews) ? reviews : [];
  if (empty) empty.hidden = list.length > 0;
  if (!root || !doc) return;
  root.textContent = '';
  list.forEach((review) => {
    if (!review || typeof review !== 'object') return;
    const game = String(review.game || '').trim();
    if (!game) return;
    const li = doc.createElement('li');
    li.className = 'review-item';
    const info = doc.createElement('div');
    info.className = 'review-item__info';
    const title = doc.createElement('strong');
    title.className = 'review-item__game';
    title.textContent = game;
    info.appendChild(title);
    const metaText = reviewMeta(review);
    if (metaText) {
      const meta = doc.createElement('span');
      meta.className = 'review-item__meta';
      meta.textContent = metaText;
      info.appendChild(meta);
    }
    const verdict = String(review.verdict || '').trim();
    if (verdict) {
      const v = doc.createElement('p');
      v.className = 'review-item__verdict';
      v.textContent = verdict;
      info.appendChild(v);
    }
    const notes = createReviewNotes(doc, review.notes, review.spoiler === true);
    if (notes) info.appendChild(notes);
    li.appendChild(info);
    const row = doc.createElement('div');
    row.className = 'review-item__actions';
    const edit = doc.createElement('button');
    edit.type = 'button';
    edit.className = 'recap-button';
    edit.textContent = 'Edit';
    edit.addEventListener('click', () => { if (typeof actions.onEdit === 'function') actions.onEdit(review); });
    const del = doc.createElement('button');
    del.type = 'button';
    del.className = 'recap-button recap-button--danger';
    del.textContent = 'Delete';
    del.addEventListener('click', () => { if (typeof actions.onDelete === 'function') actions.onDelete(review); });
    row.appendChild(edit);
    row.appendChild(del);
    li.appendChild(row);
    root.appendChild(li);
  });
}
