import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { bunArgs } from "./build-srt.mts";
import { pinnedVersion, smoke } from "./smoke-srt.mts";

const json = (file: string) =>
  JSON.parse(fs.readFileSync(new URL(`../${file}`, import.meta.url), "utf8"));

test("srt never loads bunfig.toml or .env of the directory it starts in", () => {
  const args = bunArgs("x86_64-unknown-linux-musl", "out");
  assert.ok(args.includes("--no-compile-autoload-bunfig"));
  assert.ok(args.includes("--no-compile-autoload-dotenv"));
});

test("there is no srt build for Windows", () => {
  assert.throws(() => bunArgs("x86_64-pc-windows-msvc", "out"), /no srt build/);
});

test("the srt version is pinned exactly", () => {
  assert.match(pinnedVersion(), /^\d+\.\d+\.\d+$/);
});

// The overlays replace the externalBin array of the config before them, so they have to repeat it.
for (const [overlay, base, name] of [
  ["tauri.srt.conf.json", "tauri.bundle.conf.json", "binaries/srt"],
  ["tauri.srt.rc.conf.json", "tauri.rc.conf.json", "binaries/srt-rc"],
]) {
  test(`${overlay} adds only srt to the sidecars of ${base}`, () => {
    assert.deepEqual(json(`src-tauri/${overlay}`).bundle.externalBin, [
      ...json(`src-tauri/${base}`).bundle.externalBin,
      name,
    ]);
  });
}

test(
  "the smoke test refuses a binary that prints another version",
  { skip: process.platform === "win32" },
  () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "srt-test-"));
    try {
      const srt = path.join(dir, "srt");
      fs.writeFileSync(srt, "#!/bin/sh\necho 1.4.5\n", { mode: 0o755 });
      assert.throws(() => smoke(srt, "srt", "0.0.83"), /expected 0\.0\.83/);
      smoke(srt, "srt", "1.4.5");
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  },
);
