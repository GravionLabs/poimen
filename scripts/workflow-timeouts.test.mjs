import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

// Every job of every workflow sets `timeout-minutes`, so a hung job fails within a limit instead of running into
// GitHub's six-hour default (#2300). A reusable-workflow call (`uses:` at job level) cannot set it and is skipped:
// the called workflow carries its own timeouts. The workflows are read as text: this job runs without node_modules.
const workflowsDir = fileURLToPath(new URL("../.github/workflows/", import.meta.url));

// The names of the jobs of one workflow text that have neither `timeout-minutes` nor a reusable-workflow `uses`.
export function jobsWithoutTimeout(text) {
  const missing = [];
  let job = null;
  let hasTimeout = false;
  let isCall = false;
  const finish = () => {
    if (job !== null && !hasTimeout && !isCall) missing.push(job);
  };
  const lines = text.split("\n");
  const start = lines.findIndex((line) => line === "jobs:");
  if (start === -1) return missing;
  for (const line of lines.slice(start + 1)) {
    // A top-level key (not a comment) ends the jobs section.
    if (/^\S/.test(line) && !line.startsWith("#")) break;
    const header = /^ {2}([A-Za-z0-9_-]+):\s*$/.exec(line);
    if (header) {
      finish();
      job = header[1];
      hasTimeout = false;
      isCall = false;
      continue;
    }
    if (job === null) continue;
    if (/^ {4}timeout-minutes:\s*\S/.test(line)) hasTimeout = true;
    if (/^ {4}uses:/.test(line)) isCall = true;
  }
  finish();
  return missing;
}

test("a job without timeout-minutes is reported, a reusable-workflow call is not", () => {
  const sample = [
    "name: Sample",
    "jobs:",
    "  # a comment between jobs",
    "  build:",
    "    runs-on: ubuntu-24.04",
    "    steps:",
    "      - run: echo hi",
    "  bounded:",
    "    runs-on: ubuntu-24.04",
    "    timeout-minutes: 5",
    "  called:",
    "    uses: ./.github/workflows/ci.yml",
    "",
  ].join("\n");
  assert.deepEqual(jobsWithoutTimeout(sample), ["build"]);
});

test("every workflow of .github/workflows sets timeout-minutes on each job", () => {
  const files = readdirSync(workflowsDir).filter((file) => /\.ya?ml$/.test(file));
  assert.ok(files.length > 0, "no workflow found");
  for (const file of files) {
    const text = readFileSync(join(workflowsDir, file), "utf8");
    assert.deepEqual(jobsWithoutTimeout(text), [], `${file} has a job without timeout-minutes`);
  }
});
