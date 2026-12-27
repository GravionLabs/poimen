#!/usr/bin/env node
// Writes one released version into the manifests (#2284; before, sed lines of release.yml):
// [workspace.package] of src-tauri/Cargo.toml (inherited by the app and the poimen-* crates), every poimen* entry of
// src-tauri/Cargo.lock, and the first "version" of package.json and src-tauri/tauri.conf.json.
// release.yml runs it through release-stamp.mjs for a stable release (the build jobs and the release commit on main)
// and through release-carry.mjs on release/next, so a poimen* crate added
// there after the release gets the released version in the lock and the release PR has no version drift on its merge ref.
// Usage: node scripts/release-set-version.mjs <x.y.z> [root]
import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

export const FILES = {
  cargoToml: "src-tauri/Cargo.toml",
  cargoLock: "src-tauri/Cargo.lock",
  packageJson: "package.json",
  tauriConf: "src-tauri/tauri.conf.json",
};

// A checkout on a Windows runner has CRLF lines; the group keeps the \r.
const VERSION_LINE = /^version = "[^"]*"(\r?)$/;

// The version of [workspace.package]; other sections keep theirs.
export function setWorkspaceVersion(cargoToml, version) {
  let inWorkspacePackage = false;
  return cargoToml
    .split("\n")
    .map((line) => {
      if (line.startsWith("[")) inWorkspacePackage = line.trim() === "[workspace.package]";
      return inWorkspacePackage ? line.replace(VERSION_LINE, `version = "${version}"$1`) : line;
    })
    .join("\n");
}

// The version line right after every `name = "poimen"` or `name = "poimen-…"` of the lock.
export function setLockVersions(cargoLock, version) {
  const lines = cargoLock.split("\n");
  for (let i = 0; i < lines.length - 1; i++) {
    if (/^name = "poimen(-[a-z]+)*"\r?$/.test(lines[i])) {
      lines[i + 1] = lines[i + 1].replace(VERSION_LINE, `version = "${version}"$1`);
    }
  }
  return lines.join("\n");
}

// The first "version" of a JSON manifest, keeping its formatting.
export function setJsonVersion(json, version) {
  return json.replace(/"version": "[^"]*"/, `"version": "${version}"`);
}

export function setVersion(root, version) {
  if (!/^[0-9]+\.[0-9]+\.[0-9]+$/.test(version ?? ""))
    throw new Error(`unexpected version: ${version}`);
  const edit = (path, change) => {
    const file = join(root, path);
    writeFileSync(file, change(readFileSync(file, "utf8"), version));
  };
  edit(FILES.cargoToml, setWorkspaceVersion);
  edit(FILES.cargoLock, setLockVersions);
  edit(FILES.packageJson, setJsonVersion);
  edit(FILES.tauriConf, setJsonVersion);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    setVersion(process.argv[3] ?? process.cwd(), process.argv[2]);
  } catch (error) {
    console.error(error.message);
    process.exit(1);
  }
}
