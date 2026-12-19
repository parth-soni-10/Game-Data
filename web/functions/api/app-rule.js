// POST /api/app-rule   body: {
//   "key": "<key>",
//   "action": "ignore" | "undo" | "delete",
//   "name": "<display name>",
//   "exe": "<optional exe name>",
//   "pathPattern": "<optional path pattern>"
// }
//
// Same account as /api/upload and /api/summary: the key is normalised and
// hashed with SHA-256, lower-case hex. The key goes in the body, never the URL.
//
// ignore  saves one "this is not a game" rule (keyed by exe name + path
//         pattern, filled from the game row when the client has no metadata).
// undo    writes a tombstone with a newer timestamp so the rule is removed on
//         every device that syncs the account.
// delete  removes the app row, its sessions and its rules from the web profile.
//
// Uses the same SUPABASE_URL and SUPABASE_SERVICE_KEY variables as the other
// Functions. Needs the gamehours.ignored_apps table and the games.exe /
// games.path_pattern columns from web/supabase/ignored-apps.sql.

import { clientAddress, createRateLimiter } from '../lib/rate-limit.js';

const SCHEMA = 'gamehours';
const appRuleLimiter = createRateLimiter(120);

export function resetAppRuleLimits() {
  appRuleLimiter.reset();
}
const PAGE_SIZE = 1000;
const MAX_PAGES = 2;
const MAX_RULES = 500;
const UPSTREAM_TIMEOUT_MS = 8000;

class HttpError extends Error {
  constructor(status) {
    super(String(status));
    this.status = status;
  }
}

function json(data, status = 200, extra = {}) {
  return new Response(JSON.stringify(data), {
    status,
    headers: {
      'content-type': 'application/json; charset=utf-8',
      'cache-control': 'no-store',
      'x-content-type-options': 'nosniff',
      ...extra,
    },
  });
}

function rest(env, path, init = {}) {
  const base = String(env.SUPABASE_URL || '').replace(/\/+$/, '');
  return fetch(`${base}/rest/v1/${path}`, {
    ...init,
    signal: init.signal || AbortSignal.timeout(UPSTREAM_TIMEOUT_MS),
    headers: {
      apikey: env.SUPABASE_SERVICE_KEY,
      authorization: `Bearer ${env.SUPABASE_SERVICE_KEY}`,
      accept: 'application/json',
      'accept-profile': SCHEMA,
      'content-profile': SCHEMA,
      ...(init.headers || {}),
    },
  });
}

function cleanText(value, max) {
  if (typeof value !== 'string') return '';
  let out = '';
  for (const ch of value) {
    const code = ch.codePointAt(0);
    if (code < 32 || code === 127) continue;
    out += ch;
  }
  return out.trim().slice(0, max);
}

function normalizeRuleName(value) {
  return String(value || '')
    .trim()
    .toLowerCase()
    .replace(/[^a-z0-9+#]+/g, ' ')
    .trim();
}

function sameName(left, right) {
  const a = normalizeRuleName(left);
  const b = normalizeRuleName(right);
  return Boolean(a) && a === b;
}

function normalizeKey(value) {
  return value.normalize('NFKC').trim().replace(/\s+/g, ' ').toLowerCase();
}

async function hashKey(key) {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key));
  let hex = '';
  for (const byte of new Uint8Array(digest)) hex += byte.toString(16).padStart(2, '0');
  return hex;
}

function publicRule(row) {
  return {
    exe: String(row.exe || ''),
    pathPattern: String(row.path_pattern !== undefined ? row.path_pattern : row.pathPattern || ''),
    name: String(row.name || ''),
    deleted: row.deleted === true,
    updated: Number(row.updated) || 0,
  };
}

function ruleKey(rule) {
  const exe = String(rule.exe || '').toLowerCase();
  const pathPattern = String(
    rule.pathPattern !== undefined ? rule.pathPattern : rule.path_pattern || rule.path || '',
  ).toLowerCase();
  if (exe || pathPattern) return `app:${exe}\u001f${pathPattern}`;
  return `name:${normalizeRuleName(rule.name)}`;
}

async function findProfile(env, keyHash) {
  const res = await rest(
    env,
    `profiles?select=id,name&key_hash=eq.${encodeURIComponent(keyHash)}&limit=1`,
  );
  if (!res.ok) throw new HttpError(502);
  const rows = await res.json();
  if (!Array.isArray(rows)) throw new HttpError(502);
  return rows[0] || null;
}

async function fetchAllPages(env, path) {
  const rows = [];
  for (let page = 0; page < MAX_PAGES; page++) {
    const from = page * PAGE_SIZE;
    const res = await rest(env, path, {
      headers: { range: `${from}-${from + PAGE_SIZE - 1}` },
    });
    if (!res.ok) throw new HttpError(502);
    const batch = await res.json();
    if (!Array.isArray(batch)) throw new HttpError(502);
    for (const row of batch) rows.push(row);
    if (batch.length < PAGE_SIZE) break;
  }
  return rows;
}

async function fetchRules(env, profileId) {
  try {
    const rows = await fetchAllPages(
      env,
      `ignored_apps?select=exe,path_pattern,name,deleted,updated&profile_id=eq.${encodeURIComponent(profileId)}&order=exe.asc`,
    );
    return rows.map(publicRule);
  } catch {
    return null;
  }
}

async function saveRules(env, profileId, rules) {
  for (let index = 0; index < rules.length; index += 200) {
    const chunk = rules.slice(index, index + 200).map((rule) => ({
      profile_id: profileId,
      rule_key: ruleKey(rule),
      exe: String(rule.exe || '').toLowerCase(),
      path_pattern: String(rule.pathPattern || '').toLowerCase(),
      name: rule.name || '',
      deleted: rule.deleted === true,
      updated: Number(rule.updated) || 0,
    }));
    const headers = {
      'content-type': 'application/json',
      prefer: 'resolution=merge-duplicates,return=minimal',
    };
    let res = await rest(env, 'ignored_apps?on_conflict=profile_id,rule_key', {
      method: 'POST',
      headers,
      body: JSON.stringify(chunk),
    });
    if (!res.ok) {
      // Before app-rule-key.sql runs there is no rule_key column. Keep the old
      // conflict key working until the migration is applied.
      const legacy = chunk.map(({ rule_key, ...row }) => row);
      res = await rest(env, 'ignored_apps?on_conflict=profile_id,exe,path_pattern', {
        method: 'POST',
        headers,
        body: JSON.stringify(legacy),
      });
    }
    if (!res.ok) throw new HttpError(502);
  }
}

async function fetchGames(env, profileId) {
  const pid = encodeURIComponent(profileId);
  let rows;
  try {
    rows = await fetchAllPages(
      env,
      `games?select=id,name,source,exe,path_pattern&profile_id=eq.${pid}&order=id.asc`,
    );
  } catch {
    rows = await fetchAllPages(
      env,
      `games?select=id,name,source&profile_id=eq.${pid}&order=id.asc`,
    );
  }
  return rows.map((row) => ({
    id: row.id,
    name: String(row.name || ''),
    exe: String(row.exe || ''),
    pathPattern: String(row.path_pattern || ''),
  }));
}

async function deleteGameRows(env, profileId, gameIds) {
  const pid = encodeURIComponent(profileId);
  for (const id of gameIds) {
    const gid = encodeURIComponent(String(id));
    const sessions = await rest(env, `sessions?game_id=eq.${gid}&profile_id=eq.${pid}`, {
      method: 'DELETE',
      headers: { prefer: 'return=minimal' },
    });
    if (!sessions.ok) throw new HttpError(502);
    const games = await rest(env, `games?id=eq.${gid}&profile_id=eq.${pid}`, {
      method: 'DELETE',
      headers: { prefer: 'return=minimal' },
    });
    if (!games.ok) throw new HttpError(502);
  }
}

async function handleIgnore(env, profileId, body, name) {
  const games = await fetchGames(env, profileId);
  const target = games.find((game) => sameName(game.name, name));
  let exe = cleanText(body.exe, 200).toLowerCase();
  let pathPattern = cleanText(
    body.pathPattern !== undefined ? body.pathPattern : body.path,
    400,
  ).toLowerCase();
  if (target) {
    if (!exe) exe = target.exe.toLowerCase();
    if (!pathPattern) pathPattern = target.pathPattern.toLowerCase();
  }
  if (!exe && !pathPattern && !name) return json({ error: 'bad_request' }, 400);
  const rules = await fetchRules(env, profileId);
  if (rules === null) return json({ error: 'unavailable' }, 503);
  const rule = {
    exe,
    pathPattern,
    name,
    deleted: false,
    updated: 0,
  };
  const key = ruleKey(rule);
  const existing = rules.find((rule) => ruleKey(rule) === key);
  const sameNameExisting = rules.filter(
    (rule) => !rule.deleted && sameName(rule.name, name),
  );
  const floor = Math.max(
    existing ? existing.updated + 1 : 0,
    ...sameNameExisting.map((rule) => rule.updated + 1),
  );
  rule.updated = Math.max(Date.now(), floor);
  await saveRules(env, profileId, [rule]);
  const next = await fetchRules(env, profileId);
  return json({ ok: true, action: 'ignore', rule, ignoredApps: next || [rule] });
}

async function handleUndo(env, profileId, body, name) {
  const exe = cleanText(body.exe, 200).toLowerCase();
  const pathPattern = cleanText(
    body.pathPattern !== undefined ? body.pathPattern : body.path,
    400,
  ).toLowerCase();
  const rules = await fetchRules(env, profileId);
  if (rules === null) return json({ error: 'unavailable' }, 503);
  const key = ruleKey({ exe, pathPattern });
  const targets = rules.filter(
    (rule) => ruleKey(rule) === key || (name && sameName(rule.name, name)),
  );
  const tombstones = [];
  const now = Date.now();
  for (const rule of targets) {
    if (rule.deleted) continue;
    tombstones.push({
      exe: rule.exe,
      pathPattern: rule.pathPattern,
      name: rule.name || name,
      deleted: true,
      updated: Math.max(now, rule.updated + 1),
    });
  }
  if (tombstones.length === 0 && (name || exe || pathPattern)) {
    tombstones.push({
      exe,
      pathPattern,
      name,
      deleted: true,
      updated: now,
    });
  }
  if (tombstones.length > 0) await saveRules(env, profileId, tombstones);
  const next = await fetchRules(env, profileId);
  return json({ ok: true, action: 'undo', ignoredApps: next || [] });
}

async function handleDelete(env, profileId, name, exe, pathPattern) {
  const wantExe = exe.trim().toLowerCase();
  const wantPath = pathPattern.trim().toLowerCase();
  const hasIdentity = Boolean(wantExe || wantPath);
  const games = await fetchGames(env, profileId);
  const targets = games.filter((game) => {
    if (name) return sameName(game.name, name);
    if (!hasIdentity) return false;
    const gameExe = String(game.exe || '').toLowerCase();
    const gamePath = String(game.pathPattern || '').toLowerCase();
    if (wantExe && gameExe !== wantExe) return false;
    if (wantPath && gamePath !== wantPath) return false;
    return true;
  });
  await deleteGameRows(
    env,
    profileId,
    targets.map((game) => game.id),
  );
  const rules = await fetchRules(env, profileId);
  if (rules !== null) {
    const drop = rules.filter((rule) => {
      if (name) return sameName(rule.name, name);
      if (!hasIdentity) return false;
      if (wantExe && String(rule.exe || '').toLowerCase() !== wantExe) return false;
      if (wantPath && String(rule.pathPattern || '').toLowerCase() !== wantPath) return false;
      return true;
    });
    const pid = encodeURIComponent(profileId);
    for (const rule of drop) {
      const res = await rest(
        env,
        `ignored_apps?profile_id=eq.${pid}&exe=eq.${encodeURIComponent(rule.exe)}&path_pattern=eq.${encodeURIComponent(rule.pathPattern)}`,
        { method: 'DELETE', headers: { prefer: 'return=minimal' } },
      );
      if (!res.ok) throw new HttpError(502);
    }
  }
  const next = await fetchRules(env, profileId);
  return json({
    ok: true,
    action: 'delete',
    deleted: targets.length,
    ignoredApps: next || [],
  });
}

export async function onRequest(context) {
  const { request, env } = context;
  if (request.method !== 'POST') {
    return json({ error: 'method_not_allowed' }, 405, { allow: 'POST' });
  }
  if (!env.SUPABASE_URL || !env.SUPABASE_SERVICE_KEY) {
    return json({ error: 'unavailable' }, 503);
  }
  const limit = appRuleLimiter.take(clientAddress(request));
  if (!limit.allowed) {
    return json({ error: 'rate_limited' }, 429, {
      'retry-after': String(limit.retryAfter),
    });
  }
  let body;
  try {
    body = await request.json();
  } catch {
    return json({ error: 'bad_request' }, 400);
  }
  if (!body || typeof body !== 'object' || Array.isArray(body)) {
    return json({ error: 'bad_request' }, 400);
  }
  const rawKey = typeof body.key === 'string' ? body.key : '';
  const key = normalizeKey(rawKey);
  if (!key || key.length > 200) return json({ error: 'invalid_key' }, 401);
  const action = cleanText(body.action, 20).toLowerCase();
  if (!['ignore', 'undo', 'delete'].includes(action)) {
    return json({ error: 'bad_request' }, 400);
  }
  const name = cleanText(body.name, 200);
  const exe = cleanText(body.exe, 200);
  const pathPattern = cleanText(
    body.pathPattern !== undefined ? body.pathPattern : body.path,
    400,
  );
  if (!name && !exe && !pathPattern) return json({ error: 'bad_request' }, 400);

  try {
    const hash = await hashKey(key);
    const profile = await findProfile(env, hash);
    if (!profile) return json({ error: 'invalid_key' }, 401);
    const profileId = String(profile.id);
    if (action === 'ignore') return await handleIgnore(env, profileId, body, name);
    if (action === 'undo') return await handleUndo(env, profileId, body, name);
    return await handleDelete(env, profileId, name, exe, pathPattern);
  } catch (err) {
    if (err instanceof HttpError) return json({ error: 'unavailable' }, err.status);
    return json({ error: 'unavailable' }, 502);
  }
}

export async function onRequestPost(context) {
  return onRequest(context);
}
