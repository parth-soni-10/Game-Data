// Regression checks for the removed PWA files that Cloudflare still served
// from cache. The files must stay out of web/, no page may reference them,
// and each URL must answer with a non-cacheable 404 from a Pages Function.
// Run with: node --test tests/stale-assets.test.mjs
import test from 'node:test';
import assert from 'node:assert/strict';
import { existsSync, readFileSync, readdirSync } from 'node:fs';
import { join, relative, sep } from 'node:path';
import { fileURLToPath } from 'node:url';

import { onRequest as manifest } from '../web/functions/manifest.webmanifest.js';
import { onRequest as appleTouchIcon } from '../web/functions/apple-touch-icon.png.js';
import { onRequest as icon192 } from '../web/functions/assets/icon-192.png.js';
import { onRequest as oldPwa } from '../web/functions/js/hashed/pwa.cf02b89af5d4.js.js';
import { onRequest as oldExtras } from '../web/functions/css/hashed/extras.8eb9238ba074.css.js';

const root = fileURLToPath(new URL('..', import.meta.url));
const web = join(root, 'web');

const REMOVED = [
  {
    url: '/manifest.webmanifest',
    file: 'manifest.webmanifest',
    route: 'functions/manifest.webmanifest.js',
    handler: manifest,
  },
  {
    url: '/apple-touch-icon.png',
    file: 'apple-touch-icon.png',
    route: 'functions/apple-touch-icon.png.js',
    handler: appleTouchIcon,
  },
  {
    url: '/assets/icon-192.png',
    file: 'assets/icon-192.png',
    route: 'functions/assets/icon-192.png.js',
    handler: icon192,
  },
  {
    url: '/js/hashed/pwa.cf02b89af5d4.js',
    file: 'js/hashed/pwa.cf02b89af5d4.js',
    route: 'functions/js/hashed/pwa.cf02b89af5d4.js.js',
    handler: oldPwa,
  },
  {
    url: '/css/hashed/extras.8eb9238ba074.css',
    file: 'css/hashed/extras.8eb9238ba074.css',
    route: 'functions/css/hashed/extras.8eb9238ba074.css.js',
    handler: oldExtras,
  },
];

function walk(dir, ext, out = []) {
  for (const entry of readdirSync(dir, { withFileTypes: true }).sort((a, b) => a.name.localeCompare(b.name))) {
    const full = join(dir, entry.name);
    if (entry.isDirectory()) walk(full, ext, out);
    else if (ext.some((suffix) => entry.name.endsWith(suffix))) out.push(full);
  }
  return out;
}

test('the five removed PWA files stay out of web/ while icon-512 stays', () => {
  for (const item of REMOVED) {
    assert.equal(existsSync(join(web, item.file)), false, `web/${item.file} must not come back`);
    assert.equal(existsSync(join(web, item.route)), true, `missing Function route web/${item.route}`);
  }
  assert.equal(existsSync(join(web, 'assets', 'icon-512.png')), true, '/assets/icon-512.png is still used and must stay');
  assert.equal(existsSync(join(web, 'functions', 'assets', 'icon-512.png.js')), false, 'no route may block icon-512');
  assert.equal(existsSync(join(web, 'js', 'pwa.js')), false, 'web/js/pwa.js must not come back');
});

test('no page, stylesheet, or site script references a removed PWA path', () => {
  const references = new RegExp(
    [
      '/manifest\\.webmanifest',
      '/apple-touch-icon\\.png',
      '/assets/icon-192\\.png',
      '/js/hashed/pwa\\.cf02b89af5d4\\.js',
      '/css/hashed/extras\\.8eb9238ba074\\.css',
      'pwa\\.cf02b89af5d4',
      'extras\\.8eb9238ba074',
      'icon-192\\.png',
      'manifest\\.webmanifest',
      'apple-touch-icon',
    ].join('|'),
  );
  const files = walk(web, ['.html', '.css', '.js'])
    .filter((file) => !relative(web, file).split(sep).join('/').startsWith('functions/'));
  assert.ok(files.length >= 44, `expected site pages and assets, found ${files.length}`);
  for (const file of files) {
    const text = readFileSync(file, 'utf8');
    assert.doesNotMatch(text, references, `${relative(web, file).split(sep).join('/')} references a removed PWA file`);
  }
  for (const page of walk(web, ['.html'])) {
    const html = readFileSync(page, 'utf8');
    assert.doesNotMatch(html, /rel=["']manifest["']/i, `${relative(web, page).split(sep).join('/')} links a manifest`);
    assert.doesNotMatch(html, /apple-touch-icon/i, `${relative(web, page).split(sep).join('/')} links an apple touch icon`);
  }
});

test('each removed URL answers GET and HEAD with a non-cacheable text 404', async () => {
  for (const item of REMOVED) {
    for (const method of ['GET', 'HEAD']) {
      const response = item.handler({
        request: new Request(`https://gamehours.pages.dev${item.url}`, { method }),
      });
      assert.equal(response.status, 404, `${method} ${item.url} status`);
      assert.equal(response.headers.get('content-type'), 'text/plain; charset=utf-8', `${method} ${item.url} content-type`);
      assert.equal(
        response.headers.get('cache-control'),
        'no-store, max-age=0, must-revalidate',
        `${method} ${item.url} cache-control`,
      );
      assert.equal(response.headers.get('x-content-type-options'), 'nosniff', `${method} ${item.url} nosniff`);
      if (method === 'HEAD') {
        assert.equal(response.body, null, `HEAD ${item.url} has no body`);
      } else {
        assert.equal(await response.text(), 'Not found\n', `GET ${item.url} body`);
      }
    }
  }
});

test('removed paths use the shared 404 helper and keep the no-store contract', () => {
  for (const item of REMOVED) {
    const source = readFileSync(join(web, item.route), 'utf8');
    assert.match(source, /import \{ removed \} from '.*lib\/removed\.js';/, `${item.route} uses the removed helper`);
    assert.doesNotMatch(source, /location\.|301|302/, `${item.route} does not redirect`);
  }
  const helper = readFileSync(join(web, 'functions', 'lib', 'removed.js'), 'utf8');
  assert.match(helper, /'content-type': 'text\/plain; charset=utf-8'/);
  assert.match(helper, /'cache-control': 'no-store, max-age=0, must-revalidate'/);
  assert.match(helper, /'x-content-type-options': 'nosniff'/);
  assert.match(helper, /request\.method === 'HEAD'/);
});
