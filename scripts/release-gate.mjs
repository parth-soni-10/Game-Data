#!/usr/bin/env node
// Release gate: publish a Game Hours release only when 5 or more commits have
// landed on main since the last release tag. workflow_dispatch with force=true
// skips the count so an urgent one-commit fix can still ship.
import { appendFileSync } from "node:fs";
import { fileURLToPath } from "node:url";
import path from "node:path";

export const MIN_COMMITS = 5;

// Pure decision used by the workflow and by tests.
export function decideRelease({
  commitsSinceLast = 0,
  latestTag = "",
  force = false,
  minimum = MIN_COMMITS,
} = {}) {
  const numeric = Number(commitsSinceLast);
  const count = Number.isFinite(numeric) ? Math.max(0, Math.trunc(numeric)) : 0;
  const forced = force === true || String(force).trim().toLowerCase() === "true";
  const tag = String(latestTag || "").trim();
  const min = Math.max(1, Math.trunc(Number(minimum) || MIN_COMMITS));
  if (forced) {
    return {
      publish: true,
      forced: true,
      count,
      minimum: min,
      latestTag: tag,
      reason: "forced by workflow_dispatch",
    };
  }
  if (!tag) {
    return {
      publish: true,
      forced: false,
      count,
      minimum: min,
      latestTag: tag,
      reason: "no earlier release tag, this is the first release",
    };
  }
  if (count >= min) {
    return {
      publish: true,
      forced: false,
      count,
      minimum: min,
      latestTag: tag,
      reason: `${count} commits since ${tag}, minimum is ${min}`,
    };
  }
  return {
    publish: false,
    forced: false,
    count,
    minimum: min,
    latestTag: tag,
    reason: `${count} commits since ${tag}, under the minimum of ${min}`,
  };
}

// Text for the GitHub Actions run summary.
export function summaryText(decision) {
  return [
    "## Release gate",
    "",
    `- Latest release tag: ${decision.latestTag || "(none)"}`,
    `- Commits waiting since the last release: ${decision.count}`,
    `- Commits needed to publish: ${decision.minimum}`,
    `- Forced by workflow_dispatch: ${decision.forced ? "yes" : "no"}`,
    `- Decision: ${decision.publish ? "PUBLISH" : "SKIP"}`,
    `- Reason: ${decision.reason}`,
    "",
    decision.publish
      ? "The Windows release job will run and publish this build."
      : "No release is published. The run ends green. Use workflow_dispatch with force=true to ship an urgent fix.",
    "",
  ].join("\n");
}

function parseArgs(argv) {
  const options = { count: 0, latest: "", force: false };
  for (let i = 0; i < argv.length; i += 1) {
    const arg = argv[i];
    if (arg === "--count") options.count = argv[++i] ?? "0";
    else if (arg === "--latest") options.latest = argv[++i] ?? "";
    else if (arg === "--force") options.force = argv[++i] ?? "false";
  }
  return options;
}

// CLI entry: writes step outputs and the run summary, and prints the summary.
export function runGate(argv = process.argv.slice(2), env = process.env) {
  const options = parseArgs(argv);
  const decision = decideRelease({
    commitsSinceLast: options.count,
    latestTag: options.latest,
    force: options.force,
  });
  const summary = summaryText(decision);
  const outputs = [
    `publish=${decision.publish}`,
    `count=${decision.count}`,
    `latest=${decision.latestTag}`,
    "",
  ].join("\n");
  if (env.GITHUB_OUTPUT) appendFileSync(env.GITHUB_OUTPUT, outputs);
  if (env.GITHUB_STEP_SUMMARY) appendFileSync(env.GITHUB_STEP_SUMMARY, summary);
  process.stdout.write(summary);
  return decision;
}

if (process.argv[1] && fileURLToPath(import.meta.url) === path.resolve(process.argv[1])) {
  runGate();
}
