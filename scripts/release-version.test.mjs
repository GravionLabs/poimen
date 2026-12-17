import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

// The release job writes one version into every poimen* crate of src-tauri/Cargo.lock and into the workspace
// (#477 #620 #1197 #1251 #2064). A stale lock makes a --locked release job fail, so the drift is checked here on
// the static files: cargo would rewrite a stale lock and hide it.
const root = fileURLToPath(new URL("../", import.meta.url));
const readRepo = (path) => readFileSync(join(root, path), "utf8");

// The version of [workspace.package] in Cargo.toml.
function workspaceVersion(cargoToml) {
  let inWorkspacePackage = false;
  for (const line of cargoToml.split("\n")) {
    if (line.startsWith("[")) inWorkspacePackage = line.trim() === "[workspace.package]";
    const match = inWorkspacePackage && line.match(/^version = "([^"]*)"/);
    if (match) return match[1];
  }
  return undefined;
}

// The name and version of every [[package]] entry of Cargo.lock named poimen or poimen-*.
function poimenPackages(cargoLock) {
  const packages = [];
  for (const block of cargoLock.split(/^\[\[package\]\]$/m).slice(1)) {
    const name = block.match(/^name = "([^"]*)"$/m)?.[1];
    const version = block.match(/^version = "([^"]*)"$/m)?.[1];
    if (name === "poimen" || name?.startsWith("poimen-")) packages.push({ name, version });
  }
  return packages;
}

// The poimen* entries whose version is not the workspace version.
function drift(cargoToml, cargoLock) {
  const expected = workspaceVersion(cargoToml);
  return poimenPackages(cargoLock).filter((pkg) => pkg.version !== expected);
}

test("a poimen* entry at another version than the workspace is reported by name", () => {
  const cargoToml = `[package]\nname = "x"\nversion = "9.9.9"\n\n[workspace.package]\nversion = "0.2.0"\nedition = "2024"\n`;
  const cargoLock = [
    "version = 4",
    "",
    "[[package]]",
    'name = "poimen"',
    'version = "0.2.0"',
    "",
    "[[package]]",
    'name = "poimen-core"',
    'version = "0.1.0"',
    "",
    "[[package]]",
    'name = "poimen-link"',
    'version = "0.2.0"',
    "",
    "[[package]]",
    'name = "poimenx"',
    'version = "0.1.0"',
    "",
    "[[package]]",
    'name = "serde"',
    'version = "0.1.0"',
    "",
  ].join("\n");
  assert.deepEqual(drift(cargoToml, cargoLock), [{ name: "poimen-core", version: "0.1.0" }]);
});

test("a lock with every poimen* entry at the workspace version has no drift", () => {
  const cargoToml = `[workspace.package]\nversion = "1.2.3"\n`;
  const cargoLock = `[[package]]\nname = "poimen-server"\nversion = "1.2.3"\n\n[[package]]\nname = "poimen"\nversion = "1.2.3"\n`;
  assert.deepEqual(drift(cargoToml, cargoLock), []);
});

test("the real Cargo.lock carries the workspace version in every poimen* entry", () => {
  const cargoToml = readRepo("src-tauri/Cargo.toml");
  const cargoLock = readRepo("src-tauri/Cargo.lock");
  assert.ok(workspaceVersion(cargoToml), "[workspace.package] has a version");
  assert.ok(poimenPackages(cargoLock).length > 0, "the lock has poimen* entries");
  assert.deepEqual(drift(cargoToml, cargoLock), []);
});

test("the version sed lines of release.yml rewrite the workspace and every poimen* entry", () => {
  const workflow = readRepo(".github/workflows/release.yml");
  const sedLines = workflow
    .split("\n")
    .map((line) => line.trim())
    .filter((line) => line.startsWith("sed -i -E "));
  assert.ok(
    sedLines.some((line) => line.includes("src-tauri/Cargo.lock")),
    "release.yml rewrites Cargo.lock",
  );
  assert.ok(
    sedLines.some((line) => line.includes("src-tauri/Cargo.toml")),
    "release.yml rewrites Cargo.toml",
  );

  const scratch = mkdtempSync(join(tmpdir(), "scratch."));
  try {
    for (const path of [
      "src-tauri/Cargo.toml",
      "src-tauri/Cargo.lock",
      "src-tauri/tauri.conf.json",
      "package.json",
    ]) {
      mkdirSync(join(scratch, dirname(path)), { recursive: true });
      writeFileSync(join(scratch, path), readRepo(path));
    }
    execFileSync("bash", ["-c", ["set -euo pipefail", ...sedLines].join("\n")], {
      cwd: scratch,
      env: { ...process.env, VERSION: "9.9.9" },
    });
    const cargoToml = readFileSync(join(scratch, "src-tauri/Cargo.toml"), "utf8");
    const cargoLock = readFileSync(join(scratch, "src-tauri/Cargo.lock"), "utf8");
    assert.equal(workspaceVersion(cargoToml), "9.9.9");
    assert.ok(poimenPackages(cargoLock).length > 0, "the lock has poimen* entries");
    assert.deepEqual(drift(cargoToml, cargoLock), []);
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});
