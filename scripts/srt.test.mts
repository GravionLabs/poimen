import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { bunArgs, ENTRY } from "./build-srt.mts";
import { pack } from "./package-srt.mts";
import { pinnedVersion, smoke } from "./smoke-srt.mts";

test("srt never loads bunfig.toml or .env of the directory it starts in", () => {
  const args = bunArgs("linux-x64", "out");
  assert.ok(args.includes("--no-compile-autoload-bunfig"));
  assert.ok(args.includes("--no-compile-autoload-dotenv"));
});

test("srt is built from poimen's entry, which reports refused hosts", () => {
  assert.equal(ENTRY, "scripts/srt/entry.mjs");
  assert.ok(bunArgs("linux-x64", "out").includes(ENTRY));
});

test("there is no srt build for Windows", () => {
  assert.throws(() => bunArgs("windows-x64", "out"), /no srt build/);
});

test("the srt version is pinned exactly", () => {
  assert.match(pinnedVersion(), /^\d+\.\d+\.\d+$/);
});

test(
  "the asset holds srt and both license texts, and the smoke test refuses another version",
  { skip: process.platform === "win32" },
  () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "srt-test-"));
    try {
      const srt = path.join(dir, "built");
      fs.writeFileSync(srt, "#!/bin/sh\necho 1.4.5\n", { mode: 0o755 });
      fs.writeFileSync(path.join(dir, "LICENSE"), "Apache");
      const asset = path.join(dir, "dist/srt-linux-x64.tar.gz");
      pack(srt, asset, "MIT", path.join(dir, "LICENSE"));
      const listing = execFileSync("tar", ["-tzf", asset], { encoding: "utf8" });
      assert.deepEqual(listing.trim().split("\n"), ["srt", "LICENSE-srt", "LICENSE-bun.md"]);
      assert.throws(() => smoke(asset, "0.0.83"), /expected 0\.0\.83/);
      smoke(asset, "1.4.5");
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  },
);
