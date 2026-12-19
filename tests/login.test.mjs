// Tests for signing in from a QR login link: the login page reads the key from
// the URL, removes it from the address bar and history, and keeps the normal
// form and saved-session paths working.
// Run with: node --test tests/login.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { readFileSync } from 'node:fs';
import vm from 'node:vm';

const source = readFileSync(new URL('../web/js/login.js', import.meta.url), 'utf8');

function element(extra = {}) {
  const attrs = new Map();
  return {
    textContent: '',
    hidden: false,
    value: '',
    readOnly: false,
    disabled: false,
    focused: false,
    listeners: new Map(),
    addEventListener(type, fn) {
      this.listeners.set(type, fn);
    },
    setAttribute(name, value) {
      attrs.set(name, String(value));
    },
    removeAttribute(name) {
      attrs.delete(name);
    },
    hasAttribute(name) {
      return attrs.has(name);
    },
    getAttribute(name) {
      return attrs.has(name) ? attrs.get(name) : null;
    },
    focus() {
      this.focused = true;
    },
    ...extra,
  };
}

function runLogin({ href = 'https://gamehours.pages.dev/login', storedKey = '', status = 200 } = {}) {
  const label = element({ textContent: 'Sign in' });
  const submit = element({ querySelector: () => label });
  const input = element({ type: 'password' });
  const error = element({ hidden: true });
  const statusEl = element();
  const toggle = element({ textContent: 'Show' });
  const form = element();
  const calls = { assign: [], replace: [], replaceState: [], fetch: [], storage: new Map() };
  if (storedKey) calls.storage.set('gamehours.key', storedKey);

  const location = {
    href,
    assign(url) {
      calls.assign.push(url);
    },
    replace(url) {
      calls.replace.push(url);
    },
  };
  const history = {
    state: null,
    replaceState(state, title, url) {
      calls.replaceState.push(url);
      const next = new URL(url, location.href);
      location.href = next.href;
    },
  };
  const document = {
    getElementById(id) {
      return {
        'login-form': form,
        key: input,
        submit,
        'key-error': error,
        'login-status': statusEl,
        'key-toggle': toggle,
      }[id] || null;
    },
  };
  const window = {};
  const localStorage = {
    getItem(key) {
      return calls.storage.has(key) ? calls.storage.get(key) : null;
    },
    setItem(key, value) {
      calls.storage.set(key, String(value));
    },
    removeItem(key) {
      calls.storage.delete(key);
    },
  };
  const sandbox = {
    window,
    document,
    location,
    history,
    localStorage,
    URL,
    URLSearchParams,
    AbortController,
    setTimeout,
    clearTimeout,
    Date,
    Intl,
    console,
    fetch: async (url, init) => {
      calls.fetch.push({ url, init, body: JSON.parse(init.body) });
      return { status, ok: status >= 200 && status < 300 };
    },
  };
  vm.runInNewContext(source, sandbox, { filename: 'login.js' });
  const settle = () => new Promise((resolve) => setTimeout(resolve, 0));
  return { calls, input, error, statusEl, form, label, submit, toggle, location, settle };
}

test('a QR hash link signs in and removes the key from the URL and history', async () => {
  const page = runLogin({
    href: 'https://gamehours.pages.dev/login#key=abcd-efgh-jkmn-pqrs',
  });
  assert.deepEqual(page.calls.replaceState, ['/login']);
  assert.equal(page.location.href, 'https://gamehours.pages.dev/login');
  await page.settle();
  assert.equal(page.calls.fetch.length, 1);
  assert.equal(page.calls.fetch[0].url, '/api/summary');
  assert.equal(page.calls.fetch[0].body.key, 'abcd-efgh-jkmn-pqrs');
  assert.equal(typeof page.calls.fetch[0].body.tzOffset, 'number');
  assert.equal(typeof page.calls.fetch[0].body.timeZone, 'string');
  assert.equal(page.calls.storage.get('gamehours.key'), 'abcd-efgh-jkmn-pqrs');
  assert.deepEqual(page.calls.assign, ['/dashboard']);
  assert.equal(page.input.value, 'abcd-efgh-jkmn-pqrs');
  assert.equal(page.statusEl.textContent, 'Signed in. Opening your dashboard…');
});

test('a query link is cleaned too and keeps other link parts', async () => {
  const page = runLogin({
    href: 'https://gamehours.pages.dev/login?key=Lime%20Otter-42&from=qr#tab=week',
  });
  assert.deepEqual(page.calls.replaceState, ['/login?from=qr#tab=week']);
  assert.equal(page.location.href, 'https://gamehours.pages.dev/login?from=qr#tab=week');
  await page.settle();
  assert.equal(page.calls.fetch[0].body.key, 'Lime Otter-42');
  assert.equal(page.calls.storage.get('gamehours.key'), 'Lime Otter-42');
  assert.deepEqual(page.calls.assign, ['/dashboard']);
});

test('a bad key from a link is reported after the URL is cleaned', async () => {
  const page = runLogin({
    href: 'https://gamehours.pages.dev/login#key=wrong-key',
    status: 401,
  });
  assert.deepEqual(page.calls.replaceState, ['/login']);
  await page.settle();
  assert.equal(page.error.hidden, false);
  assert.match(page.error.textContent, /did not work/);
  assert.deepEqual(page.calls.assign, []);
  assert.equal(page.calls.storage.has('gamehours.key'), false);
});

test('editing the key clears the inline error before the next submit', async () => {
  const page = runLogin({ status: 401 });
  page.input.value = 'wrong-key';
  page.form.listeners.get('submit')({ preventDefault() {} });
  await page.settle();
  assert.equal(page.error.hidden, false);
  assert.equal(page.input.getAttribute('aria-invalid'), 'true');
  page.input.value = 'right-key';
  page.input.listeners.get('input')();
  assert.equal(page.error.hidden, true);
  assert.equal(page.error.textContent, '');
  assert.equal(page.input.getAttribute('aria-invalid'), null);
});

test('a saved session still goes to the dashboard without a link key', () => {
  const page = runLogin({ storedKey: 'saved-key' });
  assert.deepEqual(page.calls.replaceState, []);
  assert.deepEqual(page.calls.replace, ['/dashboard']);
  assert.deepEqual(page.calls.assign, []);
  assert.equal(page.calls.fetch.length, 0);
});

test('the form still signs in with a typed key', async () => {
  const page = runLogin();
  assert.deepEqual(page.calls.replaceState, []);
  assert.deepEqual(page.calls.replace, []);
  assert.equal(page.calls.fetch.length, 0);
  page.input.value = 'typed-key';
  page.form.listeners.get('submit')({ preventDefault() {} });
  await page.settle();
  assert.equal(page.calls.fetch.length, 1);
  assert.equal(page.calls.fetch[0].body.key, 'typed-key');
  assert.equal(typeof page.calls.fetch[0].body.tzOffset, 'number');
  assert.equal(typeof page.calls.fetch[0].body.timeZone, 'string');
  assert.equal(page.calls.storage.get('gamehours.key'), 'typed-key');
  assert.deepEqual(page.calls.assign, ['/dashboard']);
});

test('the key is masked by default and Show/Hide toggles it without losing the value', async () => {
  const page = runLogin();
  assert.equal(page.input.type, 'password');
  assert.equal(page.toggle.textContent, 'Show');
  assert.equal(page.toggle.getAttribute('aria-pressed'), 'false');

  page.input.value = 'typed-key';
  page.toggle.listeners.get('click')();
  assert.equal(page.input.type, 'text');
  assert.equal(page.toggle.textContent, 'Hide');
  assert.equal(page.toggle.getAttribute('aria-pressed'), 'true');
  assert.equal(page.input.value, 'typed-key');

  page.toggle.listeners.get('click')();
  assert.equal(page.input.type, 'password');
  assert.equal(page.toggle.textContent, 'Show');
  assert.equal(page.toggle.getAttribute('aria-pressed'), 'false');
  assert.equal(page.input.value, 'typed-key');
});

test('a pasted key stays masked until Show is pressed and still signs in', async () => {
  const page = runLogin();
  assert.equal(page.input.type, 'password');
  // Pasting writes straight into the input value, as the browser does.
  page.input.value = 'pasted-key';
  assert.equal(page.input.value, 'pasted-key');
  assert.equal(page.input.type, 'password');
  page.form.listeners.get('submit')({ preventDefault() {} });
  await page.settle();
  assert.equal(page.calls.fetch.length, 1);
  assert.equal(page.calls.fetch[0].body.key, 'pasted-key');
  assert.equal(page.calls.storage.get('gamehours.key'), 'pasted-key');
});

test('an empty key asks for the key', async () => {
  const page = runLogin();
  page.input.value = '   ';
  page.form.listeners.get('submit')({ preventDefault() {} });
  await page.settle();
  assert.equal(page.error.textContent, 'Type your key.');
  assert.equal(page.calls.fetch.length, 0);
});
