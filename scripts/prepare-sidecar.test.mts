import assert from "node:assert/strict";
import { test } from "node:test";
import { channelOf, exeSuffix, parseArgs, sidecars } from "./prepare-sidecar.mts";

test("the channel defaults to stable and refuses unknown values", () => {
  assert.equal(channelOf(undefined), "stable");
  assert.equal(channelOf(""), "stable");
  assert.equal(channelOf("rc"), "rc");
  assert.throws(() => channelOf("beta"), /stable or rc, not 'beta'/);
});

test("the stable names are the plain binary names", () => {
  assert.deepEqual(
    sidecars("stable").map((s) => s.name),
    ["poimen-server", "poimen-pty-host", "poimen", "agent-scripts"],
  );
});

test("the rc names match tauri.rc.conf.json, the CLI is poimen-cli-rc", () => {
  assert.deepEqual(
    sidecars("rc").map((s) => [s.built, s.name]),
    [
      ["poimen-server", "poimen-server-rc"],
      ["poimen-pty-host", "poimen-pty-host-rc"],
      ["poimen", "poimen-cli-rc"],
      ["agent-scripts", "agent-scripts-rc"],
    ],
  );
});

test("only Windows targets get .exe", () => {
  assert.equal(exeSuffix("x86_64-pc-windows-msvc"), ".exe");
  assert.equal(exeSuffix("aarch64-apple-darwin"), "");
  assert.equal(exeSuffix("x86_64-unknown-linux-gnu"), "");
});

test("arguments: target, --dev, nothing, and errors", () => {
  assert.deepEqual(parseArgs([]), { dev: false, target: undefined });
  assert.deepEqual(parseArgs(["x86_64-pc-windows-msvc"]), {
    dev: false,
    target: "x86_64-pc-windows-msvc",
  });
  assert.deepEqual(parseArgs(["--", "--dev"]), { dev: true });
  assert.throws(() => parseArgs(["--release"]), /unknown option/);
  assert.throws(() => parseArgs(["a", "b"]), /usage/);
});
