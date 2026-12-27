#!/usr/bin/env node
// Writes a stable version into a checkout: the manifests (release-set-version.mjs) and the protocol of this release in
// the table of the previous-release test (poimen-server/tests/it/previous_release.rs). release.yml runs it in every
// build job, so the binaries report the released version, and as the `version-command` of gh-release, which commits
// the same files onto the built commit, together with the changelog.
// Usage: node scripts/release-stamp.mjs <x.y.z> [root]
import { readFileSync, writeFileSync } from "node:fs";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import { TABLE } from "./release-carry.mjs";
import { setVersion } from "./release-set-version.mjs";

export const PROTOCOL = "src-tauri/crates/poimen-protocol/src/lib.rs";

export function stamp(root, version) {
  const source = readFileSync(join(root, PROTOCOL), "utf8");
  const protocol = /^pub const PROTOCOL_VERSION: u32 = ([0-9]+);\r?$/m.exec(source)?.[1];
  if (!protocol) throw new Error("no PROTOCOL_VERSION found");
  setVersion(root, version);
  const file = join(root, TABLE);
  const table = JSON.parse(readFileSync(file, "utf8"));
  table[`v${version}`] = Number(protocol);
  writeFileSync(file, `${JSON.stringify(table, null, 2)}\n`);
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    stamp(process.argv[3] ?? process.cwd(), process.argv[2]);
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}
