import assert from "node:assert/strict";
import path from "node:path";
import { test } from "node:test";
import { appBinaries, layout, outputDir, parseArgs } from "./portable.mts";
import { root } from "./prepare-sidecar.mts";

const built = new Map(
  ["poimen-server", "poimen-pty-host", "poimen", "agent-scripts"].map((b) => [
    b,
    `/t/release/${b}.exe`,
  ]),
);

test("arguments: --target in both forms, pnpm's --, and errors", () => {
  assert.deepEqual(parseArgs([]), {});
  assert.deepEqual(parseArgs(["--", "--target", "x86_64-pc-windows-msvc"]), {
    target: "x86_64-pc-windows-msvc",
  });
  assert.deepEqual(parseArgs(["--target=aarch64-apple-darwin"]), {
    target: "aarch64-apple-darwin",
  });
  assert.throws(() => parseArgs(["--target"]), /needs a target triple/);
  assert.throws(() => parseArgs(["--zip"]), /unknown argument/);
});

test("the app is poimen-app on stable and the overlay's poimen-rc first on rc", () => {
  assert.deepEqual(appBinaries("stable"), ["poimen-app"]);
  assert.deepEqual(appBinaries("rc"), ["poimen-rc", "poimen-app"]);
});

test("the directory is under dist/portable and names version, target and channel", () => {
  assert.equal(
    outputDir("0.50.0", "x86_64-pc-windows-msvc", "stable"),
    path.join(root, "dist", "portable", "poimen-portable-0.50.0-x86_64-pc-windows-msvc"),
  );
  assert.match(
    outputDir("0.50.0", "x86_64-unknown-linux-gnu", "rc"),
    /poimen-rc-portable-0\.50\.0-/,
  );
});

test("a Windows layout puts the app and the four binaries side by side with plain .exe names", () => {
  assert.deepEqual(
    layout(
      "/t/release/poimen-app.exe",
      "poimen-app.exe",
      built,
      "x86_64-pc-windows-msvc",
      "stable",
    ),
    [
      { from: "/t/release/poimen-app.exe", name: "poimen-app.exe" },
      { from: "/t/release/poimen-server.exe", name: "poimen-server.exe" },
      { from: "/t/release/poimen-pty-host.exe", name: "poimen-pty-host.exe" },
      { from: "/t/release/poimen.exe", name: "poimen.exe" },
      { from: "/t/release/agent-scripts.exe", name: "agent-scripts.exe" },
    ],
  );
});

test("an rc layout uses the rc names the RC app and server look for", () => {
  const names = layout(
    "/t/release/poimen-app",
    "poimen-rc",
    built,
    "x86_64-unknown-linux-gnu",
    "rc",
  ).map((f) => f.name);
  assert.deepEqual(names, [
    "poimen-rc",
    "poimen-server-rc",
    "poimen-pty-host-rc",
    "poimen-cli-rc",
    "agent-scripts-rc",
  ]);
});
