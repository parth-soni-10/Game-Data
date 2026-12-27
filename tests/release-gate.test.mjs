// Tests for the release gate: at least 5 commits since the last release tag
// publish a build; fewer end green and publish nothing; workflow_dispatch can
// force an urgent release. Run with: node --test tests/release-gate.test.mjs
import test from "node:test";
import assert from "node:assert/strict";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { decideRelease, summaryText, runGate, MIN_COMMITS } from "../scripts/release-gate.mjs";

const workflow = readFileSync(new URL("../.github/workflows/release.yml", import.meta.url), "utf8");

function jobBlock(text, name) {
  const lines = text.split(/\r?\n/);
  const start = lines.findIndex((line) => line === `  ${name}:`);
  assert.ok(start >= 0, `job ${name} must exist`);
  const rest = lines.slice(start + 1);
  const end = rest.findIndex((line) => /^  \S/.test(line));
  return rest.slice(0, end === -1 ? rest.length : end).join("\n");
}

function pushPathsIgnore(text) {
  const lines = text.split(/\r?\n/);
  const on = lines.findIndex((line) => line === "on:");
  const push = lines.findIndex((line, index) => index > on && line === "  push:");
  assert.ok(push > on, "push trigger must exist");
  const ignore = lines.findIndex((line, index) => index > push && line === "    paths-ignore:");
  assert.ok(ignore > push, "push trigger must have paths-ignore");
  const patterns = [];
  for (const line of lines.slice(ignore + 1)) {
    if (!line.trim() || line.trim().startsWith('#')) continue;
    if (!/^\s{6}-\s/.test(line)) break;
    const match = line.match(/^\s{6}-\s*'([^']+)'\s*$/);
    assert.ok(match, `paths-ignore entry must be a quoted string: ${line}`);
    patterns.push(match[1]);
  }
  return patterns;
}

function pathMatches(pattern, file) {
  const escaped = pattern
    .replace(/[.+^${}()|[\]\\]/g, "\\$&")
    .replace(/\*\*|\*/g, (match) => (match === "**" ? ".*" : "[^/]*"));
  return new RegExp(`^${escaped}$`).test(file);
}

function releaseTriggeredFor(files) {
  const ignored = pushPathsIgnore(workflow);
  return files.some((file) => !ignored.some((pattern) => pathMatches(pattern, file)));
}

test("the threshold is 5 commits", () => {
  assert.equal(MIN_COMMITS, 5);
});

test("fewer than 5 commits since the last release skip publishing", () => {
  for (const count of [0, 1, 2, 3, 4]) {
    const decision = decideRelease({ commitsSinceLast: count, latestTag: "v2.18.0-build.221" });
    assert.equal(decision.publish, false, `${count} commits must skip`);
    assert.equal(decision.forced, false);
    assert.equal(decision.count, count);
    assert.match(decision.reason, /under the minimum of 5/);
  }
});

test("5 or more commits since the last release publish", () => {
  for (const count of [5, 6, 12]) {
    const decision = decideRelease({ commitsSinceLast: count, latestTag: "v2.18.0-build.221" });
    assert.equal(decision.publish, true, `${count} commits must publish`);
    assert.equal(decision.count, count);
    assert.match(decision.reason, new RegExp(`${count} commits since v2\\.18\\.0-build\\.221`));
  }
});

test("workflow_dispatch force publishes an urgent fix even with 0 or 1 commits", () => {
  for (const count of [0, 1]) {
    const decision = decideRelease({
      commitsSinceLast: count,
      latestTag: "v2.18.0-build.221",
      force: true,
    });
    assert.equal(decision.publish, true);
    assert.equal(decision.forced, true);
    assert.equal(decision.reason, "forced by workflow_dispatch");
  }
  assert.equal(
    decideRelease({ commitsSinceLast: 1, latestTag: "v2.18.0-build.221", force: "true" }).publish,
    true,
    "string true from the workflow input also forces",
  );
});

test("the first release with no earlier tag is not blocked", () => {
  const decision = decideRelease({ commitsSinceLast: 1, latestTag: "" });
  assert.equal(decision.publish, true);
  assert.match(decision.reason, /first release/);
});

test("the run summary states the real waiting count and the decision", () => {
  const skip = summaryText(
    decideRelease({ commitsSinceLast: 2, latestTag: "v2.18.0-build.221" }),
  );
  assert.match(skip, /Commits waiting since the last release: 2/);
  assert.match(skip, /Latest release tag: v2\.18\.0-build\.221/);
  assert.match(skip, /Commits needed to publish: 5/);
  assert.match(skip, /Decision: SKIP/);
  assert.match(skip, /No release is published/);

  const forced = summaryText(
    decideRelease({ commitsSinceLast: 1, latestTag: "v2.18.0-build.221", force: true }),
  );
  assert.match(forced, /Commits waiting since the last release: 1/);
  assert.match(forced, /Forced by workflow_dispatch: yes/);
  assert.match(forced, /Decision: PUBLISH/);
});

test("the CLI writes GitHub outputs and the step summary", () => {
  const dir = mkdtempSync(path.join(tmpdir(), "gh-release-gate-"));
  const output = path.join(dir, "output.txt");
  const summary = path.join(dir, "summary.md");
  writeFileSync(output, "");
  writeFileSync(summary, "");
  const decision = runGate(
    ["--count", "4", "--latest", "v2.18.0-build.221", "--force", "false"],
    { GITHUB_OUTPUT: output, GITHUB_STEP_SUMMARY: summary },
  );
  assert.equal(decision.publish, false);
  assert.match(readFileSync(output, "utf8"), /^publish=false$/m);
  assert.match(readFileSync(output, "utf8"), /^count=4$/m);
  assert.match(readFileSync(output, "utf8"), /^latest=v2\.18\.0-build\.221$/m);
  assert.match(readFileSync(summary, "utf8"), /Commits waiting since the last release: 4/);
  assert.match(readFileSync(summary, "utf8"), /Decision: SKIP/);
  rmSync(dir, { recursive: true, force: true });
});

test("the Release workflow gates the Windows job and keeps prune and force input", () => {
  assert.match(workflow, /workflow_dispatch:\s*\n\s+inputs:\s*\n\s+force:/);
  assert.match(workflow, /type:\s*boolean/);
  assert.match(workflow, /Publish even when fewer than 5 commits are waiting/);

  const gate = jobBlock(workflow, "gate");
  assert.match(gate, /fetch-depth:\s*0/);
  assert.match(gate, /git describe --tags --abbrev=0 --match 'v\*-build\.\*'/);
  assert.match(gate, /git rev-list --count "\$latest\.\.HEAD"/);
  assert.match(gate, /node scripts\/release-gate\.mjs/);
  assert.match(gate, /FORCE_RELEASE: \$\{\{ inputs\.force \}\}/);

  const windows = jobBlock(workflow, "windows-release");
  assert.match(windows, /needs:\s*gate/);
  assert.match(windows, /if:\s*needs\.gate\.outputs\.publish == 'true'/);
  assert.match(windows, /cargo test --locked/);
  assert.match(windows, /cargo build --release --locked/);
  assert.match(windows, /node @pruneArgs/);
  assert.match(windows, /'--keep', '5'/);
  assert.match(windows, /'--protect-tag', "\$env:TAG"/);
  assert.match(windows, /release-fallback:start/);
  assert.match(windows, /'--protect-tag', \$Matches\[1\]/);
  assert.match(workflow, /permissions:\s*\n\s+contents:\s*write/);
  assert.doesNotMatch(workflow, /pull_request:/);
});

test("the Release workflow ignores website, docs and website-test-only pushes but still runs for desktop code", () => {
  const ignored = pushPathsIgnore(workflow);
  assert.ok(ignored.includes("web/**"));
  assert.ok(ignored.includes("docs/**"));
  assert.ok(ignored.includes("*.md"));
  assert.ok(ignored.includes("tests/**"));
  assert.ok(ignored.includes("scripts/stamp-sitemap.mjs"));
  assert.ok(ignored.includes("scripts/bake-release.mjs"));
  assert.ok(ignored.includes("scripts/stamp-sw.mjs"));
  assert.ok(ignored.includes("scripts/stamp-assets.mjs"));
  assert.ok(ignored.includes("scripts/check-supabase-schema.mjs"));
  assert.ok(ignored.includes("ui-check-shots/**"));
  assert.ok(ignored.includes("scripts/compare-refresh.mjs"));
  assert.ok(ignored.includes(".github/workflows/compare-refresh.yml"));
  assert.ok(ignored.includes(".github/workflows/ci.yml"));
  assert.ok(ignored.includes(".github/workflows/web-deploy.yml"));
  assert.ok(ignored.includes(".github/workflows/release.yml"));

  for (const files of [
    ["web/index.html"],
    ["web/css/site.css", "web/js/site.js"],
    ["web/sitemap.xml", "web/sw.js"],
    ["README.md", "CHANGELOG.md"],
    ["docs/release.md"],
    ["tests/site.test.mjs", "tests/web-css.test.mjs"],
    ["scripts/stamp-sitemap.mjs"],
    ["scripts/bake-release.mjs"],
    ["scripts/stamp-sw.mjs"],
    ["scripts/stamp-assets.mjs"],
    ["scripts/check-supabase-schema.mjs"],
    ["ui-check-shots/after/about-1280-dark.png"],
    ["web/help/why-is-my-playtime-wrong.html", "web/sitemap.xml", "web/sw.js", "scripts/stamp-sitemap.mjs"],
    ["scripts/bake-release.mjs", "scripts/stamp-assets.mjs", "scripts/stamp-sw.mjs", "scripts/check-supabase-schema.mjs", "ui-check-shots/after/404-390-light.png"],
    ["web/compare.html", "web/data/compare.json", "web/sw.js"],
    ["scripts/compare-refresh.mjs", ".github/workflows/compare-refresh.yml", "tests/compare-refresh.test.mjs"],
    [".github/workflows/ci.yml"],
    [".github/workflows/web-deploy.yml"],
    ["web/index.html", "docs/release.md", "tests/site.test.mjs"],
    [".github/workflows/release.yml", "tests/release-gate.test.mjs", "README.md"],
  ]) {
    assert.equal(releaseTriggeredFor(files), false, `${files.join(", ")} must not trigger a release`);
  }

  for (const files of [
    ["src/main.rs"],
    ["Cargo.toml"],
    ["Cargo.lock"],
    ["build.rs"],
    ["installer/install.ps1"],
    ["assets/icon.svg"],
    ["scripts/gen_icon.py"],
    ["scripts/update-known-games.py"],
    ["scripts/release-gate.mjs", "scripts/release-notes.mjs", "scripts/prune-releases.mjs"],
    ["web/index.html", "src/main.rs"],
    ["scripts/bake-release.mjs", "scripts/stamp-sw.mjs", "ui-check-shots/after/about-1280-dark.png", "src/main.rs"],
  ]) {
    assert.equal(releaseTriggeredFor(files), true, `${files.join(", ")} must still trigger a release`);
  }

  assert.match(workflow, /^on:\s*\n\s+push:\s*\n\s+branches:\s*\[main\]/m);
  assert.match(workflow, /^\s{2}workflow_dispatch:\s*$/m, "manual force release stays available");
});
