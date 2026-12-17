import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

// The config is JSON5 with comments; the rules below read it as text with the comment lines removed.
const config = readFileSync(new URL("../.github/renovate.json5", import.meta.url), "utf8")
  .split("\n")
  .filter((line) => !line.trim().startsWith("//"))
  .join("\n");

test("no base branch of its own: the release-next preset targets release/next (#1253)", () => {
  assert.doesNotMatch(config, /baseBranch(es|Patterns)\s*:/);
  assert.match(config, /"github>GravionLabs\/ci:release-next"/);
});

test("the copies for other repositories under .agents/ are left alone (#1253)", () => {
  const ignorePaths = config.match(/ignorePaths\s*:\s*\[([^\]]*)\]/);
  assert.ok(ignorePaths, "ignorePaths is set");
  assert.match(ignorePaths[1], /"\.agents\/\*\*"/);
});

test("no groupName of its own: a later rule would split the group of the preset", () => {
  assert.doesNotMatch(config, /groupName\s*:/);
});
