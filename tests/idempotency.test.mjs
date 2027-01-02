// Duplicate-write tests: every server write is fired twice at the same moment,
// then retried, against a local HTTP copy of the Pages Functions and a local
// in-memory PostgREST fake. No live key, account or database is used.
// Run with: node --test tests/idempotency.test.mjs
import test, { before, after, beforeEach, afterEach } from 'node:test';
import assert from 'node:assert/strict';
import http from 'node:http';
import crypto from 'node:crypto';
import { copyFileSync, mkdirSync, mkdtempSync, readFileSync, rmSync } from 'node:fs';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { fileURLToPath } from 'node:url';

import { onRequest as uploadApi, resetUploadLimits } from '../web/functions/api/upload.js';
import { onRequest as manualApi, resetManualLimits } from '../web/functions/api/manual-session.js';
import { onRequest as accountApi, resetAccountLimits } from '../web/functions/api/account.js';
import { onRequest as appRuleApi, resetAppRuleLimits } from '../web/functions/api/app-rule.js';
import { onRequest as friendsApi, resetFriendsLimits } from '../web/functions/api/friends.js';
import { onRequest as reviewApi, resetReviewLimits } from '../web/functions/api/review.js';
import { onRequest as socialApi, resetSocialLimits } from '../web/functions/api/social.js';
import { onRequest as downloadsApi, resetDownloadLimits } from '../web/functions/api/downloads.js';
import { FORM_URL, onRequest as suggestApi, resetSuggestLimits } from '../web/functions/api/suggest.js';
import { onRequest as releaseApi, resetReleaseCache } from '../web/functions/api/release.js';
import { ALTERNATIVES_FILE, DATA_FILE, PAGE_FILE, SITEMAP_FILE, alternativeFile, runCli } from '../scripts/compare-refresh.mjs';

const root = fileURLToPath(new URL('..', import.meta.url));
const realFetch = globalThis.fetch.bind(globalThis);

const sha = (value) => crypto.createHash('sha256')
  .update(String(value).normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase(), 'utf8')
  .digest('hex');
const delay = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

// ---------------------------------------------------------------------------
// Local in-memory PostgREST fake, served on a real local HTTP port.
// ---------------------------------------------------------------------------
const UNIQUES = {
  profiles: [['id'], ['key_hash'], ['username_key']],
  devices: [['id']],
  games: [['id'], ['profile_id', 'name']],
  sessions: [['id']],
  session_active: [['session_id']],
  ignored_apps: [['profile_id', 'rule_key'], ['profile_id', 'exe', 'path_pattern']],
  game_details: [['profile_id', 'game_id']],
  profile_layout: [['profile_id']],
  manual_logging: [['profile_id']],
  manual_session_meta: [['session_id'], ['profile_id', 'local_id']],
  presence: [['profile_id']],
  shared_reviews: [['profile_id', 'game_key']],
  profile_privacy: [['profile_id']],
};

let db;
let downloadTotal;
let broadcastCount;
let pgBefore;
let pgAfter;
let formSends;
let formDelayMs;
let alarmSends;
let hookActive = false;

function resetDb() {
  db = {
    profiles: [],
    devices: [],
    games: [],
    sessions: [],
    session_active: [],
    ignored_apps: [],
    game_details: [],
    profile_layout: [],
    manual_logging: [],
    manual_session_meta: [],
    friendships: [],
    presence: [],
    shared_reviews: [],
    profile_privacy: [],
  };
  downloadTotal = 0;
  broadcastCount = 0;
  pgBefore = null;
  pgAfter = null;
}

function seedProfile({ id, key, keyHash, username = null, publicProfile = false, locked = null }) {
  const hash = keyHash || sha(key);
  db.profiles.push({
    id,
    key_hash: hash,
    name: 'Player',
    username,
    username_key: username ? String(username).trim().toLowerCase() : null,
    leaderboard_opt_in: publicProfile,
    username_locked_until: locked,
  });
  return hash;
}

function pairKey(row) {
  return [String(row.requester_id), String(row.addressee_id)].sort().join('|');
}

function uniqueConflict(table, row) {
  const rows = db[table] || [];
  if (table === 'friendships') {
    const key = pairKey(row);
    const existing = rows.find((item) => pairKey(item) === key);
    return existing ? { existing, cols: ['requester_id', 'addressee_id'] } : null;
  }
  for (const cols of UNIQUES[table] || []) {
    if (!cols.every((col) => row[col] !== undefined)) continue;
    const existing = rows.find((item) => cols.every((col) => item[col] !== undefined && String(item[col]) === String(row[col])));
    if (existing) return { existing, cols };
  }
  return null;
}

function prepareRow(table, raw) {
  const row = { ...raw };
  if (['profiles', 'devices', 'games', 'friendships'].includes(table) && !row.id) row.id = crypto.randomUUID();
  if (table === 'profiles') {
    if (row.name === undefined) row.name = 'Player';
    if (row.username === undefined) row.username = null;
    if (row.username_locked_until === undefined) row.username_locked_until = null;
    if (row.leaderboard_opt_in === undefined) row.leaderboard_opt_in = false;
    if ('username' in raw) {
      row.username_key = row.username === null || row.username === '' ? null : String(row.username).trim().toLowerCase();
    } else if (row.username_key === undefined) row.username_key = null;
  }
  if (table === 'friendships') {
    if (!row.status) row.status = 'pending';
    if (!row.created_at) row.created_at = new Date().toISOString();
  }
  if (table === 'sessions') {
    if (!('rating' in row)) row.rating = null;
    if (!('finished' in row)) row.finished = false;
  }
  return row;
}

function parseOr(raw) {
  const inner = String(raw).replace(/^\(/, '').replace(/\)$/, '');
  const parts = [];
  let depth = 0;
  let start = 0;
  for (let i = 0; i < inner.length; i += 1) {
    if (inner[i] === '(') depth += 1;
    else if (inner[i] === ')') depth -= 1;
    else if (inner[i] === ',' && depth === 0) {
      parts.push(inner.slice(start, i));
      start = i + 1;
    }
  }
  parts.push(inner.slice(start));
  const matchers = parts.map((part) => {
    const and = part.match(/^and\(([\s\S]*)\)$/);
    if (and) {
      const innerParts = and[1].split(',');
      return (row) => innerParts.every((piece) => {
        const m = piece.match(/^([a-z_]+)\.eq\.(.+)$/i);
        return m ? String(row[m[1]] ?? '') === m[2].replace(/^"|"$/g, '') : false;
      });
    }
    const m = part.match(/^([a-z_]+)\.eq\.(.+)$/i);
    return m ? (row) => String(row[m[1]] ?? '') === m[2].replace(/^"|"$/g, '') : () => false;
  });
  return (row) => matchers.some((fn) => fn(row));
}

function parseFilters(params) {
  const checks = [];
  for (const [key, value] of params.entries()) {
    if (['select', 'limit', 'order', 'on_conflict', 'offset', 'columns'].includes(key)) continue;
    if (key === 'or') {
      checks.push(parseOr(value));
      continue;
    }
    if (value === 'is.null') {
      checks.push((row) => row[key] === null || row[key] === undefined);
    } else if (value.startsWith('eq.')) {
      const want = value.slice(3);
      checks.push((row) => String(row[key] ?? '') === want);
    } else if (value.startsWith('neq.')) {
      const want = value.slice(4);
      checks.push((row) => String(row[key] ?? '') !== want);
    } else if (value.startsWith('not.in.(') && value.endsWith(')')) {
      const list = value.slice(8, -1).split(',').map((item) => item.replace(/^"|"$/g, ''));
      checks.push((row) => !list.includes(String(row[key] ?? '')));
    } else if (value.startsWith('in.(') && value.endsWith(')')) {
      const list = value.slice(4, -1).split(',').map((item) => item.replace(/^"|"$/g, ''));
      checks.push((row) => list.includes(String(row[key] ?? '')));
    } else {
      throw new Error(`unsupported filter ${key}=${value}`);
    }
  }
  return checks;
}

function projectRow(row, select) {
  if (!select || select === '*') return { ...row };
  const out = {};
  for (const col of select.split(',').map((part) => part.trim())) out[col] = row[col] ?? null;
  return out;
}

function projectRows(rows, params) {
  return rows.map((row) => projectRow(row, params.get('select')));
}

function sendJson(res, status, data) {
  res.writeHead(status, { 'content-type': 'application/json' });
  if (data === undefined) res.end();
  else res.end(JSON.stringify(data));
}

async function handleRest(req, res, body, url) {
  const method = req.method || 'GET';
  const pathname = url.pathname;

  if (pathname === '/realtime/v1/api/broadcast') {
    broadcastCount += 1;
    res.writeHead(202);
    res.end();
    return;
  }

  if (pathname === '/rest/v1/rpc/bump_download') {
    downloadTotal += 1;
    sendJson(res, 200, downloadTotal);
    return;
  }
  if (pathname === '/rest/v1/rpc/download_total') {
    sendJson(res, 200, downloadTotal);
    return;
  }

  if (!pathname.startsWith('/rest/v1/')) {
    sendJson(res, 404, { message: 'not rest' });
    return;
  }
  const table = pathname.slice('/rest/v1/'.length);
  const params = url.searchParams;
  const rows = db[table];
  if (!rows) {
    sendJson(res, 404, { message: `missing table ${table}` });
    return;
  }
  const info = { method, table, params, body, url };
  const filters = parseFilters(params);
  const matching = (row) => filters.every((check) => check(row));
  const prefer = String(req.headers.prefer || '');
  const wantRows = prefer.includes('return=representation');
  const ignore = prefer.includes('resolution=ignore-duplicates');
  const merge = prefer.includes('resolution=merge-duplicates');
  const conflictCols = (params.get('on_conflict') || '').split(',').map((c) => c.trim()).filter(Boolean);

  if (method === 'GET') {
    let out = rows.filter(matching);
    const order = params.get('order');
    if (order) {
      const [col, dir] = order.split('.');
      out = [...out].sort((a, b) => String(a[col] ?? '').localeCompare(String(b[col] ?? '')) * (dir === 'desc' ? -1 : 1));
    }
    out = projectRows(out, params);
    const range = req.headers.range;
    if (range) {
      const [from, to] = String(range).split('-').map(Number);
      out = out.slice(from, to + 1);
    } else {
      const limit = Number(params.get('limit'));
      if (Number.isFinite(limit) && limit > 0) out = out.slice(0, limit);
    }
    sendJson(res, 200, out);
    pgAfter?.({ ...info }, { matched: out.length });
    return;
  }

  if (method === 'POST') {
    const incoming = Array.isArray(body) ? body : [body];
    const affected = [];
    for (const raw of incoming) {
      const row = prepareRow(table, raw || {});
      const conflict = uniqueConflict(table, row);
      if (conflict) {
        const target = conflictCols.length > 0 && conflictCols.every((col) => String(conflict.existing[col]) === String(row[col]));
        if (!target) {
          sendJson(res, 409, { code: '23505', message: `duplicate ${table}` });
          return;
        }
        if (ignore) continue;
        if (merge) {
          for (const [col, value] of Object.entries(row)) {
            if (col === 'id' && !conflictCols.includes('id') && conflict.existing.id !== row.id) continue;
            conflict.existing[col] = value;
          }
          affected.push(conflict.existing);
          continue;
        }
        sendJson(res, 409, { code: '23505', message: `duplicate ${table}` });
        return;
      }
      rows.push(row);
      affected.push(row);
    }
    if (wantRows) sendJson(res, 201, projectRows(affected, params));
    else {
      res.writeHead(201, { 'content-type': 'application/json' });
      res.end();
    }
    pgAfter?.({ ...info }, { matched: affected.length });
    return;
  }

  if (method === 'PATCH') {
    const matches = rows.filter(matching);
    const updated = [];
    for (const row of matches) {
      const next = { ...row, ...(body || {}) };
      if (table === 'profiles' && body && 'username' in body) {
        next.username_key = body.username === null || body.username === '' ? null : String(body.username).trim().toLowerCase();
      }
      if (table === 'profiles') {
        if (next.username_key != null && rows.some((other) => other !== row && other.username_key === next.username_key)) {
          sendJson(res, 409, { code: '23505', message: 'duplicate username' });
          return;
        }
        if (next.key_hash != null && rows.some((other) => other !== row && other.key_hash === next.key_hash)) {
          sendJson(res, 409, { code: '23505', message: 'duplicate key' });
          return;
        }
      }
      Object.assign(row, next);
      updated.push(row);
    }
    if (wantRows) sendJson(res, 200, projectRows(updated, params));
    else {
      res.writeHead(204, { 'content-type': 'application/json' });
      res.end();
    }
    pgAfter?.({ ...info }, { matched: updated.length });
    return;
  }

  if (method === 'DELETE') {
    const matches = rows.filter(matching);
    for (const row of matches) {
      const index = rows.indexOf(row);
      if (index >= 0) rows.splice(index, 1);
    }
    if (wantRows) sendJson(res, 200, projectRows(matches, params));
    else {
      res.writeHead(204, { 'content-type': 'application/json' });
      res.end();
    }
    pgAfter?.({ ...info }, { matched: matches.length });
    return;
  }

  sendJson(res, 405, { message: 'method' });
}

const pgServer = http.createServer(async (req, res) => {
  const url = new URL(req.url || '/', 'http://127.0.0.1');
  const chunks = [];
  for await (const chunk of req) chunks.push(chunk);
  let body = null;
  if (chunks.length > 0) {
    try { body = JSON.parse(Buffer.concat(chunks).toString('utf8')); } catch (_) { body = null; }
  }
  if (req.headers.apikey !== ENV.SUPABASE_SERVICE_KEY && url.pathname !== '/realtime/v1/api/broadcast') {
    sendJson(res, 401, { message: 'bad key' });
    return;
  }
  const info = { method: req.method || 'GET', table: url.pathname.startsWith('/rest/v1/') ? url.pathname.slice('/rest/v1/'.length) : '', params: url.searchParams, body, url };
  try {
    if (pgBefore) await pgBefore(info);
    // Rebuild the body and url because a hook can delay this request.
    await handleRest(req, res, body, url);
  } catch (error) {
    if (!res.headersSent) sendJson(res, 500, { message: String(error && error.message || error) });
  }
});
let siteServer;
let extServer;
let SITE_BASE = '';
let ENV = {};

// ---------------------------------------------------------------------------
// External fetch: intercept Google Form and offline release sources; local
// HTTP calls go through the real fetch to the local Functions and PostgREST.
// ---------------------------------------------------------------------------
const testFetch = async (input, init) => {
  const url = typeof input === 'string' ? input : input.url;
  if (url.startsWith(FORM_URL)) {
    formSends += 1;
    if (formDelayMs > 0) await delay(formDelayMs);
    return new Response('recorded', { status: 200 });
  }
  if (url.startsWith('https://github.com/') || url.startsWith('https://ungh.cc/')) {
    throw new Error('offline source');
  }
  return realFetch(input, init);
};

before(async () => {
  globalThis.fetch = testFetch;
  await new Promise((resolve) => pgServer.listen(0, '127.0.0.1', resolve));
  const pgBase = `http://127.0.0.1:${pgServer.address().port}`;
  extServer = http.createServer(async (req, res) => {
    for await (const _ of req) { /* drain */ }
    if (req.url === '/webhook' && req.method === 'POST') alarmSends += 1;
    res.writeHead(200, { 'content-type': 'text/plain' });
    res.end('ok');
  });
  await new Promise((resolve) => extServer.listen(0, '127.0.0.1', resolve));
  const extBase = `http://127.0.0.1:${extServer.address().port}`;
  ENV = {
    SUPABASE_URL: pgBase,
    SUPABASE_SERVICE_KEY: 'test-key',
    RELEASE_ALARM_WEBHOOK: `${extBase}/webhook`,
  };
  const routes = {
    '/api/upload': uploadApi,
    '/api/manual-session': manualApi,
    '/api/account': accountApi,
    '/api/app-rule': appRuleApi,
    '/api/friends': friendsApi,
    '/api/review': reviewApi,
    '/api/social': socialApi,
    '/api/downloads': downloadsApi,
    '/api/suggest': suggestApi,
    '/api/release': releaseApi,
  };
  siteServer = http.createServer(async (req, res) => {
    const url = new URL(req.url || '/', 'http://127.0.0.1');
    const handler = routes[url.pathname];
    if (!handler) {
      res.writeHead(404, { 'content-type': 'text/plain' });
      res.end('Not found');
      return;
    }
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const headers = new Headers();
    for (const [key, value] of Object.entries(req.headers)) {
      if (value !== undefined) headers.set(key, Array.isArray(value) ? value.join(', ') : value);
    }
    const body = chunks.length > 0 ? Buffer.concat(chunks) : undefined;
    const requestUrl = new URL(req.url || '/', SITE_BASE);
    const request = new Request(requestUrl, {
      method: req.method || 'GET',
      headers,
      body: req.method === 'GET' || req.method === 'HEAD' ? undefined : body,
    });
    try {
      const response = await handler({ request, env: ENV });
      const outHeaders = {};
      response.headers.forEach((value, key) => { outHeaders[key] = value; });
      const outBody = Buffer.from(await response.arrayBuffer());
      res.writeHead(response.status, outHeaders);
      res.end(outBody);
    } catch (error) {
      res.writeHead(500, { 'content-type': 'text/plain' });
      res.end(String(error && error.message || error));
    }
  });
  await new Promise((resolve) => siteServer.listen(0, '127.0.0.1', resolve));
  SITE_BASE = `http://127.0.0.1:${siteServer.address().port}`;
});

after(async () => {
  globalThis.fetch = realFetch;
  await new Promise((resolve) => siteServer.close(resolve));
  await new Promise((resolve) => pgServer.close(resolve));
  await new Promise((resolve) => extServer.close(resolve));
});

beforeEach(() => {
  resetDb();
  formSends = 0;
  formDelayMs = 0;
  alarmSends = 0;
  resetUploadLimits();
  resetManualLimits();
  resetAccountLimits();
  resetAppRuleLimits();
  resetFriendsLimits();
  resetReviewLimits();
  resetSocialLimits();
  resetDownloadLimits();
  resetSuggestLimits();
  resetReleaseCache();
});

afterEach(() => {
  hookActive = false;
});

// ---------------------------------------------------------------------------
// Request and barrier helpers.
// ---------------------------------------------------------------------------
async function api(path, body, { method = 'POST', headers = {}, rawBody } = {}) {
  const payload = rawBody !== undefined ? rawBody : (body === undefined ? undefined : JSON.stringify(body));
  const response = await fetch(`${SITE_BASE}${path}`, {
    method,
    headers: { ...(method === 'GET' ? {} : { 'content-type': 'application/json' }), ...headers },
    body: method === 'GET' ? undefined : payload,
  });
  const text = await response.text();
  let data = null;
  try { data = text ? JSON.parse(text) : null; } catch (_) { data = null; }
  return { status: response.status, body: data, headers: response.headers };
}

function barrier(predicate, count) {
  let arrived = 0;
  let release;
  const gate = new Promise((resolve, reject) => {
    release = resolve;
    setTimeout(() => reject(new Error('barrier timeout')), 2000);
  });
  return {
    async before(info) {
      if (!predicate(info)) return;
      arrived += 1;
      if (arrived >= count) release();
      await gate;
    },
    arrived: () => arrived,
  };
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------
test('the same key upload fired twice at once makes one profile, device, game and session', async () => {
  const keyHash = sha('upload-key-1');
  const deviceId = 'aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaaa';
  const body = {
    keyHash,
    device: { id: deviceId, name: 'Laptop' },
    games: [{ name: 'Hades II', source: 'Steam', exe: 'hades2.exe' }],
    sessions: [{
      id: 'local-session-1',
      game: 'Hades II',
      source: 'Steam',
      startedAt: '2026-12-28T10:00:00.000Z',
      endedAt: '2026-12-28T11:00:00.000Z',
      seconds: 3600,
      activeSeconds: 3000,
      rating: 5,
      finished: true,
    }],
  };
  const profileReads = barrier((info) => info.method === 'GET' && info.table === 'profiles' && (info.params.get('key_hash') || '').startsWith('eq.'), 2);
  const deviceReads = barrier((info) => info.method === 'GET' && info.table === 'devices' && (info.params.get('id') || '').startsWith('eq.'), 2);
  pgBefore = async (info) => {
    await profileReads.before(info);
    await deviceReads.before(info);
  };
  const [first, second] = await Promise.all([api('/api/upload', body), api('/api/upload', body)]);
  assert.equal(first.status, 200, JSON.stringify(first.body));
  assert.equal(second.status, 200, JSON.stringify(second.body));
  assert.equal(db.profiles.length, 1, 'one profile');
  assert.equal(db.devices.length, 1, 'one device row');
  assert.equal(db.devices[0].id, deviceId);
  assert.equal(db.games.length, 1, 'one game row');
  assert.equal(db.sessions.length, 1, 'one session row');
  assert.equal(db.session_active.length, 1, 'one active-time row');
  assert.equal(db.sessions[0].seconds, 3600);
  assert.equal(db.sessions[0].rating, 5);
  assert.equal(db.sessions[0].finished, true);

  const retry = await api('/api/upload', body);
  assert.equal(retry.status, 200, JSON.stringify(retry.body));
  assert.equal(db.profiles.length, 1);
  assert.equal(db.devices.length, 1);
  assert.equal(db.games.length, 1);
  assert.equal(db.sessions.length, 1);
  assert.equal(db.session_active.length, 1);
});

test('manual session enable, add, update and delete at the same moment keep one row', async () => {
  const key = 'manual-key-1';
  seedProfile({ id: 'p1', key });
  const [on1, on2] = await Promise.all([
    api('/api/manual-session', { key, action: 'set_enabled', enabled: true }),
    api('/api/manual-session', { key, action: 'set_enabled', enabled: true }),
  ]);
  assert.equal(on1.status, 200);
  assert.equal(on2.status, 200);
  assert.equal(db.manual_logging.length, 1);

  const session = {
    game: 'Hades II',
    startedAt: '2026-12-27T10:00:00.000Z',
    endedAt: '2026-12-27T11:00:00.000Z',
  };
  const [add1, add2] = await Promise.all([
    api('/api/manual-session', { key, action: 'add', session }),
    api('/api/manual-session', { key, action: 'add', session }),
  ]);
  assert.equal(add1.status, 200, JSON.stringify(add1.body));
  assert.equal(add2.status, 200, JSON.stringify(add2.body));
  assert.equal(add1.body.session.id, add2.body.session.id, 'same local id for the same form content');
  assert.equal(db.sessions.length, 1, 'one manual session row');
  assert.equal(db.manual_session_meta.length, 1, 'one manual meta row');
  assert.equal(db.games.length, 1);
  assert.equal(db.devices.length, 1);
  const id = add1.body.session.id;

  const addRetry = await api('/api/manual-session', { key, action: 'add', session });
  assert.equal(addRetry.status, 200);
  assert.equal(addRetry.body.session.id, id);
  assert.equal(db.sessions.length, 1);
  assert.equal(db.manual_session_meta.length, 1);

  // Two different updates with the same old revision: one wins, one gets 409,
  // and the stored row must match the winning answer.
  let metaReads = 0;
  let releaseReads;
  const readsGate = new Promise((resolve) => { releaseReads = resolve; });
  let releaseMetaDone;
  const metaDone = new Promise((resolve, reject) => {
    releaseMetaDone = resolve;
    setTimeout(() => reject(new Error('meta timeout')), 2000);
  });
  let metaSucceeded = false;
  let sessionPatches = 0;
  pgBefore = async (info) => {
    if (info.method === 'GET' && info.table === 'manual_session_meta' && (info.params.get('local_id') || '').startsWith('eq.')) {
      metaReads += 1;
      if (metaReads >= 2) releaseReads();
      await readsGate;
    }
    if (info.method === 'PATCH' && info.table === 'sessions') {
      sessionPatches += 1;
      if (sessionPatches === 2 && !metaSucceeded) await metaDone;
    }
  };
  pgAfter = (info, outcome) => {
    if (info.method === 'PATCH' && info.table === 'manual_session_meta' && outcome.matched > 0 && info.body && info.body.revision === 2) {
      metaSucceeded = true;
      releaseMetaDone();
    }
  };
  const updateA = { game: 'Hades II', startedAt: '2026-12-27T10:00:00.000Z', endedAt: '2026-12-27T11:30:00.000Z' };
  const updateB = { game: 'Celeste', startedAt: '2026-12-27T08:00:00.000Z', endedAt: '2026-12-27T09:00:00.000Z' };
  const [u1, u2] = await Promise.all([
    api('/api/manual-session', { key, action: 'update', id, expectedRevision: 1, session: updateA }),
    api('/api/manual-session', { key, action: 'update', id, expectedRevision: 1, session: updateB }),
  ]);
  const statuses = [u1.status, u2.status].sort((a, b) => a - b);
  assert.deepEqual(statuses, [200, 409], 'one update wins and one conflicts');
  const winner = u1.status === 200 ? u1 : u2;
  const storedGame = db.games.find((g) => g.id === db.sessions[0].game_id);
  assert.equal(storedGame.name, winner.body.session.game, 'stored game matches the winning update');
  assert.equal(db.sessions[0].seconds, winner.body.session.seconds, 'stored seconds match the winning update');
  assert.equal(db.sessions.length, 1);
  assert.equal(db.manual_session_meta[0].revision, 2);
  assert.equal(db.games.length, 1, 'the losing update did not add its game');

  pgBefore = null;
  pgAfter = null;
  const delReads = barrier((info) => info.method === 'GET' && info.table === 'manual_session_meta' && (info.params.get('local_id') || '').startsWith('eq.'), 2);
  pgBefore = async (info) => { await delReads.before(info); };
  const [d1, d2] = await Promise.all([
    api('/api/manual-session', { key, action: 'delete', id, expectedRevision: 2 }),
    api('/api/manual-session', { key, action: 'delete', id, expectedRevision: 2 }),
  ]);
  assert.equal(d1.status, 200);
  assert.equal(d2.status, 200);
  assert.equal(db.sessions.length, 0);
  assert.equal(db.manual_session_meta.length, 0);
});

test('key rotation and username writes fired twice at once stay idempotent and keep the lock', async () => {
  const oldKey = 'rotate-old-key';
  const newKey = 'rotate-new-key';
  const newHash = sha(newKey);
  seedProfile({ id: 'rot-1', key: oldKey });
  const oldReads = barrier((info) => info.method === 'GET' && info.table === 'profiles' && info.params.get('key_hash') === `eq.${sha(oldKey)}`, 2);
  pgBefore = async (info) => { await oldReads.before(info); };
  const rotateBody = { key: oldKey, action: 'rotate', newKeyHash: newHash };
  const [r1, r2] = await Promise.all([api('/api/account', rotateBody), api('/api/account', rotateBody)]);
  assert.equal(r1.status, 200, JSON.stringify(r1.body));
  assert.equal(r2.status, 200, JSON.stringify(r2.body));
  assert.equal(db.profiles.length, 1);
  assert.equal(db.profiles[0].key_hash, newHash);
  assert.equal((await api('/api/account', { key: oldKey, action: 'get' })).status, 401);
  assert.equal((await api('/api/account', { key: newKey, action: 'get' })).status, 200);

  // Two different username changes at once: one wins, the other gets the lock.
  const userKey = 'username-key';
  seedProfile({ id: 'name-1', key: userKey });
  const userReads = barrier((info) => info.method === 'GET' && info.table === 'profiles' && info.params.get('key_hash') === `eq.${sha(userKey)}`, 2);
  pgBefore = async (info) => { await userReads.before(info); };
  const [n1, n2] = await Promise.all([
    api('/api/account', { key: userKey, action: 'username', username: 'Alice_One' }),
    api('/api/account', { key: userKey, action: 'username', username: 'Bob_Two' }),
  ]);
  assert.deepEqual([n1.status, n2.status].sort((a, b) => a - b), [200, 423], 'only one username change wins');
  const winner = n1.status === 200 ? n1 : n2;
  const row = db.profiles.find((p) => p.id === 'name-1');
  assert.equal(row.username, winner.body.account.username);
  assert.ok(Date.parse(row.username_locked_until) > Date.now(), 'the winner set the 15-day lock');
  assert.equal(db.profiles.filter((p) => p.id === 'name-1').length, 1);

  // The same username twice at once is one saved account and both answer ok.
  const sameKey = 'same-name-key';
  seedProfile({ id: 'name-2', key: sameKey });
  const sameReads = barrier((info) => info.method === 'GET' && info.table === 'profiles' && info.params.get('key_hash') === `eq.${sha(sameKey)}`, 2);
  pgBefore = async (info) => { await sameReads.before(info); };
  const sameBody = { key: sameKey, action: 'username', username: 'Same_Name' };
  const [s1, s2] = await Promise.all([api('/api/account', sameBody), api('/api/account', sameBody)]);
  assert.equal(s1.status, 200, JSON.stringify(s1.body));
  assert.equal(s2.status, 200, JSON.stringify(s2.body));
  assert.equal(db.profiles.find((p) => p.id === 'name-2').username, 'Same_Name');
  assert.equal(db.profiles.filter((p) => p.id === 'name-2').length, 1);

  // Leaderboard opt-in twice at once, then account delete twice at once.
  const optKey = 'optin-key';
  seedProfile({ id: 'opt-1', key: optKey });
  const [o1, o2] = await Promise.all([
    api('/api/account', { key: optKey, action: 'leaderboard', leaderboardOptIn: true }),
    api('/api/account', { key: optKey, action: 'leaderboard', leaderboardOptIn: true }),
  ]);
  assert.equal(o1.status, 200);
  assert.equal(o2.status, 200);
  assert.equal(db.profiles.filter((p) => p.id === 'opt-1').length, 1);
  assert.equal(db.profiles.find((p) => p.id === 'opt-1').leaderboard_opt_in, true);
});

test('account delete twice at once clears the play data once and keeps one profile row', async () => {
  const key = 'delete-key';
  const hash = seedProfile({ id: 'del-1', key, username: 'Del_User', publicProfile: true, locked: new Date(Date.now() + 86400000).toISOString() });
  db.games.push({ id: 'g-del', profile_id: 'del-1', name: 'Hades II' });
  db.sessions.push({ id: 's-del', profile_id: 'del-1', game_id: 'g-del', seconds: 60 });
  db.devices.push({ id: 'd-del', profile_id: 'del-1', name: 'Laptop' });
  db.ignored_apps.push({ profile_id: 'del-1', rule_key: 'name:vlc', exe: '', path_pattern: '', name: 'VLC', deleted: false, updated: 1 });
  db.presence.push({ profile_id: 'del-1', game: 'Hades II', started_at: new Date().toISOString() });
  db.shared_reviews.push({ profile_id: 'del-1', game_key: 'hades ii', game_name: 'Hades II', half_stars: 8, verdict: '', notes: '', spoiler: false });
  db.friendships.push({ id: crypto.randomUUID(), requester_id: 'del-1', addressee_id: 'other-1', status: 'accepted' });
  const body = { key, action: 'delete' };
  const [d1, d2] = await Promise.all([api('/api/account', body), api('/api/account', body)]);
  assert.equal(d1.status, 200, JSON.stringify(d1.body));
  assert.equal(d2.status, 200, JSON.stringify(d2.body));
  assert.equal(db.profiles.length, 1);
  assert.equal(db.profiles[0].key_hash, hash);
  assert.equal(db.profiles[0].username, null);
  assert.equal(db.profiles[0].leaderboard_opt_in, false);
  assert.equal(db.games.length, 0);
  assert.equal(db.sessions.length, 0);
  assert.equal(db.devices.length, 0);
  assert.equal(db.ignored_apps.length, 0);
  assert.equal(db.presence.length, 0);
  assert.equal(db.shared_reviews.length, 0);
  assert.equal(db.friendships.length, 0);
});

test('app-rule ignore, undo and delete twice at once keep one rule and clear once', async () => {
  const key = 'rule-key-1';
  seedProfile({ id: 'rule-1', key });
  db.games.push({ id: 'g-rule', profile_id: 'rule-1', name: 'Notepad', source: 'Apps', exe: 'notepad.exe', path_pattern: 'c:\\notepad.exe' });
  db.sessions.push({ id: 's-rule', profile_id: 'rule-1', game_id: 'g-rule', seconds: 30 });
  const ignoreBody = { key, action: 'ignore', name: 'Notepad', exe: 'notepad.exe', pathPattern: 'c:\\notepad.exe' };
  const [i1, i2] = await Promise.all([api('/api/app-rule', ignoreBody), api('/api/app-rule', ignoreBody)]);
  assert.equal(i1.status, 200, JSON.stringify(i1.body));
  assert.equal(i2.status, 200, JSON.stringify(i2.body));
  assert.equal(db.ignored_apps.length, 1);
  assert.equal(db.ignored_apps[0].deleted, false);
  assert.equal((await api('/api/app-rule', ignoreBody)).status, 200);
  assert.equal(db.ignored_apps.length, 1);

  const undoBody = { key, action: 'undo', name: 'Notepad', exe: 'notepad.exe', pathPattern: 'c:\\notepad.exe' };
  const [u1, u2] = await Promise.all([api('/api/app-rule', undoBody), api('/api/app-rule', undoBody)]);
  assert.equal(u1.status, 200);
  assert.equal(u2.status, 200);
  assert.equal(db.ignored_apps.length, 1);
  assert.equal(db.ignored_apps[0].deleted, true);

  const deleteBody = { key, action: 'delete', name: 'Notepad' };
  const [d1, d2] = await Promise.all([api('/api/app-rule', deleteBody), api('/api/app-rule', deleteBody)]);
  assert.equal(d1.status, 200, JSON.stringify(d1.body));
  assert.equal(d2.status, 200, JSON.stringify(d2.body));
  assert.equal(db.games.length, 0);
  assert.equal(db.sessions.length, 0);
  assert.equal(db.ignored_apps.length, 0);
});

test('friends add, accept, presence and remove twice at once keep one row and send once', async () => {
  const keyA = 'friend-key-a';
  const keyB = 'friend-key-b';
  seedProfile({ id: '11111111-1111-4111-8111-111111111111', key: keyA, username: 'Alice_1', publicProfile: true });
  seedProfile({ id: '22222222-2222-4222-8222-222222222222', key: keyB, username: 'Bob_2', publicProfile: true });
  const addBody = { key: keyA, action: 'add', username: 'Bob_2' };
  const [a1, a2] = await Promise.all([api('/api/friends', addBody), api('/api/friends', addBody)]);
  assert.deepEqual([a1.status, a2.status].sort((a, b) => a - b), [200, 409], 'one request made, one duplicate refused');
  assert.equal(db.friendships.length, 1);
  assert.equal(db.friendships[0].status, 'pending');
  assert.equal(broadcastCount, 1, 'one realtime event for the new request');

  const acceptBody = { key: keyB, action: 'accept', id: '11111111-1111-4111-8111-111111111111' };
  const [c1, c2] = await Promise.all([api('/api/friends', acceptBody), api('/api/friends', acceptBody)]);
  assert.equal(c1.status, 200, JSON.stringify(c1.body));
  assert.equal(c2.status, 200, JSON.stringify(c2.body));
  assert.equal(db.friendships.length, 1);
  assert.equal(db.friendships[0].status, 'accepted');
  assert.equal(broadcastCount, 2, 'one realtime event for the accepted row, not two');
  const acceptRetry = await api('/api/friends', acceptBody);
  assert.equal(acceptRetry.status, 200, 'accept retry is idempotent');
  assert.equal(broadcastCount, 2, 'accept retry sends no extra event');

  const presenceBody = { key: keyA, action: 'presence', game: 'Hades II' };
  const [p1, p2] = await Promise.all([api('/api/friends', presenceBody), api('/api/friends', presenceBody)]);
  assert.equal(p1.status, 200);
  assert.equal(p2.status, 200);
  assert.equal(db.presence.length, 1);
  assert.equal(db.presence[0].game, 'Hades II');
  const startedAt = db.presence[0].started_at;
  const presenceRetry = await api('/api/friends', presenceBody);
  assert.equal(presenceRetry.status, 200);
  assert.equal(db.presence.length, 1);
  assert.equal(db.presence[0].started_at, startedAt);

  const removeBody = { key: keyA, action: 'remove', id: '22222222-2222-4222-8222-222222222222' };
  const [r1, r2] = await Promise.all([api('/api/friends', removeBody), api('/api/friends', removeBody)]);
  assert.equal(r1.status, 200);
  assert.equal(r2.status, 200);
  assert.equal(db.friendships.length, 0);
});

test('review save and delete twice at once keep one review and clear once', async () => {
  const key = 'review-key-1';
  seedProfile({ id: 'rev-1', key });
  const review = { game: 'Hades II', halfStars: 8, verdict: 'Great bosses', notes: 'Finish the epilogue', spoiler: false };
  const saveBody = { key, action: 'save', review };
  const [s1, s2] = await Promise.all([api('/api/review', saveBody), api('/api/review', saveBody)]);
  assert.equal(s1.status, 200, JSON.stringify(s1.body));
  assert.equal(s2.status, 200, JSON.stringify(s2.body));
  assert.equal(db.shared_reviews.length, 1);
  assert.equal(db.shared_reviews[0].half_stars, 8);
  assert.equal((await api('/api/review', saveBody)).status, 200);
  assert.equal(db.shared_reviews.length, 1);

  const deleteBody = { key, action: 'delete', game: 'Hades II' };
  const [d1, d2] = await Promise.all([api('/api/review', deleteBody), api('/api/review', deleteBody)]);
  assert.equal(d1.status, 200);
  assert.equal(d2.status, 200);
  assert.equal(db.shared_reviews.length, 0);
});

test('privacy settings saved twice at once keep one row', async () => {
  const key = 'privacy-key-1';
  seedProfile({ id: 'priv-1', key });
  const privacy = { hours: false, library: true, wrapped: false, achievements: true };
  const body = { key, action: 'privacy_set', privacy };
  const [p1, p2] = await Promise.all([api('/api/social', body), api('/api/social', body)]);
  assert.equal(p1.status, 200, JSON.stringify(p1.body));
  assert.equal(p2.status, 200, JSON.stringify(p2.body));
  assert.equal(db.profile_privacy.length, 1);
  assert.equal(db.profile_privacy[0].profile_id, 'priv-1');
  assert.equal(db.profile_privacy[0].show_hours, false);
  assert.equal(db.profile_privacy[0].show_wrapped, false);
  assert.equal((await api('/api/social', body)).status, 200);
  assert.equal(db.profile_privacy.length, 1);
});

test('download POST twice at once counts one and a retry counts no extra', async () => {
  const headers = { 'cf-connecting-ip': '198.51.100.20' };
  const [d1, d2] = await Promise.all([
    api('/api/downloads', undefined, { method: 'POST', headers }),
    api('/api/downloads', undefined, { method: 'POST', headers }),
  ]);
  assert.equal(d1.status, 200, JSON.stringify(d1.body));
  assert.equal(d2.status, 200, JSON.stringify(d2.body));
  assert.equal(d1.body.downloads, 1);
  assert.equal(d2.body.downloads, 1);
  assert.equal(downloadTotal, 1, 'one stored count for two identical requests');
  const retry = await api('/api/downloads', undefined, { method: 'POST', headers });
  assert.equal(retry.status, 200);
  assert.equal(retry.body.downloads, 1);
  assert.equal(downloadTotal, 1, 'retry adds no extra count');
  const other = await api('/api/downloads', undefined, { method: 'POST', headers: { 'cf-connecting-ip': '198.51.100.21' } });
  assert.equal(other.status, 200);
  assert.equal(other.body.downloads, 2);
  assert.equal(downloadTotal, 2, 'another client still counts');
});

test('suggest POST twice at once and its retry send one form response', async () => {
  formDelayMs = 40;
  const formBody = 'entry.1932994291=Bigger+text.';
  const headers = { 'content-type': 'application/x-www-form-urlencoded; charset=UTF-8', 'cf-connecting-ip': '203.0.113.30' };
  const [s1, s2] = await Promise.all([
    api('/api/suggest', undefined, { headers, rawBody: formBody }),
    api('/api/suggest', undefined, { headers, rawBody: formBody }),
  ]);
  assert.equal(s1.status, 200, JSON.stringify(s1.body));
  assert.equal(s2.status, 200, JSON.stringify(s2.body));
  assert.deepEqual(s1.body, { ok: true });
  assert.deepEqual(s2.body, { ok: true });
  assert.equal(formSends, 1, 'one upstream form send for two identical requests');
  const retry = await api('/api/suggest', undefined, { headers, rawBody: formBody });
  assert.equal(retry.status, 200);
  assert.equal(formSends, 1, 'retry sends no second form response');
  const different = await api('/api/suggest', undefined, { headers, rawBody: 'entry.1932994291=Other+note.' });
  assert.equal(different.status, 200);
  assert.equal(formSends, 2, 'a different note still sends');
});

test('release alarm webhook sends once for two failing calls and is replay-safe during cooldown', async () => {
  const [a, b] = await Promise.all([
    api('/api/release', undefined, { method: 'GET' }),
    api('/api/release', undefined, { method: 'GET' }),
  ]);
  assert.equal(a.status, 502);
  assert.equal(b.status, 502);
  assert.equal(a.headers.get('x-release-alarm'), 'sent');
  assert.equal(b.headers.get('x-release-alarm'), 'sent');
  assert.equal(alarmSends, 1, 'one alarm webhook send');
  const replay = await api('/api/release', undefined, { method: 'GET' });
  assert.equal(replay.status, 502);
  assert.equal(replay.headers.get('x-release-alarm'), 'sent');
  assert.equal(alarmSends, 1, 'replay during cooldown sends no second alarm');
});

test('compare-refresh job fired twice with the same clock leaves one copy of each file', async () => {
  const dir = mkdtempSync(join(tmpdir(), 'gh-compare-dup-'));
  try {
    mkdirSync(join(dir, 'web', 'data'), { recursive: true });
    mkdirSync(join(dir, 'web', 'alternatives'), { recursive: true });
    for (const file of [DATA_FILE, PAGE_FILE, SITEMAP_FILE, ALTERNATIVES_FILE]) copyFileSync(join(root, file), join(dir, file));
    const compareData = JSON.parse(readFileSync(join(root, DATA_FILE), 'utf8'));
    for (const rival of compareData.rivals) copyFileSync(join(root, alternativeFile(rival.id)), join(dir, alternativeFile(rival.id)));
    const offline = async () => ({ status: 503, text: async () => 'unavailable' });
    const now = new Date('2026-12-29T06:00:00.000Z');
    const first = await runCli([], { root: dir, env: {}, fetchImpl: offline, now });
    assert.ok(first.changed.includes(DATA_FILE));
    const saved = readFileSync(join(dir, DATA_FILE), 'utf8');
    const page = readFileSync(join(dir, PAGE_FILE), 'utf8');
    const altIndex = readFileSync(join(dir, ALTERNATIVES_FILE), 'utf8');
    const altPage = readFileSync(join(dir, alternativeFile(compareData.rivals[0].id)), 'utf8');
    const sitemap = readFileSync(join(dir, SITEMAP_FILE), 'utf8');
    const second = await runCli([], { root: dir, env: {}, fetchImpl: offline, now });
    assert.deepEqual(second.changed, [], 'a replay at the same clock writes nothing');
    assert.equal(readFileSync(join(dir, DATA_FILE), 'utf8'), saved, 'compare data is unchanged');
    assert.equal(readFileSync(join(dir, PAGE_FILE), 'utf8'), page, 'compare page is unchanged');
    assert.equal(readFileSync(join(dir, ALTERNATIVES_FILE), 'utf8'), altIndex, 'alternatives index is unchanged');
    assert.equal(readFileSync(join(dir, alternativeFile(compareData.rivals[0].id)), 'utf8'), altPage, 'alternative page is unchanged');
    assert.equal(readFileSync(join(dir, SITEMAP_FILE), 'utf8'), sitemap, 'sitemap is unchanged');
    const data = JSON.parse(saved);
    assert.equal(data.rivals.length, new Set(data.rivals.map((rival) => rival.id)).size, 'no duplicate rival rows');
    assert.equal((sitemap.match(/<loc>https:\/\/gamehours\.pages\.dev\/compare<\/loc>/g) || []).length, 1, 'one compare sitemap row');
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
});
