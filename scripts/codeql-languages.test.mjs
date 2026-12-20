import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { chmodSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { delimiter, join } from "node:path";
import { test } from "node:test";

// The `languages` job of codeql.yml leaves the Rust analysis out of a pull request without Rust changes (#2367). A
// too narrow pattern or a wrong condition drops the analysis silently, so the job's script runs here with a `gh` that
// prints a given file list. The workflow is read as text: this job runs without node_modules.
const workflow = readFileSync(new URL("../.github/workflows/codeql.yml", import.meta.url), "utf8");

const ALL = ["javascript-typescript", "rust", "actions"];
const NO_RUST = ["javascript-typescript", "actions"];

const rustPaths = /^ +RUST_PATHS: '(.*)'$/m.exec(workflow)?.[1];

// The `run: |` block of the `select` step, without its indentation.
function selectScript() {
  const lines = workflow.split("\n");
  const start = lines.indexOf("        run: |", lines.indexOf("      - id: select"));
  const script = [];
  for (const line of lines.slice(start + 1)) {
    if (line !== "" && !line.startsWith(" ".repeat(10))) break;
    script.push(line.slice(10));
  }
  return script.join("\n");
}

// Runs the script of the job like the runner does (`bash -e`) and returns the languages it outputs.
function languages(event, files = [], ghExit = 0) {
  const dir = mkdtempSync(join(tmpdir(), "codeql-languages-"));
  try {
    writeFileSync(join(dir, "files"), files.map((file) => `${file}\n`).join(""));
    writeFileSync(join(dir, "gh"), `#!/bin/sh\ncat "$(dirname "$0")/files"\nexit ${ghExit}\n`);
    chmodSync(join(dir, "gh"), 0o755);
    const output = join(dir, "output");
    execFileSync("bash", ["-e", "-c", selectScript()], {
      env: {
        PATH: `${dir}${delimiter}${process.env.PATH}`,
        EVENT: event,
        REPO: "owner/repo",
        PR: "1",
        RUST_PATHS: rustPaths,
        GITHUB_OUTPUT: output,
      },
      stdio: "pipe",
    });
    return JSON.parse(/^list=(.*)$/m.exec(readFileSync(output, "utf8"))[1]);
  } finally {
    rmSync(dir, { recursive: true, force: true });
  }
}

test("push, schedule and workflow_dispatch stay triggers", () => {
  const triggers = workflow.slice(
    workflow.indexOf("\non:\n"),
    workflow.indexOf("\npermissions:\n"),
  );
  for (const trigger of ["push", "pull_request", "schedule", "workflow_dispatch"]) {
    assert.match(triggers, new RegExp(`^  ${trigger}:`, "m"));
  }
});

test("every event but a pull request analyzes all languages", () => {
  for (const event of ["push", "schedule", "workflow_dispatch"]) {
    assert.deepEqual(languages(event), ALL, event);
  }
});

test("a pull request with a Rust source or build input analyzes Rust", () => {
  for (const file of [
    "src-tauri/crates/poimen-core/src/lib.rs",
    "src-tauri/Cargo.lock",
    "src-tauri/tauri.conf.json",
    "mobile/src-tauri/Cargo.toml",
    "rust-toolchain.toml",
    ".github/workflows/codeql.yml",
    "scripts/codec-share/src/main.rs",
    "scripts/codec-share/Cargo.toml",
  ]) {
    assert.deepEqual(languages("pull_request", ["README.md", file]), ALL, file);
  }
});

test("a pull request without Rust changes skips the Rust analysis", () => {
  const files = [
    "src/app/app.ts",
    "src/app/deliver/fixtures/result.json",
    "docs/agents/tests.md",
    "site/astro.config.mjs",
    "e2e/smoke.spec.ts",
    ".github/workflows/ci.yml",
    ".github/workflows/release.yml",
    "package.json",
    "scripts/changed-paths.json",
  ];
  assert.deepEqual(languages("pull_request", files), NO_RUST);
});

test("a pull request whose files cannot be read analyzes all languages", () => {
  // Part of a list without Rust, then a failure: it must not decide.
  assert.deepEqual(languages("pull_request", ["README.md"], 1), ALL);
});

test("the analyze job takes its languages from the languages job", () => {
  assert.match(workflow, /^    needs: languages$/m);
  assert.match(workflow, /language: \$\{\{ fromJSON\(needs\.languages\.outputs\.list\) \}\}/);
  assert.match(workflow, /category: \/language:\$\{\{ matrix\.language \}\}/);
});
