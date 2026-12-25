// Runs scripts/server-load.mjs against the throwaway server it starts (`pnpm load:test`). It needs the built
// binaries: POIMEN_SERVER_BIN, else the release or the debug build of this checkout.
import assert from "node:assert/strict";
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { parseArgs, percentile, PRINTER } from "./server-load.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));
const script = path.join(here, "server-load.mjs");

function serverBin() {
  if (process.env.POIMEN_SERVER_BIN) return path.resolve(process.env.POIMEN_SERVER_BIN);
  const metadata = execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], {
    cwd: path.join(here, "..", "src-tauri"),
    encoding: "utf8",
    maxBuffer: 1 << 26,
  });
  const target = JSON.parse(metadata).target_directory;
  const found = ["release", "debug"]
    .map((profile) => path.join(target, profile, "poimen-server"))
    .find((bin) => fs.existsSync(bin));
  assert.ok(found, "build first: cargo build -p poimen-server -p poimen-pty-host");
  return found;
}

/** A temporary directory for one test, gone after it. */
function tempDir(t) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "load-test-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  return dir;
}

/** A server someone else runs: counts the connections it gets. */
async function foreignServer(t) {
  const socket = path.join(tempDir(t), "server.sock");
  const seen = { socket, connections: 0 };
  const server = net.createServer((conn) => {
    seen.connections += 1;
    conn.destroy();
  });
  await new Promise((r) => server.listen(socket, r));
  t.after(() => server.close());
  return seen;
}

/** The processes started below `dir`: their HOME names it. */
function processesBelow(dir) {
  return fs.readdirSync("/proc").flatMap((entry) => {
    try {
      const environ = fs.readFileSync(`/proc/${entry}/environ`, "utf8").split("\0");
      if (!environ.some((v) => v.startsWith(`HOME=${dir}/`))) return [];
      return [fs.readFileSync(`/proc/${entry}/comm`, "utf8").trim()];
    } catch {
      return [];
    }
  });
}

/** Starts the script with `tmp` as its temporary directory. */
function start(tmp, args, env = {}) {
  const child = spawn(process.execPath, [script, ...args], {
    env: { ...process.env, ...env, TMPDIR: tmp },
    stdio: ["ignore", "pipe", "pipe"],
  });
  const out = { stdout: "", stderr: "" };
  child.stdout.on("data", (d) => (out.stdout += d));
  child.stderr.on("data", (d) => (out.stderr += d));
  const done = new Promise((r) => child.on("close", (code) => r({ code, ...out })));
  return { child, done };
}

function assertNothingLeft(tmp) {
  assert.deepEqual(processesBelow(tmp), []);
  assert.deepEqual(fs.readdirSync(tmp), []);
}

test("a run with three terminals prints the measurement and leaves nothing behind", async (t) => {
  const tmp = tempDir(t);
  const foreign = await foreignServer(t);
  const args = ["--terminals", "3", "--rate", "5", "--fill", "200", "--inputs", "30"];
  const { code, stdout, stderr } = await start(
    tmp,
    [...args, "--settle", "0", "--server", serverBin()],
    { POIMEN_SOCKET: foreign.socket },
  ).done;
  assert.equal(code, 0, stderr);
  const result = JSON.parse(stdout);
  assert.deepEqual(Object.keys(result), [
    "date",
    "commit",
    "version",
    "machine",
    "terminals",
    "linesPerSecond",
    "fillLines",
    "allRunningSeconds",
    "memory",
    "input",
    "adoption",
  ]);
  assert.equal(result.terminals, 3);
  assert.equal(result.linesPerSecond, 5);
  assert.equal(result.fillLines, 200);
  assert.ok(result.allRunningSeconds > 0);
  assert.equal(result.memory.hosts, 3);
  for (const name of ["serverRssBytes", "hostsRssBytes", "hostsPssBytes"]) {
    assert.ok(result.memory[name] > 1_000_000, `${name}: ${result.memory[name]}`);
  }
  assert.equal(result.input.samples, 30);
  assert.equal(result.input.renames, 3);
  assert.ok(result.input.medianMs > 0);
  assert.ok(result.input.medianMs <= result.input.p99Ms);
  assert.ok(result.input.p99Ms <= result.input.maxMs);
  const { seconds, ...adoption } = result.adoption;
  assert.ok(seconds > 0);
  assert.deepEqual(adoption, { adopted: 3, lost: 0, hostsBefore: 3, hostsAfter: 3 });
  assert.equal(foreign.connections, 0);
  assertNothingLeft(tmp);
});

test("an interrupted run ends its server and every host", async (t) => {
  const tmp = tempDir(t);
  const args = ["--terminals", "3", "--fill", "10", "--inputs", "1000000", "--settle", "0"];
  const run = start(tmp, [...args, "--server", serverBin()]);
  t.after(() => run.child.kill("SIGKILL"));
  const hosts = () => processesBelow(tmp).filter((c) => c.startsWith("poimen-pty-host")).length;
  const deadline = Date.now() + 60_000;
  while (hosts() < 3) {
    assert.ok(Date.now() < deadline && run.child.exitCode === null, "the hosts did not start");
    await new Promise((r) => setTimeout(r, 20));
  }
  run.child.kill("SIGTERM");
  const { code, stderr } = await run.done;
  assert.equal(code, 143, stderr);
  assertNothingLeft(tmp);
});

test("a server that does not start fails the run and leaves no directory", async (t) => {
  const tmp = tempDir(t);
  const bin = tempDir(t);
  for (const name of ["poimen-server", "poimen-pty-host"]) {
    fs.writeFileSync(path.join(bin, name), "#!/bin/sh\necho broken >&2\nexit 1\n", { mode: 0o755 });
  }
  const { code, stderr } = await start(tmp, ["--server", path.join(bin, "poimen-server")]).done;
  assert.equal(code, 1);
  assert.match(stderr, /the server ended at its start: broken/);
  assertNothingLeft(tmp);
});

test("a socket given to the script is refused and never connected to", async (t) => {
  const tmp = tempDir(t);
  const foreign = await foreignServer(t);
  const { code, stderr } = await start(tmp, ["--socket", foreign.socket]).done;
  assert.equal(code, 2);
  assert.match(stderr, /--socket is refused/);
  assert.equal(foreign.connections, 0);
  assertNothingLeft(tmp);
});

test("the number of terminals and the print rate are arguments", () => {
  const options = parseArgs(["--terminals", "200", "--rate", "2.5"]);
  assert.equal(options.terminals, 200);
  assert.equal(options.rate, 2.5);
  for (const args of [
    ["--terminals", "0"],
    ["--terminals", "1.5"],
    ["--rate", "0"],
    ["--rate", "fast"],
    ["--rate"],
    ["--other", "1"],
  ]) {
    assert.throws(() => parseArgs(args), undefined, args.join(" "));
  }
});

test("the percentile is the nearest rank", () => {
  const values = [50, 10, 40, 20, 30];
  assert.equal(percentile(values, 50), 30);
  assert.equal(percentile(values, 99), 50);
  assert.equal(percentile([7], 99), 7);
});

test("a terminal's program fills, then prints at the set rate", async (t) => {
  const dir = tempDir(t);
  const marks = [path.join(dir, "started"), path.join(dir, "filled")];
  const child = spawn("perl", ["-e", PRINTER, "--", "3", "100", ...marks]);
  t.after(() => child.kill("SIGKILL"));
  let text = "";
  let filledAt;
  // Three lines of fill, then 21 at 100 per second: 20 gaps, 0.2 s.
  for await (const chunk of child.stdout) {
    text += chunk;
    filledAt ??= performance.now();
    if (text.length >= 24 * 100) break;
  }
  assert.ok(performance.now() - filledAt >= 150);
  assert.equal(text.split("\n")[0].length, 99);
  assert.ok(marks.every((mark) => fs.existsSync(mark)));
});
