import test from "node:test";
import assert from "node:assert/strict";
import { readFileSync, existsSync } from "node:fs";
import { createRequire } from "node:module";

const require = createRequire(import.meta.url);
const i18n = require("../web/js/i18n.js");
const catalogue = JSON.parse(readFileSync(new URL("../web/i18n/en.json", import.meta.url), "utf8"));

function fakeRoot(elements) {
  return {
    querySelectorAll(selector) {
      if (selector === "[data-i18n]") {
        return elements
          .filter((el) => el.dataset.i18n)
          .map((el) => ({
            getAttribute: (name) => (name === "data-i18n" ? el.dataset.i18n : null),
            set textContent(value) { el.textContent = value; },
          }));
      }
      if (selector === "[data-i18n-aria-label]") {
        return elements
          .filter((el) => el.dataset.i18nAriaLabel)
          .map((el) => ({
            getAttribute: (name) => (name === "data-i18n-aria-label" ? el.dataset.i18nAriaLabel : null),
            setAttribute: (name, value) => { el[name] = value; },
          }));
      }
      return [];
    },
  };
}

test("only English is checked and every catalogue language file exists", () => {
  assert.deepEqual(i18n.SUPPORTED, ["en"]);
  for (const lang of i18n.SUPPORTED) {
    assert.ok(existsSync(new URL(`../web/i18n/${lang}.json`, import.meta.url)), lang);
  }
  assert.ok(Object.keys(catalogue).length >= 20);
  for (const [key, value] of Object.entries(catalogue)) {
    assert.ok(key.trim() && typeof value === "string" && value.trim(), key);
  }
});

test("language choice falls back to English for unknown and regional tags", () => {
  assert.equal(i18n.pickLanguage("en"), "en");
  assert.equal(i18n.pickLanguage("en-GB"), "en");
  assert.equal(i18n.pickLanguage("fr-FR"), "en");
  assert.equal(i18n.pickLanguage(""), "en");
  assert.equal(i18n.pickLanguage(undefined), "en");
  assert.equal(i18n.pickLanguage("de_DE", ["en", "de"]), "de");
});

test("apply translates text and aria labels and reports missing keys", () => {
  const elements = [
    { dataset: { i18n: "nav.home" }, textContent: "Stale" },
    { dataset: { i18n: "missing.key" }, textContent: "Keep" },
    { dataset: { i18nAriaLabel: "nav.about" } },
  ];
  const missing = i18n.apply(fakeRoot(elements), catalogue);
  assert.deepEqual(missing, ["missing.key"]);
  assert.equal(elements[0].textContent, "Home");
  assert.equal(elements[1].textContent, "Keep");
  assert.equal(elements[2]["aria-label"], "About");
});

test("the live pages load the shared layer and use its keys", () => {
  for (const page of ["index.html", "leaderboard.html", "dashboard.html", "login.html"]) {
    const html = readFileSync(new URL(`../web/${page}`, import.meta.url), "utf8");
    assert.ok(html.includes('src="/js/i18n.js"'), `${page} loads i18n.js`);
    const keys = [...html.matchAll(/data-i18n="([^"]+)"/g)].map((m) => m[1]);
    assert.ok(keys.length > 0, `${page} has translated strings`);
    for (const key of keys) assert.ok(catalogue[key], `${page}: ${key} is in en.json`);
  }
});
