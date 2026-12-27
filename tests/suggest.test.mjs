// Tests for the Suggest pill, dialog wording, sending and GitHub fallback.
// Run with: node --test tests/suggest.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const source = readFileSync(new URL('../web/js/suggest.js', import.meta.url), 'utf8');
const css = readFileSync(new URL('../web/css/site.css', import.meta.url), 'utf8');
const cargo = readFileSync(new URL('../Cargo.toml', import.meta.url), 'utf8');
function ruleOf(selector) {
  const start = css.indexOf(`${selector} {`);
  assert.notEqual(start, -1, `missing ${selector}`);
  return css.slice(start, css.indexOf('}', start));
}

class FakeClassList {
  constructor() {
    this.values = new Set();
  }
  add(name) {
    this.values.add(name);
  }
  remove(name) {
    this.values.delete(name);
  }
  contains(name) {
    return this.values.has(name);
  }
}

class FakeElement {
  constructor(tag) {
    this.tagName = tag.toUpperCase();
    this.className = '';
    this.id = '';
    this.textContent = '';
    this.value = '';
    this.hidden = false;
    this.disabled = false;
    this.children = [];
    this.attributes = new Map();
    this.listeners = new Map();
    this.classList = new FakeClassList();
    this.focused = 0;
  }
  append(...nodes) {
    for (const node of nodes) this.children.push(node);
  }
  appendChild(node) {
    this.children.push(node);
    return node;
  }
  setAttribute(name, value) {
    this.attributes.set(name, String(value));
  }
  getAttribute(name) {
    return this.attributes.has(name) ? this.attributes.get(name) : null;
  }
  addEventListener(type, fn) {
    const list = this.listeners.get(type) || [];
    list.push(fn);
    this.listeners.set(type, list);
  }
  focus() {
    this.focused += 1;
  }
  click() {
    for (const fn of this.listeners.get('click') || []) {
      const result = fn({ preventDefault() {}, button: 0 });
      if (result && typeof result.then === 'function') return result;
    }
    return undefined;
  }
  input() {
    for (const fn of this.listeners.get('input') || []) fn({});
  }
  find(predicate, out = []) {
    if (predicate(this)) out.push(this);
    for (const child of this.children) child.find(predicate, out);
    return out;
  }
}

function coreOnly({ pathname = '/dashboard', ua = 'TestBrowser/1.0' } = {}) {
  const sandbox = {
    window: { location: { pathname, search: '?key=secret', hash: '#private' } },
    navigator: { userAgent: ua },
    URLSearchParams,
    setTimeout,
    clearTimeout,
  };
  vm.runInNewContext(source, sandbox, { filename: 'suggest.js' });
  return sandbox.window.GameHoursSuggest;
}

function runUi({ fetchImpl, pathname = '/dashboard', ua = 'TestBrowser/1.0', openResult = {}, otherModals = [], footer = null }) {
  const created = [];
  const documentListeners = new Map();
  const body = new FakeElement('body');
  const opened = [];
  const location = { pathname, search: '?key=secret', hash: '#private', href: `https://gamehours.test${pathname}` };
  const document = {
    body,
    activeElement: null,
    createElement(tag) {
      const node = new FakeElement(tag);
      created.push(node);
      return node;
    },
    getElementById(id) {
      const hit = created.find((node) => node.id === id);
      return hit || null;
    },
    querySelector(selector) {
      if (footer && String(selector).includes('site-footer')) return footer;
      return null;
    },
    querySelectorAll(selector) {
      if (!String(selector).includes('aria-modal')) return [];
      const own = created.filter((node) => node.getAttribute('aria-modal') === 'true');
      return [...otherModals, ...own];
    },
    addEventListener(type, fn) {
      const list = documentListeners.get(type) || [];
      list.push(fn);
      documentListeners.set(type, list);
    },
  };
  const sandbox = {
    document,
    navigator: { userAgent: ua },
    location,
    URLSearchParams,
    setTimeout: (fn) => setTimeout(fn, 6000),
    clearTimeout,
    fetch: fetchImpl,
    window: {
      location,
      open(url, target) {
        opened.push({ url, target });
        return openResult;
      },
    },
  };
  vm.runInNewContext(source, sandbox, { filename: 'suggest.js' });
  const byClass = (name) => created.filter((node) => node.className === name);
  const byText = (name, text) => created.find((node) => node.className === name && node.textContent === text);
  return {
    document,
    body,
    created,
    opened,
    location,
    documentListeners,
    root: byClass('suggest-widget')[0],
    pill: byClass('suggest-pill')[0],
    dialog: byClass('suggest-dialog')[0],
    textarea: byClass('suggest-text')[0],
    help: byClass('suggest-help')[0],
    count: byClass('suggest-count')[0],
    error: byClass('suggest-error')[0],
    toast: byClass('suggest-toast')[0],
    confirm: byClass('suggest-send')[0],
    cancel: byClass('suggest-cancel')[0],
    close: byClass('suggest-close')[0],
    core: sandbox.window.GameHoursSuggest,
  };
}

test('wording and helpers match Herbarium', () => {
  const core = coreOnly();
  assert.equal(core.MAX_CHARS, 2000);
  assert.equal(core.REPO_URL, 'https://github.com/parth-soni-10/Game-Data');
  assert.equal(core.FORM_ID, '1FAIpQLSc8Fl2pMr8MU01_jmqrjvhuI89sBXHnmMJLk-sS00uR9ErTiA');
  assert.equal(core.ENTRY_ID, '1932994291');
  const diagnostics = 'Page /dashboard\nSite 2.21.0\nBrowser TestBrowser/1.0';
  assert.equal(core.message('  Bigger text.  ', diagnostics), `Bigger text.\n\n---\n${diagnostics}`);
  assert.equal(core.message('Hello ', ''), 'Hello');
  const long = 'a'.repeat(2050);
  assert.equal(core.message(long, '').length, 2000);
  assert.equal(
    core.formBody('12345', 'Bigger text.\nThanks & bye'),
    'entry.12345=Bigger+text.%0AThanks+%26+bye',
  );
  assert.equal(core.formUrl('abc123'), 'https://docs.google.com/forms/d/e/abc123/formResponse');
  assert.equal(core.issueTitle('   '), 'Suggestion');
  assert.equal(core.issueTitle('Bigger text\nmore'), 'Suggestion: Bigger text');
  const url = core.issueUrl('Suggestion: Bigger text', 'Bigger text', diagnostics);
  assert.ok(url.startsWith('https://github.com/parth-soni-10/Game-Data/issues/new?title='));
  assert.ok(url.includes('body='));
  assert.ok(url.includes('Site+2.21.0'));
  assert.ok(!url.includes(' '));
  assert.ok(url.includes('Page+%2Fdashboard'));
});

test('diagnostics contain only page path, site version and browser', () => {
  const core = coreOnly({ pathname: '/dashboard', ua: 'Mozilla/5.0 Test' });
  const text = core.diagnostics();
  assert.equal(text, 'Page /dashboard\nSite 2.21.0\nBrowser Mozilla/5.0 Test');
  assert.ok(!text.includes('secret'));
  assert.ok(!text.includes('private'));
  const cargoVersion = cargo.match(/^version\s*=\s*"([^"]+)"/m)[1];
  assert.equal(core.SITE_VERSION, cargoVersion, 'SITE_VERSION must match Cargo.toml');
});

test('sendNote posts the form body to /api/suggest and reads the answer', async () => {
  const core = coreOnly();
  const calls = [];
  const fetchImpl = async (url, init) => {
    calls.push({ url, init });
    return { ok: true, status: 200, json: async () => ({ ok: true }) };
  };
  const result = await core.sendNote(' Bigger text. ', 'Page /dashboard\nSite 2.21.0\nBrowser Test', fetchImpl);
  assert.equal(result.ok, true);
  assert.equal(calls[0].url, '/api/suggest');
  assert.equal(calls[0].init.method, 'POST');
  assert.equal(
    calls[0].init.headers['Content-Type'],
    'application/x-www-form-urlencoded; charset=UTF-8',
  );
  assert.equal(
    calls[0].init.body,
    'entry.1932994291=Bigger+text.%0A%0A---%0APage+%2Fdashboard%0ASite+2.21.0%0ABrowser+Test',
  );
  for (const [status, data, expected] of [
    [401, { ok: false, formClosed: true }, { ok: false, formClosed: true }],
    [403, { ok: false, formClosed: true }, { ok: false, formClosed: true }],
    [502, { ok: false }, { ok: false, formClosed: false }],
  ]) {
    const answer = await core.sendNote('Bigger text.', 'diag', async () => ({
      ok: status === 200,
      status,
      json: async () => data,
    }));
    assert.equal(answer.ok, expected.ok, String(status));
    assert.equal(answer.formClosed, expected.formClosed, String(status));
  }
  const broken = await core.sendNote('Bigger text.', 'diag', async () => {
    throw new Error('offline');
  });
  assert.equal(broken.ok, false);
  assert.equal(broken.formClosed, false);
});

test('pill and dialog build with the Herbarium copy and small accessible markup', () => {
  const ui = runUi({ fetchImpl: async () => ({ ok: true, status: 200, json: async () => ({ ok: true }) }) });
  assert.equal(ui.body.classList.contains('has-suggest'), true);
  assert.equal(ui.pill.textContent, 'Suggest');
  assert.equal(ui.pill.getAttribute('aria-haspopup'), 'dialog');
  assert.equal(ui.pill.getAttribute('aria-controls'), 'suggest-dialog');
  assert.equal(ui.dialog.getAttribute('role'), 'dialog');
  assert.equal(ui.dialog.getAttribute('aria-modal'), 'true');
  assert.equal(ui.dialog.hidden, true);
  assert.equal(ui.textarea.getAttribute('placeholder'), 'What should be better? Plain words are fine.');
  assert.equal(ui.textarea.getAttribute('maxlength'), '2000');
  assert.equal(ui.help.textContent, 'The note also carries the page path, site version and browser. It goes only when you tap Send.');
  assert.equal(ui.confirm.textContent, 'Send');
  assert.equal(ui.toast.textContent, 'Thank you. Your note is on its way.');
  assert.equal(ui.toast.getAttribute('role'), 'status');
  assert.equal(ui.toast.hidden, true);
});

test('short notes get "A few words, please." and are not sent', async () => {
  let called = 0;
  const ui = runUi({
    fetchImpl: async () => {
      called += 1;
      return { ok: true, status: 200, json: async () => ({ ok: true }) };
    },
  });
  ui.pill.click();
  assert.equal(ui.dialog.hidden, false);
  assert.equal(ui.pill.getAttribute('aria-expanded'), 'true');
  ui.textarea.value = '  hi ';
  ui.textarea.input();
  await ui.confirm.click();
  assert.equal(called, 0);
  assert.equal(ui.error.textContent, 'A few words, please.');
  assert.equal(ui.error.hidden, false);
  assert.equal(ui.dialog.hidden, false);
});

test('a good note sends, closes, clears and shows the success message', async () => {
  const calls = [];
  const ui = runUi({
    fetchImpl: async (url, init) => {
      calls.push({ url, init });
      return { ok: true, status: 200, json: async () => ({ ok: true }) };
    },
  });
  ui.pill.click();
  ui.textarea.value = 'Bigger text please';
  ui.textarea.input();
  assert.equal(ui.count.textContent, '18 of 2000');
  assert.equal(ui.count.hidden, false);
  await ui.confirm.click();
  assert.equal(calls.length, 1);
  assert.ok(calls[0].init.body.startsWith('entry.1932994291=Bigger+text+please%0A%0A---%0APage+%2Fdashboard'));
  assert.ok(calls[0].init.body.includes('Site+2.21.0'));
  assert.ok(calls[0].init.body.includes('Browser+TestBrowser%2F1.0'));
  assert.ok(!calls[0].init.body.includes('secret'));
  assert.equal(ui.dialog.hidden, true);
  assert.equal(ui.textarea.value, '');
  assert.equal(ui.count.hidden, true);
  assert.equal(ui.toast.hidden, false);
  assert.equal(ui.toast.textContent, 'Thank you. Your note is on its way.');
  ui.toast.hidden = true;
});

test('401 or 403 closes the form and the next click opens a pre-filled GitHub issue', async () => {
  const ui = runUi({
    fetchImpl: async () => ({ ok: false, status: 403, json: async () => ({ ok: false, formClosed: true }) }),
  });
  ui.pill.click();
  ui.textarea.value = 'Bigger text\nsecond line';
  ui.textarea.input();
  await ui.confirm.click();
  assert.equal(ui.error.textContent, 'The suggestion box is closed. Tap Open GitHub to send the note instead.');
  assert.equal(ui.confirm.textContent, 'Open GitHub');
  assert.equal(ui.help.textContent, 'This page sends the note as a GitHub issue. You need a GitHub account to post it. The note also carries the page path, site version and browser.');
  assert.equal(ui.dialog.hidden, false);
  ui.confirm.click();
  assert.equal(ui.opened.length, 1);
  assert.ok(ui.opened[0].url.startsWith('https://github.com/parth-soni-10/Game-Data/issues/new?title='));
  assert.ok(ui.opened[0].url.includes('Suggestion%3A+Bigger+text'));
  assert.ok(ui.opened[0].url.includes('second+line'));
  assert.ok(ui.opened[0].url.includes('Site+2.21.0'));
  assert.ok(!ui.opened[0].url.includes('secret'));
  assert.equal(ui.dialog.hidden, true);
});

test('a failed send keeps the dialog open with the connection message', async () => {
  const ui = runUi({
    fetchImpl: async () => ({ ok: false, status: 502, json: async () => ({ ok: false }) }),
  });
  ui.pill.click();
  ui.textarea.value = 'Bigger text please';
  await ui.confirm.click();
  assert.equal(ui.error.textContent, 'The note did not go through. Check the connection and try again.');
  assert.equal(ui.confirm.textContent, 'Send');
  assert.equal(ui.dialog.hidden, false);
});

test('the suggestion box does not open on top of another modal dialog', () => {
  const profile = new FakeElement('div');
  profile.id = 'leaderboard-profile';
  profile.setAttribute('role', 'dialog');
  profile.setAttribute('aria-modal', 'true');
  profile.closest = () => null;
  const ui = runUi({
    fetchImpl: async () => ({ ok: true, status: 200, json: async () => ({ ok: true }) }),
    pathname: '/leaderboard',
    otherModals: [profile],
  });
  ui.pill.click();
  assert.equal(ui.dialog.hidden, true, 'the suggestion dialog stays closed while a modal is open');
  assert.equal(ui.pill.getAttribute('aria-expanded'), 'false');

  const hiddenProfile = new FakeElement('div');
  hiddenProfile.setAttribute('role', 'dialog');
  hiddenProfile.setAttribute('aria-modal', 'true');
  hiddenProfile.closest = (selector) => (selector === '[hidden]' ? hiddenProfile : null);
  const second = runUi({
    fetchImpl: async () => ({ ok: true, status: 200, json: async () => ({ ok: true }) }),
    pathname: '/leaderboard',
    otherModals: [hiddenProfile],
  });
  second.pill.click();
  assert.equal(second.dialog.hidden, false, 'a hidden dialog does not block the suggestion box');
});

test('the pill sits in the page flow before the footer so it covers nothing', () => {
  assert.match(css, /\.suggest-widget\s*\{[^}]*position:\s*static/);
  assert.doesNotMatch(ruleOf('.suggest-widget'), /position:\s*fixed/);
  assert.match(ruleOf('.suggest-widget'), /width:\s*min\(100% - 2 \* clamp\(1rem, 4vw, 2\.5rem\), 72rem\)/);
  assert.doesNotMatch(css, /body\.has-suggest\.leaderboard-public > \.suggest-widget/);
  assert.match(css, /\.suggest-dialog__panel\s*\{[^}]*width:\s*min\(100%,\s*28rem\)/);
  assert.match(source, /\.leaderboard-public__footbar/);
  assert.match(source, /footer\.site-footer, footer\.recap-footer/);
  const inserted = [];
  const footer = { parentNode: { insertBefore(node, before) { inserted.push({ node, before }); } } };
  const ui = runUi({ fetchImpl: async () => ({ ok: true, status: 200, json: async () => ({}) }), footer });
  assert.equal(inserted.length, 1, 'the widget is placed before the page footer');
  assert.equal(inserted[0].before, footer);
  assert.equal(inserted[0].node, ui.root);
  const pages = ['index', 'dashboard', 'leaderboard', 'login', 'about', 'help/why-is-my-playtime-wrong', 'contact', 'privacy', 'changelog', '404', 'compare', 'head-to-head', 'roadmap', 'open-source', 'how-detection-works', 'steam-backlog-calculator', 'burn-rate-calculator'];
  for (const page of pages) {
    if (page === 'dashboard') {
      const guard = readFileSync(new URL('../web/js/dashboard-guard.js', import.meta.url), 'utf8');
      assert.match(guard, /\/js\/suggest\.js/, `${page}.html guard`);
      continue;
    }
    const html = readFileSync(new URL(`../web/${page}.html`, import.meta.url), 'utf8');
    assert.match(html, /<script src="\/js\/hashed\/suggest\.[0-9a-f]{12}\.js" defer><\/script>/, `${page}.html`);
  }
});
