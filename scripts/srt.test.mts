import assert from "node:assert/strict";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { bunArgs } from "./build-srt.mts";
import { find, pinnedVersion, smoke } from "./smoke-srt.mts";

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

// Tauri applies bundle.macOS.entitlements to all it signs, so on macOS srt is not a sidecar: it is signed
// with them before the build and copied in as a plain file, which Tauri leaves as it is.
for (const [overlay, name] of [
  ["tauri.srt.macos.conf.json", "srt"],
  ["tauri.srt.macos.rc.conf.json", "srt-rc"],
]) {
  test(`${overlay} copies ${name} into the app and gives nothing entitlements`, () => {
    assert.deepEqual(json(`src-tauri/${overlay}`).bundle, {
      macOS: {
        files: { [`MacOS/${name}`]: `binaries/${name}-aarch64-apple-darwin` },
      },
    });
  });
}

test(
  "the smoke test does not search behind a symlink",
  { skip: process.platform === "win32" },
  () => {
    const dir = fs.mkdtempSync(path.join(os.tmpdir(), "srt-test-"));
    try {
      for (const sub of ["mount/Poimen.app", "Applications"]) {
        fs.mkdirSync(path.join(dir, sub), { recursive: true });
        fs.writeFileSync(path.join(dir, sub, "srt"), "");
      }
      fs.symlinkSync(path.join(dir, "Applications"), path.join(dir, "mount/Applications"));
      assert.deepEqual(find(path.join(dir, "mount"), "srt"), [
        path.join(dir, "mount/Poimen.app/srt"),
      ]);
    } finally {
      fs.rmSync(dir, { recursive: true, force: true });
    }
  },
);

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
