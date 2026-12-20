import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

// Read as text: the ratchets job runs without node_modules, so no YAML parser (#2367).
const workflow = readFileSync(new URL("../.github/workflows/codeql.yml", import.meta.url), "utf8");
const code = workflow
  .split("\n")
  .filter((line) => !line.trim().startsWith("#"))
  .join("\n");

function rustPaths() {
  const line = workflow.match(/^\s*RUST_PATHS:\s*'([^']+)'\s*$/m);
  assert.ok(line, "codeql.yml sets RUST_PATHS in single quotes");
  return new RegExp(line[1]);
}

test("push, schedule and workflow_dispatch stay triggers, so they analyze all languages (#2367)", () => {
  const on = workflow.match(/^on:\n((?:[ #].*\n|\n)*)/m);
  assert.ok(on, "codeql.yml has an on: block");
  for (const trigger of ["push", "pull_request", "schedule", "workflow_dispatch"]) {
    assert.match(on[1], new RegExp(`^  ${trigger}:`, "m"), `trigger ${trigger}`);
  }
  // Only a pull request narrows the list.
  assert.match(workflow, /if \[ "\$EVENT" = pull_request \]; then/);
  assert.match(workflow, /EVENT: \$\{\{ github\.event_name \}\}/);
});

test("a pull request reads its own files, not a diff against the moved base (#2367)", () => {
  assert.match(workflow, /gh api --paginate "repos\/\$REPO\/pulls\/\$PR\/files"/);
  assert.doesNotMatch(code, /pull_request\.base\.sha/);
});

test("the Rust paths cover sources, build inputs and this workflow (#2367)", () => {
  const rust = rustPaths();
  for (const path of [
    "src-tauri/Cargo.lock",
    "src-tauri/Cargo.toml",
    "src-tauri/crates/poimen-server/src/lib.rs",
    "mobile/src-tauri/src/lib.rs",
    "mobile/src-tauri/Cargo.toml",
    "rust-toolchain.toml",
    ".github/workflows/codeql.yml",
  ]) {
    assert.match(path, rust, path);
  }
});

test("frontend, docs, site, e2e and other workflows do not run the Rust analysis (#2367)", () => {
  const rust = rustPaths();
  for (const path of [
    "src/app/app.ts",
    "docs/agents/ci-and-releases.md",
    "site/src/content/docs/index.mdx",
    "e2e/app.spec.ts",
    ".github/workflows/ci.yml",
    ".github/workflows/release.yml",
    "package.json",
    "scripts/changed-paths.json",
    "mobile/src/main.ts",
  ]) {
    assert.doesNotMatch(path, rust, path);
  }
});

test("the matrix comes from the languages job; job id and categories stay (#2367)", () => {
  assert.match(workflow, /^  analyze:\n/m);
  assert.match(workflow, /needs: languages/);
  assert.match(workflow, /language: \$\{\{ fromJSON\(needs\.languages\.outputs\.list\) \}\}/);
  assert.match(workflow, /category: \/language:\$\{\{ matrix\.language \}\}/);
  assert.match(workflow, /list='\["javascript-typescript","rust","actions"\]'/);
  assert.match(workflow, /list='\["javascript-typescript","actions"\]'/);
});
