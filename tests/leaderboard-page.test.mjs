// Tests for the public leaderboard page and its script.
// Run with: node --test tests/leaderboard-page.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const html = readFileSync(new URL('../web/leaderboard.html', import.meta.url), 'utf8');
const source = readFileSync(new URL('../web/js/leaderboard.js', import.meta.url), 'utf8');

function makeEl(tag = 'div') {
  let text = '';
  const attrs = new Map();
  const classes = new Set();
  const listeners = new Map();
  const el = {
    tagName: tag.toUpperCase(),
    dataset: {},
    hidden: false,
    value: '',
    href: '',
    children: [],
    style: { setProperty() {} },
    classList: {
      add(...names) { for (const name of names) classes.add(name); },
      remove(...names) { for (const name of names) classes.delete(name); },
      toggle(name, on) { if (on) classes.add(name); else classes.delete(name); },
      contains(name) { return classes.has(name); },
    },
    focused: false,
    focus() { this.focused = true; },
    addEventListener(type, fn) { listeners.set(type, fn); },
    setAttribute(name, value) { attrs.set(name, String(value)); },
    getAttribute(name) { return attrs.has(name) ? attrs.get(name) : null; },
    appendChild(child) { this.children.push(child); return child; },
    append(...items) { this.children.push(...items); },
    dispatch(type, event = { preventDefault() {} }) { const fn = listeners.get(type); if (fn) return fn(event); },
  };
  Object.defineProperty(el, 'textContent', {
    get() { return text; },
    set(value) {
      text = String(value);
      if (text === '') el.children = [];
    },
  });
  return el;
}

function runPage(fetchImpl, { search = '', key = '', startViewTransition = null } = {}) {
  const ids = [
    'leaderboard-status', 'leaderboard-content', 'leaderboard-games',
    'leaderboard-users', 'leaderboard-games-empty', 'leaderboard-users-empty',
    'leaderboard-range', 'leaderboard-foot', 'theme-toggle',
    'leaderboard-search', 'leaderboard-search-input', 'leaderboard-search-status',
    'leaderboard-search-results', 'leaderboard-profile', 'leaderboard-profile-name',
    'leaderboard-profile-body', 'leaderboard-sharing', 'leaderboard-sharing-title',
    'leaderboard-sharing-note', 'leaderboard-sharing-toggle', 'leaderboard-sharing-error',
  ];
  const els = Object.fromEntries(ids.map((id) => [id, makeEl()]));
  let active = null;
  for (const id of ids) {
    els[id].id = id;
    els[id].focus = () => { active = els[id]; };
  }
  els['leaderboard-search-results'].hidden = true;
  els['leaderboard-profile'].hidden = true;
  els['leaderboard-sharing'].hidden = true;
  els['leaderboard-sharing-error'].hidden = true;
  els['leaderboard-sharing-toggle'].tagName = 'BUTTON';
  const storage = new Map();
  if (key) storage.set('gamehours.key', key);
  const meta = makeEl('meta');
  const document = {
    documentElement: makeEl('html'),
    getElementById(id) { return els[id] || null; },
    createElement(tag) { return makeEl(tag); },
    querySelectorAll(selector) { return selector === 'meta[name="theme-color"]' ? [meta] : []; },
  };
  if (startViewTransition) document.startViewTransition = startViewTransition;
  const window = { matchMedia: () => ({ matches: false, addEventListener() {} }), location: { search } };
  const localStorage = {
    getItem(name) { return storage.has(name) ? storage.get(name) : null; },
    setItem(name, value) { storage.set(name, String(value)); },
  };
  vm.runInNewContext(source, {
    window,
    document,
    localStorage,
    fetch: fetchImpl,
    AbortController,
    setTimeout,
    clearTimeout,
    console,
  }, { filename: 'leaderboard.js' });
  const settle = async () => {
    for (let i = 0; i < 4; i += 1) await new Promise((resolve) => setTimeout(resolve, 0));
  };
  return { els, storage, meta, root: document.documentElement, settle, active: () => active };
}

test('the public page is read only, keyless for visitors and linked from the site', () => {
  assert.match(html, /<script type="module" src="\/js\/hashed\/leaderboard\.[0-9a-f]{12}\.js"><\/script>/);
  assert.match(html, /id="leaderboard-games"/);
  assert.match(html, /id="leaderboard-users"/);
  assert.match(html, /Only players who turned it on appear here\./);
  assert.match(html, /You can turn it off at any time\./);
  assert.match(html, /turn on the leaderboard on its Leaderboard page/);
  assert.doesNotMatch(html, /leaderboard in Settings/);
  assert.match(html, /<form class="leaderboard-search" id="leaderboard-search" role="search">/);
  assert.match(html, /<label class="sr-only" for="leaderboard-search-input">Search players by name<\/label>/);
  assert.match(html, /<input[^>]*id="leaderboard-search-input"[^>]*type="search"[^>]*>/);
  assert.doesNotMatch(html, /type="password"|<form[^>]*action=/i);
  assert.doesNotMatch(source, /innerHTML/);
  assert.match(html, /id="leaderboard-profile"/);
  assert.match(html, /id="leaderboard-profile-body"/);
  const privacy = readFileSync(new URL('../web/privacy.html', import.meta.url), 'utf8');
  assert.match(privacy, /turn it on in the Leaderboard page of the app/);
  assert.doesNotMatch(privacy, /turn it on in the app Settings/);
  assert.doesNotMatch(source, /keyHash|innerHTML|document\.cookie/);
  assert.doesNotMatch(source, /localStorage\.setItem\([^)]*SHARING_KEY/);
  assert.match(source, /fetch\('\/api\/leaderboard'/);
  assert.match(source, /fetch\('\/api\/account'/);
  for (const page of ['index.html', 'login.html', 'dashboard.html', 'privacy.html']) {
    const other = readFileSync(new URL(`../web/${page}`, import.meta.url), 'utf8');
    assert.match(other, /href="\/leaderboard"/, `${page} links the leaderboard`);
  }
});

test('the public page draws both lists for anonymous visitors and shows the all time label', async () => {
  const requests = [];
  const page = runPage(async (url, init) => {
    requests.push({ url, init });
    return {
      ok: true,
      status: 200,
      json: async () => ({
        ok: true,
        range: 'all',
        rangeLabel: 'All time',
        games: [
          { rank: 1, name: 'Hades II', seconds: 7200 },
          { rank: 2, name: '<img src=x onerror=alert(1)>', seconds: 3600 },
        ],
        players: [
          { rank: 1, username: 'Parth_7', seconds: 9000 },
          { rank: 2, username: 'Player-4ee7ee', seconds: 3600 },
        ],
      }),
    };
  });
  await page.settle();
  assert.equal(requests.length, 1);
  assert.equal(requests[0].url, '/api/leaderboard');
  assert.equal(page.els['leaderboard-sharing'].hidden, true, 'no banner for signed-out visitors');
  assert.equal(page.els['leaderboard-content'].hidden, false);
  assert.equal(page.els['leaderboard-status'].hidden, true);
  assert.equal(page.els['leaderboard-games'].children.length, 2);
  assert.equal(page.els['leaderboard-users'].children.length, 2);
  assert.equal(page.els['leaderboard-games-empty'].hidden, true);
  assert.equal(page.els['leaderboard-users-empty'].hidden, true);
  assert.match(page.els['leaderboard-range'].textContent, /^All time play time across Game Hours players/);
  const second = page.els['leaderboard-games'].children[1];
  assert.equal(second.getAttribute('role'), null, 'the game row is a list item, not a button');
  const secondButton = second.children[0];
  assert.equal(secondButton.tagName, 'BUTTON');
  assert.equal(secondButton.children[0].children[1].textContent, '<img src=x onerror=alert(1)>');
  assert.equal(secondButton.children[0].children[1].children.length, 0, 'the name is text, not HTML');
  const firstPlayer = page.els['leaderboard-users'].children[0];
  const playerRow = firstPlayer.children[0];
  assert.equal(playerRow.className, 'leaderboard-player-row');
  assert.equal(playerRow.getAttribute('href'), '/leaderboard?player=Parth_7');
  assert.equal(playerRow.children[0].children[1].textContent, 'Parth_7');
});

function textOf(node) {
  if (!node) return '';
  return [String(node.textContent || ''), ...(node.children || []).map(textOf)].join(' ').trim();
}

test('the search box finds public players and shows name, rank and hours with a profile link', async () => {
  const requests = [];
  const page = runPage(async (url) => {
    requests.push(String(url));
    if (String(url).startsWith('/api/leaderboard?q=')) {
      return {
        ok: true,
        status: 200,
        json: async () => ({
          ok: true,
          query: 'par',
          matches: [
            { rank: 1, username: 'Parth_7', seconds: 9000 },
            { rank: 3, username: 'Player-4ee7ee', seconds: 3600 },
          ],
        }),
      };
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, games: [], players: [] }) };
  });
  await page.settle();
  page.els['leaderboard-search-input'].value = 'par';
  let prevented = false;
  await page.els['leaderboard-search'].dispatch('submit', {
    preventDefault() { prevented = true; },
  });
  await page.settle();
  assert.equal(prevented, true);
  assert.ok(requests.includes('/api/leaderboard?q=par'));
  assert.equal(page.els['leaderboard-search-results'].hidden, false);
  assert.equal(page.els['leaderboard-search-results'].children.length, 2);
  const first = page.els['leaderboard-search-results'].children[0];
  const row = first.children[0];
  assert.equal(row.className, 'leaderboard-player-row');
  assert.equal(row.getAttribute('href'), '/leaderboard?player=Parth_7');
  assert.equal(row.children[0].children[0].textContent, '1');
  assert.equal(row.children[0].children[1].textContent, 'Parth_7');
  assert.equal(row.children[0].children[2].textContent, '2h 30m 00s');
  assert.match(page.els['leaderboard-search-status'].textContent, /2 players found/);
});

test('the search box clears, shows no matches and reports a failed search', async () => {
  let reply = async () => ({
    ok: true,
    status: 200,
    json: async () => ({ ok: true, query: 'zzz', matches: [] }),
  });
  const page = runPage(async (url) => {
    if (String(url).startsWith('/api/leaderboard')) return reply();
    return { ok: true, status: 200, json: async () => ({}) };
  });
  await page.settle();
  page.els['leaderboard-search-input'].value = 'zzz';
  await page.els['leaderboard-search'].dispatch('submit', {});
  await page.settle();
  assert.equal(page.els['leaderboard-search-results'].hidden, false, 'the results panel stays in place');
  assert.equal(page.els['leaderboard-search-results'].children.length, 1);
  const emptyItem = page.els['leaderboard-search-results'].children[0];
  assert.equal(emptyItem.getAttribute('role'), 'status');
  assert.match(emptyItem.textContent, /^No player found for .*zzz.*\.$/);
  assert.equal(page.els['leaderboard-search-status'].textContent, '');

  reply = async () => ({ ok: false, status: 502, json: async () => ({}) });
  page.els['leaderboard-search-input'].value = 'par';
  await page.els['leaderboard-search'].dispatch('submit', {});
  await page.settle();
  assert.equal(page.els['leaderboard-search-results'].hidden, true);
  assert.match(page.els['leaderboard-search-status'].textContent, /Could not search players right now/);

  let calls = 0;
  const empty = runPage(async (url) => {
    calls += 1;
    return { ok: true, status: 200, json: async () => ({ ok: true, games: [], players: [] }) };
  });
  await empty.settle();
  const before = calls;
  empty.els['leaderboard-search-input'].value = '   ';
  await empty.els['leaderboard-search'].dispatch('submit', {});
  await empty.settle();
  assert.equal(calls, before, 'an empty search sends no request');
  assert.equal(empty.els['leaderboard-search-status'].textContent, '');
});

test('the no match message names the query, clears on a match and clears when the field is emptied', async () => {
  const page = runPage(async (url) => {
    if (String(url).startsWith('/api/leaderboard?q=')) {
      const query = decodeURIComponent(String(url).split('q=')[1] || '');
      const matches = query === 'par' ? [{ rank: 1, username: 'Parth_7', seconds: 9000 }] : [];
      return { ok: true, status: 200, json: async () => ({ ok: true, query, matches }) };
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, games: [], players: [] }) };
  });
  await page.settle();
  const input = page.els['leaderboard-search-input'];
  const results = page.els['leaderboard-search-results'];
  const status = page.els['leaderboard-search-status'];
  input.focus();
  assert.equal(page.active(), input);
  const type = async (value) => {
    input.value = value;
    input.dispatch('input');
    await new Promise((resolve) => setTimeout(resolve, 350));
    await page.settle();
  };

  await type('nobody');
  assert.equal(results.hidden, false, 'the results panel is shown for a no match state');
  assert.equal(results.children.length, 1);
  const message = results.children[0];
  assert.equal(message.tagName, 'LI');
  assert.equal(message.className, 'leaderboard-search__empty');
  assert.equal(message.getAttribute('role'), 'status');
  assert.equal(message.getAttribute('aria-live'), 'polite');
  assert.equal(message.textContent, 'No player found for \u201cnobody\u201d.');
  assert.equal(status.textContent, '');
  assert.equal(page.active(), input, 'the empty state does not move focus off the search input');

  await type('par');
  assert.equal(results.hidden, false);
  assert.equal(results.children.length, 1);
  assert.equal(results.children[0].children[0].className, 'leaderboard-player-row');
  assert.equal(results.children[0].children[0].children[0].children[1].textContent, 'Parth_7');
  assert.equal(textOf(results).includes('No player found'), false, 'the no match message is gone');
  assert.match(status.textContent, /1 player found/);
  assert.equal(page.active(), input, 'a match does not move focus off the search input');

  input.value = '';
  input.dispatch('input');
  await page.settle();
  assert.equal(results.hidden, true, 'emptying the field hides the results panel');
  assert.equal(results.children.length, 0);
  assert.equal(status.textContent, '');
  assert.equal(page.active(), input, 'clearing does not move focus off the search input');
});

test('a public profile shows real stats, top games and recent activity, with no HTML injection', async () => {
  const requests = [];
  const page = runPage(async (url) => {
    requests.push(String(url));
    if (String(url).startsWith('/api/profile')) {
      return {
        ok: true,
        status: 200,
        json: async () => ({
          ok: true,
          public: true,
          profile: {
            displayName: 'Parth_7',
            totalSeconds: 9000,
            sessionCount: 12,
            topGames: [{ name: '<img src=x onerror=alert(1)>', seconds: 7200 }, { name: 'Hades II', seconds: 1800 }],
            recentActivity: [{ game: 'Hades II', startedAt: '2026-12-20T10:00:00Z', seconds: 600 }],
          },
        }),
      };
    }
    return { ok: true, status: 200, json: async () => ({ ok: true, games: [], players: [] }) };
  }, { search: '?player=Parth_7' });
  await page.settle();
  assert.ok(requests.includes('/api/profile?name=Parth_7'));
  assert.equal(page.els['leaderboard-profile'].hidden, false);
  assert.equal(page.els['leaderboard-profile-name'].textContent, 'Parth_7');
  const body = textOf(page.els['leaderboard-profile-body']);
  assert.match(body, /Total play time/);
  assert.match(body, /2h 30m 00s/);
  assert.match(body, /Sessions/);
  assert.match(body, /12/);
  assert.match(body, /Top games/);
  assert.match(body, /Hades II/);
  assert.match(body, /Recent activity/);
  assert.match(body, /<img src=x onerror=alert\(1\)>/);
  const all = [];
  const walk = (node) => {
    if (!node) return;
    all.push(node);
    for (const child of node.children || []) walk(child);
  };
  walk(page.els['leaderboard-profile-body']);
  assert.equal(all.some((node) => node.tagName === 'IMG'), false, 'a game name is text, not HTML');
});

test('a private profile returns a privacy notice and no stats from a direct request', async () => {
  for (const search of ['?player=Private_Name', '?player=Player-4ee7ee']) {
    const page = runPage(async (url) => {
      if (String(url).startsWith('/api/profile')) {
        return { ok: true, status: 200, json: async () => ({ ok: true, public: false }) };
      }
      return { ok: true, status: 200, json: async () => ({ ok: true, games: [], players: [] }) };
    }, { search });
    await page.settle();
    assert.equal(page.els['leaderboard-profile'].hidden, false);
    assert.equal(page.els['leaderboard-profile-name'].textContent, '');
    assert.equal(
      textOf(page.els['leaderboard-profile-body']),
      'This profile is private. Its stats are hidden.',
    );
  }
});

test('a failed profile request shows an error and no fake stats', async () => {
  const page = runPage(async (url) => {
    if (String(url).startsWith('/api/profile')) return { ok: false, status: 502, json: async () => ({}) };
    return { ok: true, status: 200, json: async () => ({ ok: true, games: [], players: [] }) };
  }, { search: '?player=Parth_7' });
  await page.settle();
  assert.match(textOf(page.els['leaderboard-profile-body']), /Could not load this profile right now/);
  assert.doesNotMatch(textOf(page.els['leaderboard-profile-body']), /Total play time|Hades|Sessions/);
});

test('the public page shows the empty and error states', async () => {
  const empty = runPage(async () => ({
    ok: true,
    status: 200,
    json: async () => ({ ok: true, rangeLabel: 'All time', games: [], players: [] }),
  }));
  await empty.settle();
  assert.equal(empty.els['leaderboard-games'].children.length, 0);
  assert.equal(empty.els['leaderboard-games-empty'].hidden, false);
  assert.equal(empty.els['leaderboard-users-empty'].hidden, false);
  assert.equal(empty.els['leaderboard-content'].hidden, false);

  const failed = runPage(async () => ({ ok: false, status: 502, json: async () => ({}) }));
  await failed.settle();
  assert.equal(failed.els['leaderboard-content'].hidden, true);
  assert.equal(failed.els['leaderboard-status'].hidden, false);
  assert.match(failed.els['leaderboard-status'].textContent, /Could not load the leaderboard right now/);
  assert.equal(failed.els['theme-toggle'].getAttribute('aria-label'), 'Switch to dark theme');
});

test('rows without a usable name do not hide the empty state', async () => {
  const page = runPage(async () => ({
    ok: true,
    status: 200,
    json: async () => ({
      ok: true,
      rangeLabel: 'All time',
      games: [{ rank: 1, name: '   ', seconds: 7200 }],
      players: [{ rank: 1, username: '', seconds: 3600 }],
    }),
  }));
  await page.settle();
  assert.equal(page.els['leaderboard-games'].children.length, 0);
  assert.equal(page.els['leaderboard-users'].children.length, 0);
  assert.equal(page.els['leaderboard-games-empty'].hidden, false);
  assert.equal(page.els['leaderboard-users-empty'].hidden, false);
  assert.equal(page.els['leaderboard-content'].hidden, false);
});

test('the theme button switches the public page and remembers the choice', async () => {
  const page = runPage(async () => ({
    ok: true,
    status: 200,
    json: async () => ({ ok: true, games: [], players: [] }),
  }));
  await page.settle();
  page.els['theme-toggle'].dispatch('click');
  assert.equal(page.storage.get('gamehours.theme'), 'dark');
  assert.equal(page.els['theme-toggle'].getAttribute('aria-label'), 'Switch to light theme');
  assert.equal(page.meta.getAttribute('content'), '#0d1117');
});

test('the theme wipe turns off transitions until the view transition finishes and ignores extra clicks', async () => {
  let release;
  const finished = new Promise((resolve) => { release = resolve; });
  let calls = 0;
  const page = runPage(async () => ({
    ok: true,
    status: 200,
    json: async () => ({ ok: true, games: [], players: [] }),
  }), {
    startViewTransition(commit) {
      calls += 1;
      commit();
      return { finished };
    },
  });
  await page.settle();
  page.els['theme-toggle'].dispatch('click', { clientX: 20, clientY: 20 });
  assert.equal(calls, 1);
  assert.equal(page.root.classList.contains('theme-switching'), true);
  assert.equal(page.root.classList.contains('theme-wipe'), true);
  assert.equal(page.storage.get('gamehours.theme'), 'dark');
  page.els['theme-toggle'].dispatch('click');
  assert.equal(calls, 1, 'a second click during the wipe is ignored');
  assert.equal(page.storage.get('gamehours.theme'), 'dark');
  assert.equal(page.root.classList.contains('theme-switching'), true);
  release();
  await page.settle();
  assert.equal(page.root.classList.contains('theme-switching'), false);
  assert.equal(page.root.classList.contains('theme-wipe'), false);
});

test('a thrown view transition still switches theme and clears the switching class', async () => {
  const page = runPage(async () => ({
    ok: true,
    status: 200,
    json: async () => ({ ok: true, games: [], players: [] }),
  }), {
    startViewTransition() { throw new Error('view transition failed'); },
  });
  await page.settle();
  page.els['theme-toggle'].dispatch('click');
  assert.equal(page.storage.get('gamehours.theme'), 'dark');
  assert.equal(page.els['theme-toggle'].getAttribute('aria-label'), 'Switch to light theme');
  assert.equal(page.root.classList.contains('theme-switching'), false);
  assert.equal(page.root.classList.contains('theme-wipe'), false);
});

function boardReply() {
  return {
    ok: true,
    status: 200,
    json: async () => ({ ok: true, range: 'all', rangeLabel: 'All time', games: [], players: [] }),
  };
}

function accountReply(optIn, status = 200) {
  return {
    ok: status >= 200 && status < 300,
    status,
    json: async () => (status === 200
      ? { ok: true, account: { username: 'Parth_7', displayName: 'Parth_7', leaderboardOptIn: optIn } }
      : { error: 'unavailable' }),
  };
}

test('signed-out visitors see no sharing banner and only the public leaderboard request', async () => {
  const calls = [];
  const page = runPage(async (url, init = {}) => {
    calls.push({ url, method: init.method || 'GET' });
    return boardReply();
  });
  await page.settle();
  assert.equal(page.els['leaderboard-sharing'].hidden, true);
  assert.equal(calls.some((call) => call.url === '/api/account'), false);
});

test('a signed-in player with sharing off sees the banner and can turn sharing on and off without a reload', async () => {
  let optIn = false;
  const calls = [];
  const page = runPage(async (url, init = {}) => {
    const call = { url, method: init.method || 'GET' };
    if (init.body) call.body = JSON.parse(init.body);
    calls.push(call);
    if (url === '/api/account') {
      if (call.body.action === 'leaderboard') optIn = call.body.leaderboardOptIn === true;
      return accountReply(optIn);
    }
    return boardReply();
  }, { key: 'secret-key' });
  await page.settle();

  const getCall = calls.find((call) => call.url === '/api/account');
  assert.deepEqual(getCall.body, { key: 'secret-key', action: 'get' });
  const banner = page.els['leaderboard-sharing'];
  assert.equal(banner.hidden, false);
  assert.equal(banner.dataset.state, 'off');
  assert.equal(page.els['leaderboard-sharing-title'].textContent, 'Your sharing is off');
  assert.equal(
    page.els['leaderboard-sharing-note'].textContent,
    'Your profile is not on the leaderboard. Turn sharing on to show your name and play time.',
  );
  const toggle = page.els['leaderboard-sharing-toggle'];
  assert.equal(toggle.tagName, 'BUTTON');
  assert.equal(toggle.textContent, 'Turn sharing on');
  assert.equal(toggle.disabled, false);

  const boardCalls = () => calls.filter((call) => call.url === '/api/leaderboard').length;
  assert.equal(boardCalls(), 1);
  await toggle.dispatch('click');
  await page.settle();
  const onCall = calls.filter((call) => call.body && call.body.action === 'leaderboard').at(-1);
  assert.deepEqual(onCall.body, { key: 'secret-key', action: 'leaderboard', leaderboardOptIn: true });
  assert.equal(banner.dataset.state, 'on');
  assert.equal(page.els['leaderboard-sharing-title'].textContent, 'Your sharing is on');
  assert.equal(page.els['leaderboard-sharing-note'].textContent, 'You are on the leaderboard.');
  assert.equal(toggle.textContent, 'Turn sharing off');
  assert.equal(toggle.disabled, false);
  assert.equal(boardCalls(), 2, 'the public list reloads in place after the change');
  assert.equal(page.els['leaderboard-sharing-error'].hidden, true);

  await toggle.dispatch('click');
  await page.settle();
  const offCall = calls.filter((call) => call.body && call.body.action === 'leaderboard').at(-1);
  assert.equal(offCall.body.leaderboardOptIn, false);
  assert.equal(banner.dataset.state, 'off');
  assert.equal(page.els['leaderboard-sharing-title'].textContent, 'Your sharing is off');
  assert.equal(toggle.textContent, 'Turn sharing on');
  assert.equal(boardCalls(), 3);
});

test('a signed-in player whose sharing is already on sees the on state and can turn it off', async () => {
  let optIn = true;
  const page = runPage(async (url, init = {}) => {
    if (url === '/api/account') {
      const body = JSON.parse(init.body);
      if (body.action === 'leaderboard') optIn = body.leaderboardOptIn === true;
      return accountReply(optIn);
    }
    return boardReply();
  }, { key: 'secret-key' });
  await page.settle();
  assert.equal(page.els['leaderboard-sharing'].hidden, false);
  assert.equal(page.els['leaderboard-sharing'].dataset.state, 'on');
  assert.equal(page.els['leaderboard-sharing-title'].textContent, 'Your sharing is on');
  assert.equal(page.els['leaderboard-sharing-note'].textContent, 'You are on the leaderboard.');
  assert.equal(page.els['leaderboard-sharing-toggle'].textContent, 'Turn sharing off');
  await page.els['leaderboard-sharing-toggle'].dispatch('click');
  await page.settle();
  assert.equal(optIn, false);
  assert.equal(page.els['leaderboard-sharing'].dataset.state, 'off');
  assert.equal(page.els['leaderboard-sharing-title'].textContent, 'Your sharing is off');
  assert.equal(page.els['leaderboard-sharing-toggle'].textContent, 'Turn sharing on');
});

test('a failed sharing change shows a real error and keeps the previous state', async () => {
  for (const initial of [false, true]) {
    const page = runPage(async (url, init = {}) => {
      if (url === '/api/account') {
        const body = JSON.parse(init.body);
        if (body.action === 'leaderboard') return accountReply(initial, 502);
        return accountReply(initial);
      }
      return boardReply();
    }, { key: 'secret-key' });
    await page.settle();
    const beforeTitle = page.els['leaderboard-sharing-title'].textContent;
    const beforeNote = page.els['leaderboard-sharing-note'].textContent;
    const beforeButton = page.els['leaderboard-sharing-toggle'].textContent;
    const beforeState = page.els['leaderboard-sharing'].dataset.state;
    await page.els['leaderboard-sharing-toggle'].dispatch('click');
    await page.settle();
    assert.equal(page.els['leaderboard-sharing-title'].textContent, beforeTitle);
    assert.equal(page.els['leaderboard-sharing-note'].textContent, beforeNote);
    assert.equal(page.els['leaderboard-sharing-toggle'].textContent, beforeButton);
    assert.equal(page.els['leaderboard-sharing'].dataset.state, beforeState);
    assert.equal(page.els['leaderboard-sharing-toggle'].disabled, false);
    assert.equal(page.els['leaderboard-sharing-error'].hidden, false);
    assert.match(page.els['leaderboard-sharing-error'].textContent, /Could not update leaderboard sharing/);
  }
});

test('the sharing banner uses a native site button and has a phone layout', () => {
  const css = readFileSync(new URL('../web/css/recap.css', import.meta.url), 'utf8');
  assert.match(html, /<section class="leaderboard-sharing" id="leaderboard-sharing"[^>]*hidden>/);
  assert.match(html, /<button class="recap-button recap-button--primary" type="button" id="leaderboard-sharing-toggle">Turn sharing on<\/button>/);
  assert.match(html, /id="leaderboard-sharing-error" role="alert" hidden/);
  assert.match(css, /\.leaderboard-sharing\s*\{[^}]*var\(--recap-/s);
  assert.match(css, /\.leaderboard-sharing\[data-state='on'\]/);
  assert.match(css, /@media \(max-width: 40rem\) \{\s*\.leaderboard-sharing \.recap-button/s);
});
