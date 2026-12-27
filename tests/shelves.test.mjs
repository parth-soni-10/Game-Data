import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { cleanShelves, cleanTiers, cleanLayout, defaultTiers } from "../web/functions/lib/layout.js";
import { buildSummary } from "../web/functions/api/summary.js";
import { layoutModel } from "../web/js/insights.js";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");
const NOW = Date.UTC(2026, 11, 27, 12, 0, 0);
const GAME = { id: 1, name: "Hades II", source: "Steam" };
const SESSION = {
  id: 10,
  game_id: 1,
  started_at: "2026-12-27T10:00:00Z",
  ended_at: "2026-12-27T11:00:00Z",
  seconds: 3600,
};

test("layout sanitizers keep real names, remove duplicates and fall back to default tiers", () => {
  assert.deepEqual(cleanShelves("nope"), []);
  const shelves = cleanShelves([
    { id: "a", name: " Favourites ", games: ["Hades II", "hades ii", " Celeste "] },
    { id: "a", name: "Co-op", games: ["Hades II", "Portal 2"] },
    { id: "x", name: "   ", games: ["Nope"] },
  ]);
  assert.equal(shelves.length, 2);
  assert.equal(shelves[0].name, "Favourites");
  assert.deepEqual(shelves[0].games, ["Hades II", "Celeste"]);
  assert.notEqual(shelves[0].id, shelves[1].id);
  assert.deepEqual(shelves[1].games, ["Portal 2"], "games stay on one shelf");
  const fallback = cleanTiers(null);
  assert.deepEqual(fallback, defaultTiers());
  const tiers = cleanTiers({
    rows: [
      { id: "s", label: "S", games: ["Celeste"] },
      { id: "a", label: "A", games: ["celeste", "Hades II"] },
    ],
    unranked: ["Hades II", "Portal 2"],
  });
  assert.deepEqual(tiers.rows[0].games, ["Celeste"]);
  assert.deepEqual(tiers.rows[1].games, ["Hades II"]);
  assert.deepEqual(tiers.unranked, ["Portal 2"]);
  const layout = cleanLayout(shelves, tiers);
  assert.equal(layout.shelves.length, 2);
  assert.equal(layout.tiers.rows.length, 2);
});

test("summary returns the profile shelves and tier list, with honest defaults", () => {
  const layout = cleanLayout(
    [{ id: "s1", name: "Favourites", games: ["Hades II"] }],
    { rows: [{ id: "s", label: "S", games: ["Celeste"] }], unranked: [] },
  );
  const withLayout = buildSummary({ name: "Parth" }, [GAME], [SESSION], 0, NOW, [], "", undefined, null, null, layout);
  assert.equal(withLayout.shelves[0].name, "Favourites");
  assert.equal(withLayout.shelves[0].games[0], "Hades II");
  assert.equal(withLayout.tiers.rows[0].games[0], "Celeste");
  const plain = buildSummary({ name: "Parth" }, [GAME], [SESSION], 0, NOW);
  assert.deepEqual(plain.shelves, []);
  assert.deepEqual(plain.tiers, defaultTiers());
});

test("dashboard shows the shelves and tier list section and builds the view from real data", () => {
  const html = read("web/dashboard.html");
  assert.match(html, /id="shelves-section"/);
  assert.match(html, /id="shelves-view"/);
  assert.match(html, /id="tiers-view"/);
  const js = read("web/js/insights.js");
  assert.match(js, /export function layoutModel/);
  assert.match(js, /renderLayout\(document\.getElementById\('shelves-section'\), summary\)/);
  const model = layoutModel({
    shelves: [{ name: "Favourites", games: ["Hades II", "Celeste"] }],
    tiers: { rows: [{ label: "S", games: ["Celeste"] }], unranked: ["Portal 2"] },
  });
  assert.equal(model.shelves[0].games.length, 2);
  assert.equal(model.rows[0].label, "S");
  assert.deepEqual(model.unranked, ["Portal 2"]);
  assert.equal(model.hasAny, true);
  assert.equal(layoutModel(null).hasAny, false);
  const css = read("web/css/extras.css");
  assert.match(css, /\.shelf-list/);
  assert.match(css, /\.tier/);
  assert.match(css, /flex-wrap: wrap/, "phones wrap shelf chips without overflow");
});

test("desktop shelves and tiers save in extras.json and support drag reorder", () => {
  const extras = read("src/extras.rs");
  assert.match(extras, /pub shelves: Vec<Shelf>/);
  assert.match(extras, /pub tiers: TierList/);
  assert.match(extras, /pub fn reorder_shelf/);
  assert.match(extras, /pub fn reorder_row_games/);
  assert.match(extras, /pub fn reorder_rows/);
  const library = read("src/ui/library.rs");
  assert.match(library, /self\.shelves_card/);
  assert.match(library, /Sense::click_and_drag\(\)/);
  assert.match(library, /extras\.json/);
  const upload = read("src/upload.rs");
  assert.match(upload, /"shelves": shelves,/);
  assert.match(upload, /"tiers": tiers,/);
  assert.match(upload, /let shelves = extras/);
});

test("profile_layout SQL uses safe create-only migration and upload/summary read it", () => {
  const sql = read("web/supabase/shelves.sql");
  assert.match(sql, /create table if not exists gamehours\.profile_layout/);
  assert.doesNotMatch(sql, /alter table[\s\S]*add column/i);
  const upload = read("web/functions/api/upload.js");
  assert.match(upload, /await saveLayout\(/);
  assert.match(upload, /hasShelves \? cleanShelves\(body\.shelves\)/);
  const summary = read("web/functions/api/summary.js");
  assert.match(summary, /fetchLayout\(env, pid\)/);
  assert.match(summary, /profile_layout\?select=shelves,tiers/);
});
