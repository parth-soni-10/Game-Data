import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';

const css = readFileSync(new URL('../web/css/site.css', import.meta.url), 'utf8');
const recapCss = readFileSync(new URL('../web/css/recap.css', import.meta.url), 'utf8');

function blockAfter(text, start) {
  const open = text.indexOf('{', start);
  assert.notEqual(open, -1, 'missing opening brace');
  let depth = 0;
  for (let i = open; i < text.length; i += 1) {
    if (text[i] === '{') depth += 1;
    else if (text[i] === '}') {
      depth -= 1;
      if (depth === 0) return text.slice(open + 1, i);
    }
  }
  assert.fail('unclosed block');
}

function rule(text, selector) {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&');
  const match = text.match(new RegExp(`(^|\\n)\\s*${escaped}\\s*\\{`));
  assert.ok(match, `missing rule ${selector}`);
  return blockAfter(text, match.index + match[0].lastIndexOf('{') - 1);
}

function mediaBlock(needle) {
  for (const prefix of ['@media (min-width: 56rem)', '@media (min-width: 48rem)']) {
    let index = 0;
    while ((index = css.indexOf(prefix, index)) !== -1) {
      const body = blockAfter(css, index);
      if (body.includes(needle)) return body;
      index += 1;
    }
  }
  assert.fail(`missing media block with ${needle}`);
}

function remPx(body, property) {
  const match = body.match(new RegExp(`${property}\\s*:\\s*([0-9.]+)rem`));
  assert.ok(match, `missing ${property}`);
  return Number(match[1]) * 16;
}

test('store labels are at least 12px at every width', () => {
  assert.ok(remPx(rule(css, '.game__source'), 'font-size') >= 12);
});

test('game actions are at least 13px', () => {
  assert.ok(remPx(rule(css, '.game__action'), 'font-size') >= 13);
});

test('hero meta is 13px with tighter tracking', () => {
  const meta = rule(css, '.hero__meta');
  assert.ok(remPx(meta, 'font-size') >= 13);
  assert.match(meta, /letter-spacing:\s*0\.04em/);
});

test('hero meta and page updated lines keep mono type in sentence case, and the brand clock stays still', () => {
  for (const selector of ['.hero__meta', '.prose__updated']) {
    const style = rule(css, selector);
    assert.match(style, /font-family:\s*var\(--mono\)/);
    assert.doesNotMatch(style, /text-transform:\s*uppercase/);
  }
  assert.doesNotMatch(css, /@keyframes tick\b/);
  assert.doesNotMatch(css, /animation:\s*tick\b/);
  assert.doesNotMatch(css, /\.brand__second|\.m-ring|\.m-hand|\.m-disc/);
  const mark = rule(css, '.brand__mark');
  assert.match(mark, /width:\s*2rem/);
  assert.match(mark, /height:\s*2rem/);
});

test('the hero picture fills its frame in both themes', () => {
  assert.match(rule(css, '.hero__shot picture'), /display:\s*block/);
});

test('the desktop image wall is a balanced 2x2 grid', () => {
  assert.match(rule(css, '.shots__side'), /display:\s*contents/);
  const desktop = mediaBlock('.shots__wall');
  assert.match(desktop, /grid-template-columns:\s*repeat\(2,\s*minmax\(0,\s*1fr\)\)/);
  assert.doesNotMatch(desktop, /\.shots__side\s*\{/);
  const img = rule(desktop, '.shots__wall .shot img');
  assert.match(img, /aspect-ratio:\s*16\s*\/\s*10/);
  assert.match(img, /object-fit:\s*cover/);
});

test('the delete row action uses the error token in both themes', () => {
  const match = css.match(/\.game__action--danger:hover,\s*\.game__action--danger:focus-visible\s*\{([^}]*)\}/);
  assert.ok(match, 'missing danger hover rule');
  assert.match(match[1], /color:\s*var\(--error\)/);
  assert.doesNotMatch(match[1], /--danger|#a33a2b/);
});

test('long dashboard names can wrap inside their containers', () => {
  assert.match(rule(css, '.game__source'), /overflow-wrap:\s*anywhere/);
  const name = rule(css, '.game__name');
  assert.match(name, /overflow-wrap:\s*anywhere/);
  assert.match(name, /white-space:\s*normal/);
  assert.doesNotMatch(name, /text-overflow:\s*ellipsis/);
});

test('input and quiet-button borders use the control border token', () => {
  assert.match(css, /--line-control:\s*#7e846f/);
  assert.match(css, /--line-control:\s*#6e7563/);
  assert.match(rule(css, '.field__input'), /border:\s*1px solid var\(--line-control\)/);
  assert.match(rule(css, '.btn--quiet'), /border-color:\s*var\(--line-control\)/);
});

test('short pages push the footer to the bottom and main focus has no ring', () => {
  const body = rule(css, 'body');
  assert.match(body, /display:\s*flex/);
  assert.match(body, /flex-direction:\s*column/);
  assert.match(body, /min-height:\s*100vh/);
  assert.match(rule(css, 'main'), /flex:\s*1 0 auto/);
  assert.match(rule(css, 'main:focus'), /outline:\s*none/);
});

test('game row actions have a 44px target and a tight desktop gap', () => {
  const action = rule(css, '.game__action');
  assert.match(action, /display:\s*inline-flex/);
  assert.match(action, /align-items:\s*center/);
  assert.match(action, /min-height:\s*44px/);
  const desktop = mediaBlock('.game__actions');
  const actions = rule(desktop, '.game__actions');
  assert.match(actions, /flex-direction:\s*column/);
  assert.match(actions, /gap:\s*0\.125rem/);
});

test('reduced motion focus keeps the primary button readable without hover', () => {
  const start = css.indexOf('@media (prefers-reduced-motion: reduce) {');
  assert.notEqual(start, -1, 'missing reduced-motion block');
  const block = blockAfter(css, start);
  assert.match(block, /\.btn--primary:focus-visible\s*\{[^}]*background:\s*var\(--btn-hover-bg\)/);
  assert.match(block, /\.btn--primary:focus-visible\s*\{[^}]*color:\s*var\(--btn-hover-ink\)/);
});

test('dashboard error and action notes use the error colour', () => {
  assert.match(rule(css, '#action-note'), /color:\s*var\(--error\)/);
  assert.match(rule(css, '#state-error .state__title'), /color:\s*var\(--error\)/);
  assert.match(rule(css, '.hero__count'), /min-height:\s*1\.2em/);
  assert.match(rule(css, '.hero__release'), /min-height:\s*1\.2em/);
  const releaseItem = rule(css, '.hero__release-item');
  assert.match(releaseItem, /display:\s*inline-block/);
  assert.match(releaseItem, /white-space:\s*nowrap/);
});

test('dashboard full play time totals wrap and stay readable at 390, 768 and 1280 widths', () => {
  const hero = rule(recapCss, '.recap-hero__total');
  assert.match(hero, /font-size:\s*clamp\(3\.1rem,\s*7\.5vw,\s*4\.9rem\)/);
  assert.match(hero, /overflow-wrap:\s*anywhere/);
  assert.match(rule(recapCss, '#recap-total'), /display:\s*block/);
  assert.doesNotMatch(recapCss, /\.recap-hero__exact/);
  const kpi = rule(recapCss, '.recap-kpi__value');
  assert.match(kpi, /font-size:\s*clamp\(1\.35rem,\s*1\.8vw,\s*2rem\)/);
  assert.match(kpi, /overflow-wrap:\s*break-word/);
  assert.match(rule(recapCss, '.recap-kpi__row'), /flex-wrap:\s*wrap/);
  assert.match(rule(recapCss, '.recap-side__big'), /overflow-wrap:\s*anywhere/);
  assert.match(rule(recapCss, '.recap-kpis'), /grid-template-columns:\s*repeat\(3,\s*minmax\(0,\s*1fr\)\)/);
  assert.match(recapCss, /@media \(max-width: 63\.9rem\)/);
  const phoneStart = recapCss.indexOf('@media (max-width: 40rem)');
  assert.notEqual(phoneStart, -1, 'missing phone breakpoint');
  const phone = blockAfter(recapCss, phoneStart);
  assert.match(phone, /\.recap-hero__total\s*\{[^}]*font-size:\s*clamp\(2\.5rem,\s*12vw,\s*3\.4rem\)/);
  assert.match(phone, /\.recap-kpis\s*\{[^}]*grid-template-columns:\s*minmax\(0,\s*1fr\)/);
});

test('dashboard game names wrap on phones instead of hiding behind an ellipsis', () => {
  const phoneStart = recapCss.indexOf('@media (max-width: 40rem)');
  assert.notEqual(phoneStart, -1, 'missing phone breakpoint');
  const phone = blockAfter(recapCss, phoneStart);
  const ranked = rule(phone, '.ranked__name');
  assert.match(ranked, /white-space:\s*normal/);
  assert.match(ranked, /overflow-wrap:\s*anywhere/);
  assert.match(ranked, /text-overflow:\s*clip/);
  assert.doesNotMatch(ranked, /text-overflow:\s*ellipsis/);
  const poster = rule(phone, '.poster-tile__name');
  assert.match(poster, /display:\s*block/);
  assert.match(poster, /overflow-wrap:\s*anywhere/);
  assert.match(poster, /-webkit-line-clamp:\s*unset/);
});

test('the dashboard uses the soft reference palette in light and dark themes', () => {
  const light = recapCss.slice(0, recapCss.indexOf(':root[data-theme="dark"]'));
  assert.match(light, /--recap-accent:\s*#4053d6/);
  assert.match(light, /--recap-glow-a:/);
  assert.match(light, /--recap-glow-b:/);
  assert.match(light, /--recap-hero-bg:/);
  assert.match(recapCss, /:root\[data-theme="dark"\] body\.recap-page/);
  assert.match(recapCss, /@media \(prefers-color-scheme: dark\)/);
  assert.match(recapCss, /--recap-accent:\s*#e9b25d/);
  const canvas = rule(recapCss, '.recap-canvas');
  assert.match(canvas, /radial-gradient\(var\(--recap-dots\)/);
  assert.match(canvas, /var\(--recap-glow-b\)/);
  assert.match(canvas, /var\(--recap-glow-a\)/);
});

test('the dashboard uses a compact section nav, slim top bar and sparkline KPI', () => {
  const html = readFileSync(new URL('../web/dashboard.html', import.meta.url), 'utf8');
  assert.match(html, /class="recap-mobilenav" aria-label="Recap sections"/);
  for (const page of ['recap', 'overview', 'rhythm', 'games', 'insights', 'leaderboard', 'manage']) {
    assert.match(
      html,
      new RegExp(`class="recap-mobilenav__row[^"]*" href="/dashboard/${page}"[^>]*data-nav="${page}"`),
      `phone nav is missing ${page}`,
    );
  }
  const actions = html.slice(
    html.indexOf('<div class="recap-top__actions">'),
    html.indexOf('</header>'),
  );
  assert.ok(actions.includes('id="recap-controls"'), 'period controls sit in the top actions');
  assert.ok(
    actions.indexOf('id="recap-controls"') < actions.indexOf('id="theme-toggle"'),
    'period controls sit before the account and theme tools',
  );
  assert.match(actions, /id="period-prev"/);
  assert.match(actions, /data-period="week"/);
  assert.match(html, /class="recap-kpi recap-kpi--plain"/);
  assert.match(html, /id="kpi-spark"/);
  assert.ok(!/id="recap-controls"[\s\S]*id="recap-controls"/.test(html), 'one period control set');
  const nav = rule(recapCss, '.recap-mobilenav');
  assert.match(nav, /display:\s*none/);
  const mobileStart = recapCss.indexOf('@media (max-width: 63.9rem)');
  const mobile = blockAfter(recapCss, mobileStart);
  assert.match(mobile, /\.recap-mobilenav\s*\{[^}]*display:\s*flex/);
  assert.match(rule(recapCss, '.recap-mobilenav__row'), /min-height:\s*2\.75rem/);
  assert.match(rule(recapCss, '.recap-mobilenav__row.is-active'), /background:\s*var\(--recap-accent\)/);
  assert.match(rule(recapCss, '.spark__svg'), /display:\s*block/);
  assert.match(rule(recapCss, '.spark__line'), /stroke:\s*var\(--recap-accent\)/);
  assert.match(rule(recapCss, '.recap-frame'), /border-radius:\s*var\(--recap-radius-frame\)/);
  assert.match(rule(recapCss, '.recap-panel'), /border-radius:\s*var\(--recap-radius-card\)/);
  assert.match(recapCss, /--recap-pad-card:\s*1\.6rem/);
});

test('each sidebar page has its own URL, section rule and count wording', () => {
  const html = readFileSync(new URL('../web/dashboard.html', import.meta.url), 'utf8');
  for (const page of ['recap', 'overview', 'rhythm', 'games', 'insights', 'leaderboard', 'manage']) {
    assert.match(
      html,
      new RegExp(`class="recap-nav__row[^"]*" href="/dashboard/${page}" data-nav="${page}"`),
      `sidebar row is missing ${page}`,
    );
    assert.match(
      recapCss,
      new RegExp(`\\.recap-main\\[data-page="${page}"\\] \\[data-page-section\\]:not\\(\\[data-page-section~="${page}"\\]\\)`),
      `section rule is missing ${page}`,
    );
  }
  for (const page of ['recap', 'overview', 'rhythm', 'games', 'leaderboard', 'manage']) {
    assert.match(readFileSync(new URL('../web/_redirects', import.meta.url), 'utf8'), new RegExp(`^/dashboard/${page} /dashboard 200$`, 'm'));
  }
  assert.match(html, /Your <span id="game-count">0<\/span> <span id="game-count-word">games<\/span>/);
  assert.match(html, /Sorted by time in this period/);
  assert.match(html, /id="leaderboard-lock-note"/);
  assert.match(html, /<p class="recap-nav__label">Recap<\/p>/);
  assert.match(html, /<p class="recap-nav__label">Insights<\/p>/);
  assert.match(html, /<p class="recap-nav__label">Library<\/p>/);
  assert.doesNotMatch(html, /recap-nav__label--link/);
  const active = rule(recapCss, '.recap-nav__row.is-active');
  assert.match(active, /background:\s*var\(--recap-accent\)/);
  assert.match(active, /color:\s*var\(--recap-on-accent\)/);
  assert.match(rule(recapCss, '.recap-nav__row'), /border-radius:\s*999px/);
  assert.match(rule(recapCss, '.recap-user__avatar'), /background:\s*var\(--recap-accent\)/);
  assert.match(rule(recapCss, '.leaderboard-lock'), /border-radius:\s*12px/);
});

test('inline code, the suggest pill and leaderboard player links use the site fonts and 44px targets', () => {
  const code = rule(css, '.prose code');
  assert.match(code, /font-family:\s*var\(--mono\)/);
  assert.match(rule(css, '.suggest-pill'), /min-height:\s*44px/);
  const player = rule(recapCss, '.leaderboard-player-row');
  assert.match(player, /display:\s*block/);
  assert.match(player, /min-height:\s*44px/);
});

test('the site resets form controls, keeps touch targets and respects reduced motion', () => {
  assert.match(css, /button,\s*\ninput,\s*\ntextarea\s*\{/);
  assert.match(rule(css, '.field__toggle'), /min-height:\s*2\.75rem/);
  assert.match(rule(css, '.hero__proof a'), /padding-block:\s*0\.85rem/);
  assert.doesNotMatch(css, /\.notfound__actions \.btn--primary/);
  assert.doesNotMatch(css, /\.notfound__actions \.btn--quiet/);
  const revealStart = css.indexOf('.reveal');
  const revealReduce = css.indexOf('@media (prefers-reduced-motion: reduce) {', revealStart);
  assert.match(blockAfter(css, revealReduce), /\.reveal\s*\{[^}]*opacity:\s*1/);
});

test('the manage games filter button wraps cleanly on phone widths', () => {
  const phoneStart = recapCss.indexOf('@media (max-width: 40rem)');
  assert.ok(phoneStart >= 0, 'phone media block exists');
  const phone = blockAfter(recapCss, phoneStart);
  const actions = rule(phone, '.recap-manage__actions');
  assert.match(actions, /width:\s*100%/);
  assert.match(actions, /justify-content:\s*flex-start/);
  const button = rule(phone, '.recap-manage__actions .recap-button');
  assert.match(button, /width:\s*100%/);
});

test('the dashboard shell uses 44px targets and reduced motion', () => {
  assert.match(rule(recapCss, '.recap-tabs button'), /min-height:\s*2\.75rem/);
  assert.match(rule(recapCss, '.recap-button'), /min-height:\s*2\.75rem/);
  assert.match(rule(recapCss, '.recap-icon-button'), /width:\s*2\.75rem/);
  assert.match(rule(recapCss, '.recap-menu__item'), /min-height:\s*2\.75rem/);
  assert.match(rule(recapCss, '.recap-nav__row'), /min-height:\s*2\.75rem/);
  assert.match(rule(recapCss, '.recap-nav__btn'), /width:\s*2\.75rem/);
  assert.match(rule(recapCss, '.recap-account__btn'), /min-height:\s*2\.75rem/);
  assert.match(rule(recapCss, '.recap-footer a'), /min-height:\s*2\.75rem/);
  assert.match(rule(recapCss, '.recap-page .game__action'), /min-height:\s*2\.75rem/);
  assert.match(rule(recapCss, '.rhythm__zone'), /background:\s*transparent/);
  assert.ok(remPx(rule(recapCss, '.rhythm__tick'), 'font-size') >= 12);
  assert.ok(remPx(rule(recapCss, '.weekbars__day'), 'font-size') >= 12);
  assert.ok(remPx(rule(recapCss, '.poster-tile__time'), 'font-size') >= 12);
  assert.match(recapCss, /#recap-content\[aria-busy="true"\]/);
  assert.match(recapCss, /\.recap-mobile-week\s*\{[^}]*display:\s*block/);
  assert.match(recapCss, /\.recap-page \.game__hours::before\s*\{[^}]*Played/);
  assert.match(recapCss, /\.leaderboard-public \.site-footer__note\s*\{[^}]*color:\s*var\(--recap-muted\)/);
  assert.match(recapCss, /\.recap-footer \.site-footer__note\s*\{[^}]*color:\s*var\(--recap-muted\)/);
  const reduceStart = recapCss.indexOf('@media (prefers-reduced-motion: reduce) {');
  assert.match(blockAfter(recapCss, reduceStart), /\.recap-page \*[^}]*animation:\s*none !important/);
  assert.match(recapCss, /\.reduce-motion \*[^}]*transition:\s*none !important/);
});

test('the de-slop pass keeps two typefaces, 4px title gaps and no eyebrow decoration', () => {
  const allCss = css + recapCss;
  const families = [...allCss.matchAll(/@font-face\s*\{[^}]*font-family:\s*'([^']+)'/g)].map((match) => match[1]);
  assert.deepEqual([...new Set(families)].sort(), ['IBM Plex Mono', 'Space Grotesk']);
  assert.doesNotMatch(allCss, /\.recap-eyebrow|\.rule-draw|\.prose__badge|\.prose__icon|\.auth__badge|\.btn__icon--arrow|\.fact::before/);
  assert.doesNotMatch(allCss, /\.recap-chip::before/);
  assert.match(rule(css, '.section-head'), /gap:\s*0\.25rem/);
  assert.match(rule(recapCss, '.recap-note'), /margin:\s*0\.25rem 0 0/);
  assert.match(rule(recapCss, '.leaderboard-public__title'), /margin:\s*0 0 0\.25rem/);
  for (const page of ['index.html', 'about.html', 'help/why-is-my-playtime-wrong.html', 'contact.html', 'privacy.html', 'changelog.html', 'login.html', 'leaderboard.html', 'dashboard.html', '404.html', 'compare.html', 'open-source.html', 'how-detection-works.html', 'burn-rate-calculator.html', 'steam-backlog-calculator.html']) {
    const html = readFileSync(new URL(`../web/${page}`, import.meta.url), 'utf8');
    assert.doesNotMatch(html, /recap-eyebrow|rule-draw|prose__badge|prose__icon|auth__badge|btn__icon--arrow/, page);
    assert.doesNotMatch(html, /<span aria-hidden="true">·<\/span>/, page);
  }
  for (const page of ['leaderboard.html', 'dashboard.html']) {
    const html = readFileSync(new URL(`../web/${page}`, import.meta.url), 'utf8');
    assert.doesNotMatch(html, /<strong>Game Hours<\/strong> ·/, page);
  }
});

test('the UI check pass keeps rows clickable, loading consistent and text lean', () => {
  const page = (name) => readFileSync(new URL(`../web/${name}`, import.meta.url), 'utf8');
  const dashboard = page('dashboard.html');
  const leaderboard = page('leaderboard.html');
  const login = page('login.html');
  for (const id of ['hero-kind-chip', 'glance-chip', 'games-chip', 'manage-chip']) {
    assert.doesNotMatch(dashboard, new RegExp(`id="${id}"`), `${id} is not an exception badge`);
  }
  assert.doesNotMatch(dashboard, /<span class="recap-chip recap-chip--muted">All time<\/span>/);
  assert.match(dashboard, /id="goal-status">In progress<\/span>/, 'status badge stays');
  for (const name of ['dashboard.html', 'leaderboard.html']) {
    assert.doesNotMatch(page(name), /Your play time, counted for you/, `${name} has no footer tagline`);
  }
  assert.doesNotMatch(login, /The dashboard shows your hours\. You can mark an app as not a game/);
  assert.match(login, /<p class="auth__hint"><a href="\/privacy">How your data is handled<\/a><\/p>/);
  assert.match(dashboard, /class="state recap-state recap-state--loading" id="state-loading"/);
  assert.match(dashboard, /class="recap-skeleton" aria-hidden="true"/);
  assert.doesNotMatch(dashboard, /loading-spinner--lg/);
  assert.match(leaderboard, /class="leaderboard-status leaderboard-status--loading" id="leaderboard-status"[^>]*>\s*<span class="sr-only">Loading the leaderboard…<\/span>\s*<div class="leaderboard-skeleton" aria-hidden="true">/);
  assert.doesNotMatch(leaderboard, /id="leaderboard-status"[^>]*><span class="loading-spinner"/);
  assert.match(rule(recapCss, '.recap-skeleton'), /display:\s*grid/);
  assert.match(rule(recapCss, '.leaderboard-skeleton'), /grid-template-columns:\s*repeat\(2,\s*minmax\(0,\s*1fr\)\)/);
  assert.match(rule(css, '.loading-spinner'), /border-radius:\s*50%/);
  assert.match(css, /\.site-stats\[hidden\]:not\(\[data-settled\]\)\s*\{[^}]*display:\s*grid !important;[^}]*visibility:\s*hidden/);
  assert.match(css, /\[hidden\]\s*\{\s*display:\s*none !important;/, 'a settled hidden strip collapses');
  const row = rule(recapCss, '.leaderboard-player-row');
  assert.match(row, /display:\s*block/);
  assert.match(row, /min-height:\s*44px/);
  assert.doesNotMatch(recapCss, /\.leaderboard-player-link/);
  const mobilebar = rule(recapCss, '.recap-mobilebar__chip');
  assert.doesNotMatch(mobilebar, /border:|background:|border-radius:/);
  const leaderboardJs = readFileSync(new URL('../web/js/leaderboard.js', import.meta.url), 'utf8');
  assert.match(leaderboardJs, /setProfileBackgroundInert\(true\)/);
  assert.doesNotMatch(leaderboardJs, /heroKindChip|glanceChip|gamesChip|manageChip/);
  const dashboardJs = readFileSync(new URL('../web/js/dashboard.js', import.meta.url), 'utf8');
  assert.doesNotMatch(dashboardJs, /heroKindChip|glanceChip|gamesChip|manageChip/);
});

test('game icons sit inside the placeholder and avatar without changing their size', () => {
  assert.match(rule(recapCss, '.poster-tile__art'), /aspect-ratio:\s*3\s*\/\s*4/);
  const placeholderIcon = rule(recapCss, '.poster-placeholder__icon');
  assert.match(placeholderIcon, /object-fit:\s*contain/);
  assert.match(placeholderIcon, /max-width:\s*64px|width:\s*min\(64px/);
  const tileIcon = rule(recapCss, '.poster-tile__art .poster-placeholder__icon');
  assert.match(tileIcon, /position:\s*relative/);
  assert.match(tileIcon, /opacity:\s*1/);
  assert.match(tileIcon, /width:\s*min\(64px/);
  assert.match(tileIcon, /object-fit:\s*contain/);
  assert.match(rule(recapCss, '.poster-tile:hover .poster-tile__art .poster-placeholder__icon'), /transform:\s*none/);
  assert.match(rule(recapCss, '.poster-placeholder.has-icon'), /font-size:\s*0/);
  assert.match(rule(recapCss, '.poster-placeholder__icon[hidden]'), /display:\s*none/);
  assert.match(rule(recapCss, '.game__avatar'), /width:\s*2\.1rem/);
  assert.match(rule(recapCss, '.game__avatar'), /height:\s*2\.1rem/);
  assert.match(rule(recapCss, '.game__avatar.has-icon'), /font-size:\s*0/);
  const avatarIcon = rule(recapCss, '.game__avatar__icon');
  assert.match(avatarIcon, /object-fit:\s*contain/);
  assert.match(rule(recapCss, '.game__avatar__icon[hidden]'), /display:\s*none/);
});

test('the theme wipe turns off transitions for the whole tree while switching', () => {
  const start = recapCss.indexOf(':root.theme-switching,');
  assert.notEqual(start, -1, 'missing theme-switching transition rule');
  const block = blockAfter(recapCss, start);
  assert.match(block, /transition:\s*none !important/);
  assert.match(recapCss, /:root\.theme-switching \*/);
  assert.match(recapCss, /:root\.theme-switching \*::before/);
  assert.match(recapCss, /:root\.theme-switching \*::after/);
});

test('hero and sign-in titles sit about 4px above their subtitles', () => {
  assert.match(rule(css, '.hero'), /row-gap:\s*0/);
  assert.match(rule(css, '.hero__lede'), /margin-top:\s*0\.25rem/);
  const desktop = mediaBlock('.hero__lede');
  assert.match(desktop, /\.hero__lede\s*\{[^}]*margin-top:\s*0\.25rem/s);
  assert.match(rule(css, '.auth__intro p'), /margin-top:\s*0\.25rem/);
  assert.match(rule(css, '.hero__actions'), /margin-top:\s*2\.5rem/);
  assert.match(rule(css, '.hero__meta'), /margin-top:\s*1\.25rem/);
  assert.match(rule(css, '.hero__shot'), /margin-top:\s*2rem/);
});
