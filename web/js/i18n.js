// Shared translation layer for the Game Hours website.
// One catalogue per checked language in /i18n/<lang>.json, English as the base.
// Elements opt in with data-i18n="key" or data-i18n-aria-label="key".
(function (global) {
  "use strict";
  var SUPPORTED = ["en"];
  var BASE = "en";

  function pickLanguage(tag, supported) {
    supported = supported || SUPPORTED;
    var raw = String(tag || "").trim().toLowerCase().replace(/_/g, "-");
    if (!raw) return BASE;
    if (supported.indexOf(raw) !== -1) return raw;
    var base = raw.split("-")[0];
    if (supported.indexOf(base) !== -1) return base;
    return BASE;
  }

  function translate(dict, key) {
    if (dict && typeof dict[key] === "string" && dict[key].trim()) return dict[key];
    return null;
  }

  function apply(root, dict) {
    var missing = [];
    if (!root || typeof root.querySelectorAll !== "function") return missing;
    root.querySelectorAll("[data-i18n]").forEach(function (el) {
      var key = el.getAttribute("data-i18n");
      var value = translate(dict, key);
      if (value === null) missing.push(key);
      else el.textContent = value;
    });
    root.querySelectorAll("[data-i18n-aria-label]").forEach(function (el) {
      var key = el.getAttribute("data-i18n-aria-label");
      var value = translate(dict, key);
      if (value === null) missing.push(key);
      else el.setAttribute("aria-label", value);
    });
    return missing;
  }

  function chosenLanguage() {
    try {
      var stored = global.localStorage && global.localStorage.getItem("gh.lang");
      if (stored) return pickLanguage(stored);
    } catch (_err) {}
    return pickLanguage(global.navigator && global.navigator.language);
  }

  async function load(lang) {
    var picked = pickLanguage(lang);
    var response = await fetch("/i18n/" + picked + ".json", { cache: "no-cache" });
    if (!response.ok) throw new Error("i18n " + response.status);
    var dict = await response.json();
    if (global.document) {
      global.document.documentElement.lang = picked;
      apply(global.document, dict);
    }
    return dict;
  }

  if (typeof document !== "undefined" && typeof fetch === "function") {
    var run = function () {
      // English is already in the markup. Skip the catalogue fetch and the
      // full-page text rewrite until a non-base language is added.
      var picked = chosenLanguage();
      if (picked !== BASE) load(picked).catch(function () {});
    };
    if (document.readyState === "loading") document.addEventListener("DOMContentLoaded", run);
    else run();
  }

  var api = { SUPPORTED: SUPPORTED, BASE: BASE, pickLanguage: pickLanguage, translate: translate, apply: apply, load: load };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  global.GH_I18N = api;
})(typeof window !== "undefined" ? window : globalThis);
