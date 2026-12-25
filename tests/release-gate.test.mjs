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
