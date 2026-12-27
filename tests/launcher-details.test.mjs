import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { parseIgdbResults, parseSteamResults } from "../web/functions/api/posters.js";

const read = (path) => readFileSync(new URL(`../${path}`, import.meta.url), "utf8");

test("IGDB results include real description, rating, genres and release date", () => {
  const rows = [
    {
      id: 1029,
      name: "Hollow Knight",
      summary: "Explore a vast ruined kingdom.",
      rating: 88.46,
      genres: [{ name: "Adventure" }, { name: "Indie" }],
      first_release_date: 1486684800,
      cover: { image_id: "co1r5q" },
      artworks: [{ image_id: "ar1abc" }],
      platforms: [{ abbreviation: "PC" }],
    },
    { id: 5, name: "No Details", rating: 400, genres: [{ name: "" }] },
  ];
  const results = parseIgdbResults(rows);
  assert.equal(results.length, 2);
  assert.equal(results[0].summary, "Explore a vast ruined kingdom.");
  assert.equal(results[0].rating, 88.5);
  assert.deepEqual(results[0].genres, ["Adventure", "Indie"]);
  assert.equal(results[0].firstReleaseDate, 1486684800);
  assert.equal(results[0].year, 2017);
  assert.equal(results[1].summary, "");
  assert.equal(results[1].rating, null, "out-of-range rating is not shown");
  assert.deepEqual(results[1].genres, []);
  assert.equal(results[1].firstReleaseDate, null);
  const steam = parseSteamResults([{ id: 620, name: "Portal 2", platforms: { windows: true } }]);
  assert.equal(steam[0].summary, "");
  assert.equal(steam[0].rating, null);
  assert.deepEqual(steam[0].genres, []);
});

test("poster API asks IGDB for the metadata fields and reports its provider", () => {
  const api = read("web/functions/api/posters.js");
  assert.match(api, /fields name,summary,rating,genres\.name,first_release_date/);
  assert.match(api, /provider,/);
  assert.match(api, /const provider = hasTwitchKeys\(env\) \? 'igdb' : 'steam'/);
});

test("desktop launcher plans real exe or Steam URI, never a guessed command", () => {
  const src = read("src/launcher.rs");
  assert.match(src, /pub fn plan_launch/);
  assert.match(src, /if program\.is_file\(\)/);
  assert.match(src, /steam:\/\/rungameid/);
  assert.match(src, /The game executable is no longer at/);
  assert.match(src, /No executable or Steam app id/);
  assert.match(src, /DETACHED_PROCESS/);
  const library = read("src/ui/library.rs");
  assert.match(library, /fn launcher_card/);
  assert.match(library, /crate::launcher::launch/);
  assert.match(library, /GameDetailsDialog::new/);
});

test("desktop metadata uses the existing poster path and caches real details", () => {
  const src = read("src/details.rs");
  assert.match(src, /crate::posters::search\(/);
  assert.match(src, /details\.json/);
  assert.match(src, /No confident metadata match/);
  assert.match(src, /save_igdb_choice/);
  const dialogs = read("src/dialogs.rs");
  assert.match(dialogs, /pub struct GameDetailsDialog/);
  assert.match(dialogs, /refresh_game_details/);
  assert.match(dialogs, /No metadata cached yet/);
  const extras = read("src/extras.rs");
  assert.match(extras, /pub favourites: Vec<String>/);
  assert.match(extras, /pub fn set_favourite/);
});
