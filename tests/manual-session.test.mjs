import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import {
  handleManualRequest,
  hashKey,
  resetManualLimits,
  validateSessionInput,
} from "../web/functions/api/manual-session.js";
import { manualTimesFrom } from "../web/js/insights.js";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const KEY = "lime-otter-42";
const NOW = Date.UTC(2026, 11, 27, 12, 0, 0);

function parseFilters(url) {
  const filters = [];
  for (const [key, value] of url.searchParams) {
    if (key === "on_conflict" || key === "select" || key === "order" || key === "limit") continue;
    if (value.startsWith("eq.")) filters.push((row) => String(row[key] ?? "") === value.slice(3));
    else if (value.startsWith("in.(") && value.endsWith(")")) {
      const list = value.slice(4, -1).split(",").map((item) => item.replace(/^"|"$/g, ""));
      filters.push((row) => list.includes(String(row[key] ?? "")));
    }
  }
  return filters;
}

async function makeEnv() {
  const hash1 = await hashKey(KEY);
  const hash2 = await hashKey("second-key-99");
  const db = {
    profiles: [{ id: "p1", key_hash: hash1 }, { id: "p2", key_hash: hash2 }],
    manual_logging: [],
    games: [],
    devices: [],
    sessions: [],
    manual_session_meta: [],
  };
  let seq = 0;
  const realFetch = globalThis.fetch;
  globalThis.fetch = async (input, init = {}) => {
    const url = new URL(String(input));
    const table = url.pathname.replace(/^\/rest\/v1\//, "");
    const rows = db[table];
    if (!rows) return new Response("missing table", { status: 404 });
    const filters = parseFilters(url);
    const method = (init.method || "GET").toUpperCase();
    const body = init.body ? JSON.parse(String(init.body)) : null;
    const prefer = String((init.headers && (init.headers.prefer || init.headers.Prefer)) || "");
    const match = (row) => filters.every((fn) => fn(row));
    if (method === "GET") {
      return new Response(JSON.stringify(rows.filter(match)), { status: 200 });
    }
    if (method === "POST") {
      const incoming = Array.isArray(body) ? body : [body];
      const conflictKeys = (url.searchParams.get("on_conflict") || "").split(",").filter(Boolean);
      const saved = [];
      for (const item of incoming) {
        let existing = null;
        if (conflictKeys.length && conflictKeys.every((k) => item[k] !== undefined)) {
          existing = rows.find((row) => conflictKeys.every((k) => String(row[k]) === String(item[k])));
        }
        if (existing) {
          if (prefer.includes("ignore-duplicates")) continue;
          Object.assign(existing, item);
          saved.push(existing);
        } else {
          const row = { id: item.id || `row-${++seq}`, ...item };
          // Tables whose primary key is not "id".
          if (table === "manual_logging" && row.profile_id) row.id = row.profile_id;
          if (table === "manual_session_meta" && row.session_id) row.id = row.session_id;
          rows.push(row);
          saved.push(row);
        }
      }
      if (prefer.includes("return=representation")) return new Response(JSON.stringify(saved), { status: 201 });
      return new Response("", { status: 201 });
    }
    if (method === "PATCH") {
      const updated = [];
      for (const row of rows.filter(match)) {
        Object.assign(row, body);
        updated.push(row);
      }
      if (prefer.includes("return=representation")) return new Response(JSON.stringify(updated), { status: 200 });
      return new Response("", { status: 200 });
    }
    if (method === "DELETE") {
      for (const row of rows.filter(match)) {
        const index = rows.indexOf(row);
        if (index >= 0) rows.splice(index, 1);
      }
      return new Response("", { status: 200 });
    }
    return new Response("method", { status: 405 });
  };
  return { env: { SUPABASE_URL: "https://supabase.test", SUPABASE_SERVICE_KEY: "service-secret" }, db, realFetch };
}

function call(body) {
  return new Request("https://gamehours.pages.dev/api/manual-session", {
    method: "POST",
    headers: { "content-type": "application/json", "cf-connecting-ip": "127.0.0.1" },
    body: JSON.stringify(body),
  });
}

async function post(env, body) {
  const res = await handleManualRequest(call(body), env);
  let json = null;
  try { json = await res.json(); } catch (_) { json = null; }
  return { status: res.status, body: json };
}

test("validateSessionInput derives real duration and rejects bad times", () => {
  const good = validateSessionInput({
    game: " Hades II ",
    startedAt: "2026-12-27T10:00:00Z",
    endedAt: "2026-12-27T11:30:15Z",
    seconds: 999999,
  }, NOW);
  assert.equal(good.error, undefined);
  assert.equal(good.session.game, "Hades II");
  assert.equal(good.session.seconds, 5415, "client seconds are ignored");
  assert.equal(validateSessionInput({ game: "", startedAt: "2026-12-27T10:00:00Z", endedAt: "2026-12-27T11:00:00Z" }, NOW).error, "game_required");
  assert.equal(validateSessionInput({ game: "X", startedAt: "2026-12-27T11:00:00Z", endedAt: "2026-12-27T10:00:00Z" }, NOW).error, "end_before_start");
  assert.equal(validateSessionInput({ game: "X", startedAt: "2026-12-28T11:00:00Z", endedAt: "2026-12-28T12:00:00Z" }, NOW).error, "future_time");
  assert.equal(validateSessionInput({ game: "X", startedAt: "2026-12-26T10:00:00Z", endedAt: "2026-12-27T11:00:00Z" }, NOW).error, "too_long");
  assert.equal(validateSessionInput({ game: "X", startedAt: "nope", endedAt: "2026-12-27T11:00:00Z" }, NOW).error, "invalid_time");
});

test("manual logging is off until opted in and writes are refused while off", async () => {
  resetManualLimits();
  const { env, db, realFetch } = await makeEnv();
  try {
    const initial = await post(env, { key: KEY, action: "get" });
    assert.equal(initial.status, 200);
    assert.equal(initial.body.enabled, false);
    assert.deepEqual(initial.body.sessions, []);
    const refused = await post(env, {
      key: KEY,
      action: "add",
      session: { game: "Hades II", startedAt: "2025-12-27T10:00:00Z", endedAt: "2025-12-27T11:00:00Z" },
    });
    assert.equal(refused.status, 403);
    assert.equal(refused.body.error, "not_opted_in");
    assert.equal(db.sessions.length, 0, "nothing was written while off");
    assert.equal(db.games.length, 0);
    const wrong = await post(env, { key: "wrong-key", action: "get" });
    assert.equal(wrong.status, 401);
  } finally {
    globalThis.fetch = realFetch;
  }
});

test("opted-in add, list, update conflict and delete work on real rows", async () => {
  resetManualLimits();
  const { env, db, realFetch } = await makeEnv();
  try {
    const on = await post(env, { key: KEY, action: "set_enabled", enabled: true });
    assert.equal(on.status, 200);
    assert.equal(on.body.enabled, true);
    const added = await post(env, {
      key: KEY,
      action: "add",
      session: { game: "Hades II", startedAt: "2025-12-27T10:00:00Z", endedAt: "2025-12-27T11:00:00Z" },
    });
    assert.equal(added.status, 200, JSON.stringify(added.body));
    assert.equal(added.body.session.revision, 1);
    assert.equal(added.body.session.seconds, 3600);
    assert.equal(added.body.session.game, "Hades II");
    const id = added.body.session.id;
    assert.equal(db.sessions.length, 1);
    assert.equal(db.games[0].name, "Hades II");
    assert.equal(db.devices[0].name, "Game Hours Web");

    const listed = await post(env, { key: KEY, action: "list" });
    assert.equal(listed.body.sessions.length, 1);
    assert.equal(listed.body.sessions[0].id, id);
    assert.equal(listed.body.sessions[0].revision, 1);

    // Another device already updated it: stale revision is rejected with current.
    const updated = await post(env, {
      key: KEY,
      action: "update",
      id,
      expectedRevision: 1,
      session: { game: "Hades II", startedAt: "2025-12-27T10:00:00Z", endedAt: "2025-12-27T11:30:00Z" },
    });
    assert.equal(updated.status, 200);
    assert.equal(updated.body.session.revision, 2);
    assert.equal(updated.body.session.seconds, 5400);
    const stale = await post(env, {
      key: KEY,
      action: "update",
      id,
      expectedRevision: 1,
      session: { game: "Celeste", startedAt: "2025-12-27T08:00:00Z", endedAt: "2025-12-27T09:00:00Z" },
    });
    assert.equal(stale.status, 409);
    assert.equal(stale.body.error, "conflict");
    assert.equal(stale.body.current.game, "Hades II");
    assert.equal(stale.body.current.seconds, 5400);
    assert.equal(stale.body.current.revision, 2);
    assert.equal(db.sessions.length, 1, "conflict did not overwrite");

    const badDelete = await post(env, { key: KEY, action: "delete", id, expectedRevision: 1 });
    assert.equal(badDelete.status, 409);
    const del = await post(env, { key: KEY, action: "delete", id, expectedRevision: 2 });
    assert.equal(del.status, 200);
    assert.equal(db.sessions.length, 0);
    assert.equal(db.manual_session_meta.length, 0);

    // Turning the opt-in off stops new writes again.
    await post(env, { key: KEY, action: "set_enabled", enabled: false });
    const again = await post(env, {
      key: KEY,
      action: "add",
      session: { game: "Celeste", startedAt: "2025-12-27T10:00:00Z", endedAt: "2025-12-27T11:00:00Z" },
    });
    assert.equal(again.status, 403);
  } finally {
    globalThis.fetch = realFetch;
  }
});

test("manual sessions stay scoped to the authenticated profile", async () => {
  resetManualLimits();
  const { env, realFetch } = await makeEnv();
  try {
    await post(env, { key: KEY, action: "set_enabled", enabled: true });
    await post(env, { key: "second-key-99", action: "set_enabled", enabled: true });
    const added = await post(env, {
      key: KEY,
      action: "add",
      session: { game: "Hades II", startedAt: "2025-12-27T10:00:00Z", endedAt: "2025-12-27T11:00:00Z" },
    });
    const id = added.body.session.id;
    const otherList = await post(env, { key: "second-key-99", action: "list" });
    assert.deepEqual(otherList.body.sessions, []);
    const hijack = await post(env, {
      key: "second-key-99",
      action: "update",
      id,
      expectedRevision: 1,
      session: { game: "Stolen", startedAt: "2025-12-27T10:00:00Z", endedAt: "2025-12-27T11:00:00Z" },
    });
    assert.equal(hijack.status, 404);
  } finally {
    globalThis.fetch = realFetch;
  }
});

test("a second web manual session refreshes the web device last_seen without adding a device row", async () => {
  resetManualLimits();
  const { env, db, realFetch } = await makeEnv();
  try {
    await post(env, { key: KEY, action: "set_enabled", enabled: true });
    const first = await post(env, {
      key: KEY,
      action: "add",
      session: { game: "Hades II", startedAt: "2025-12-27T10:00:00Z", endedAt: "2025-12-27T11:00:00Z" },
    });
    assert.equal(first.status, 200);
    assert.equal(db.devices.length, 1);
    const before = db.devices[0].last_seen;
    await new Promise((resolve) => setTimeout(resolve, 8));
    const second = await post(env, {
      key: KEY,
      action: "add",
      session: { game: "Celeste", startedAt: "2025-12-26T10:00:00Z", endedAt: "2025-12-26T11:00:00Z" },
    });
    assert.equal(second.status, 200);
    assert.equal(db.devices.length, 1, "no duplicate web device row");
    assert.equal(db.devices[0].name, "Game Hours Web");
    assert.ok(Date.parse(db.devices[0].last_seen) > Date.parse(before), "last_seen moves forward on later web sync");
  } finally {
    globalThis.fetch = realFetch;
  }
});

test("phone-friendly form, privacy copy and conflict handling are present", () => {
  const html = read("web/dashboard.html");
  assert.match(html, /id="manual-sessions"/);
  assert.match(html, /id="manual-enabled"/);
  assert.match(html, /id="manual-form"/);
  for (const id of ["manual-game", "manual-date", "manual-start", "manual-end", "manual-list"]) {
    assert.match(html, new RegExp(`id="${id}"`));
  }
  assert.match(html, /Off until you opt in/);
  const js = read("web/js/insights.js");
  assert.match(js, /export function manualTimesFrom/);
  assert.match(js, /\/api\/manual-session/);
  assert.match(js, /expectedRevision/);
  assert.match(js, /res\.status === 409/);
  assert.match(js, /not_opted_in: 'Turn on manual sessions first/);
  const times = manualTimesFrom("2026-12-27", "10:00", "11:30");
  assert.ok(times && Date.parse(times.endedAt) > Date.parse(times.startedAt));
  assert.equal(manualTimesFrom("2026-12-27", "11:00", "10:00"), null);
  assert.equal(manualTimesFrom("bad", "10:00", "11:00"), null);
  const css = read("web/css/extras.css");
  assert.match(css, /\.manual-form/);
  assert.match(css, /grid-template-columns: 1fr/);
  assert.match(css, /min-height: 42px/);
  const sql = read("web/supabase/manual-sessions.sql");
  assert.match(sql, /create table if not exists gamehours\.manual_logging/);
  assert.match(sql, /create table if not exists gamehours\.manual_session_meta/);
  assert.doesNotMatch(sql, /alter table[\s\S]*add column/i);
  const api = read("web/functions/api/manual-session.js");
  assert.match(api, /const enabled = await readEnabled\(env, profileId\)/);
  assert.match(api, /error: 'not_opted_in'/);
  assert.match(api, /error: 'conflict'/);
});
