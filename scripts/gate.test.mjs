import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import {
  collect,
  format,
  ghGet,
  hasFlaky,
  logDirs,
  parseSince,
  readLogs,
  report,
  runTestDirs,
} from "./gate.mjs";

const SINCE = "2027-01-10T00:00:00Z";
const script = fileURLToPath(new URL("./gate.mjs", import.meta.url));

const issue = (number, created_at, labels, state = "open", extra = {}) => ({
  number,
  created_at,
  state,
  labels: labels.map((name) => ({ name })),
  ...extra,
});
const BOTH = ["bug", "regression", "critical"];
const issues = (...list) => ({ issues: list, truncated: false });

const jobs = (e2e = "success", previous = "success") => [
  { id: 1, name: "e2e (Playwright, Chromium)", conclusion: e2e },
  { id: 2, name: "previous-release (adopt host, talk to server)", conclusion: previous },
];
const run = (id, over = {}) => ({
  id,
  conclusion: "success",
  jobs: jobs(),
  e2eLog: "2027-01-19T10:00:00.0000000Z   135 passed (2.8m)\n",
  ...over,
});
const FLAKY_LOG =
  "2027-01-19T10:00:00.0000000Z   \u001b[33m1 flaky\u001b[39m\n2027-01-19T10:00:00.0000000Z   135 passed\n";
const logFile = (name, text, mtime = "2027-01-15T00:00:00Z") => ({
  name,
  text,
  mtime: Date.parse(mtime),
});

function fixture(over = {}) {
  return {
    since: SINCE,
    now: new Date("2027-01-17T00:00:00Z"),
    bugs: issues(),
    openCritical: issues(),
    runs: { runs: [run(30), run(29)] },
    logs: { files: [logFile("server.log", "2027-01-11T00:00:00Z server started\n")], gaps: [] },
    ...over,
  };
}

const get = (data, name) => report(data).find((l) => l.name === name);
const state = (data, name) => get(data, name).state;

test("one line per gate item, the unmeasured ones unknown with where to look", () => {
  const lines = format(report(fixture())).split("\n");
  assert.deepEqual(
    lines.map((l) => l.replace(/:.*/, "").replace(/ +/, " ")),
    [
      "pass 1 labels",
      "pass 2 stability window",
      "pass 3 hard zero",
      "pass 4 no crashes",
      "pass 5 upgrades",
      "unknown 5 upgrades",
      "unknown 6 other platforms",
      "pass 7 CI",
      "unknown 8 signed Windows build",
    ],
  );
  assert.match(lines[5], /#2109 \(src-tauri\/src\/settings_compat_tests\.rs\)/);
  assert.match(lines[6], /#2072 and docs\/manual-acceptance\.md/);
  assert.match(lines[8], /#1598/);
});

test("labels: open and closed bugs with both labels since the date, the newest starts the window", () => {
  const data = fixture({
    now: new Date("2027-01-21T00:00:00Z"),
    bugs: issues(
      issue(10, "2027-01-12T08:00:00Z", BOTH, "closed"),
      issue(11, "2027-01-13T09:00:00Z", BOTH),
      issue(12, "2027-01-14T00:00:00Z", ["regression"]),
      issue(9, "2027-01-09T00:00:00Z", BOTH),
      issue(13, "2027-01-15T00:00:00Z", BOTH, "open", { pull_request: {} }),
    ),
  });
  const labels = get(data, "labels");
  assert.equal(labels.state, "fail");
  assert.equal(
    labels.detail,
    "regression + critical since 2027-01-10T00:00:00Z: open #11, closed #10; " +
      "the stability window starts at 2027-01-13T09:00:00Z (#11)",
  );
  const window = get(data, "stability window");
  assert.equal(window.state, "pass");
  assert.equal(window.detail, "7 of 7 days since 2027-01-13T09:00:00Z");
});

test("stability window: fail before seven days and before the feature freeze", () => {
  const short = fixture({ now: new Date("2027-01-16T23:59:59Z") });
  assert.equal(state(short, "stability window"), "fail");
  const early = fixture({ since: "2026-12-01T00:00:00Z", now: new Date("2027-01-11T00:00:00Z") });
  assert.equal(get(early, "stability window").detail, "1 of 7 days since 2027-01-10T00:00:00Z");
  const before = fixture({ since: "2026-12-01T00:00:00Z", now: new Date("2026-12-30T00:00:00Z") });
  assert.equal(state(before, "stability window"), "fail");
  assert.match(get(before, "stability window").detail, /^not started/);
});

test("labels and window: unknown when the bugs cannot be read completely", () => {
  for (const bugs of [{ error: "HTTP 502" }, { issues: [], truncated: true }]) {
    assert.equal(state(fixture({ bugs }), "labels"), "unknown");
    assert.equal(state(fixture({ bugs }), "stability window"), "unknown");
  }
});

test("hard zero: the open bugs labeled critical", () => {
  const open = fixture({
    openCritical: issues(
      issue(5, "2026-01-01T00:00:00Z", ["critical"]),
      issue(6, "2026-01-01T00:00:00Z", ["critical"], "open", { pull_request: {} }),
    ),
  });
  assert.equal(state(open, "hard zero"), "fail");
  assert.equal(get(open, "hard zero").detail, "open bugs labeled critical: #5");
  assert.equal(state(fixture(), "hard zero"), "pass");
  assert.equal(state(fixture({ openCritical: { error: "x" } }), "hard zero"), "unknown");
  const full = { issues: [], truncated: true };
  assert.equal(state(fixture({ openCritical: full }), "hard zero"), "unknown");
});

test("panics: lines since the date in server.log, its rotated copy and host logs", () => {
  const data = fixture({
    logs: {
      gaps: [],
      files: [
        logFile(
          "server.log",
          "thread 'a' panicked at src/a.rs:1:1:\n2027-01-09T00:00:00Z server old\n" +
            "thread 'b' panicked at src/b.rs:1:1:\n2027-01-11T00:00:00Z server new\n",
        ),
        logFile(
          "server.log.1",
          "2027-01-01T00:00:00Z server start\nthread 'c' panicked at x\n2027-01-10T00:00:00Z x y\n",
        ),
        logFile("t1.log", "thread 'main' panicked at src/c.rs:2:2:\nboom\n"),
        logFile("t2.log", "thread 'main' panicked at old\n", "2027-01-09T00:00:00Z"),
        // The line of the panic hook of the server and the PTY host carries its own time stamp.
        logFile(
          "t3.log",
          "2027-01-09T00:00:00Z panic main panicked at src/d.rs:3: old\n" +
            "2027-01-11T00:00:00Z panic main panicked at src/e.rs:4: new\n",
        ),
      ],
    },
  });
  const panics = get(data, "no crashes");
  assert.equal(panics.state, "fail");
  assert.match(panics.detail, /^4 lines with "panicked at" in 5 log files/);
});

test("panics: unknown, not pass, when a log directory or old lines are missing", () => {
  const missing = fixture({ logs: { files: [], gaps: ["state directory /x is missing"] } });
  assert.equal(state(missing, "no crashes"), "unknown");
  assert.match(get(missing, "no crashes").detail, /\/x is missing/);
  const rotatedAway = fixture({
    logs: { gaps: [], files: [logFile("server.log.1", "2027-01-12T00:00:00Z server x\n")] },
  });
  assert.equal(state(rotatedAway, "no crashes"), "unknown");
  assert.equal(state(fixture(), "no crashes"), "pass");
});

test("previous-release: the job of the newest run", () => {
  const name = "upgrades: previous-release";
  const newest = (previous) =>
    fixture({ runs: { runs: [run(2, { jobs: jobs("success", previous) }), run(1)] } });
  assert.equal(state(newest("success"), name), "pass");
  assert.equal(state(newest("failure"), name), "fail");
  assert.equal(state(newest("skipped"), name), "unknown");
  assert.equal(state(fixture({ runs: { error: "x" } }), name), "unknown");
  assert.equal(state(fixture({ runs: { runs: [] } }), name), "unknown");
});

test("CI: failed and flaky runs are counted", () => {
  const data = fixture({
    runs: {
      runs: [run(3), run(2, { conclusion: "failure" }), run(1, { e2eLog: FLAKY_LOG })],
    },
  });
  const ci = get(data, "CI");
  assert.equal(ci.state, "fail");
  assert.equal(
    ci.detail,
    "last 3 runs on release/next: newest success, 1 failed, 1 with a flaky e2e test (1)",
  );
});

test("CI: an older failure passes, a red newest run fails, an unreadable log is unknown", () => {
  const ci = (...runs) => state(fixture({ runs: { runs } }), "CI");
  assert.equal(ci(run(2), run(1, { conclusion: "failure" })), "pass");
  assert.equal(ci(run(2, { conclusion: "failure" }), run(1)), "fail");
  assert.equal(ci(run(2, { e2eLog: null })), "unknown");
  assert.equal(ci(run(2, { jobs: null })), "unknown");
  assert.equal(ci(run(2, { jobs: jobs("skipped"), e2eLog: null })), "pass");
  assert.equal(ci(run(2, { conclusion: "cancelled" })), "unknown");
  assert.equal(ci(), "unknown");
});

test("only Playwright's summary line counts as flaky", () => {
  assert.equal(hasFlaky(FLAKY_LOG), true);
  assert.equal(hasFlaky("2027-01-19T10:00:00.1Z   ✓ 3 [light] › a flaky test is retried\n"), false);
});

test("collect: GET reads only, at most 43 of them, release pull request runs left out", () => {
  const calls = [];
  const workflow_runs = [
    { id: 999, conclusion: "success", event: "pull_request" },
    ...Array.from({ length: 30 }, (_, i) => ({ id: i, conclusion: "success", event: "push" })),
  ];
  const data = collect(SINCE, (endpoint) => {
    calls.push(endpoint);
    if (endpoint.includes("/issues?")) return "[]";
    if (endpoint.includes("/workflows/")) return JSON.stringify({ workflow_runs });
    if (endpoint.endsWith("/logs")) return "log";
    return JSON.stringify({ jobs: jobs() });
  });
  assert.equal(calls.length, 43);
  assert.equal(data.runs.runs.length, 20);
  assert.equal(data.runs.runs[0].id, 0);
  assert.equal(data.runs.runs[0].e2eLog, "log");
});

test("collect: a failed read is reported, not thrown", () => {
  const data = collect(SINCE, () => {
    throw Object.assign(new Error("Command failed"), { stderr: "HTTP 403: rate limit\nmore" });
  });
  assert.deepEqual(data.runs, { error: "HTTP 403: rate limit" });
  assert.deepEqual(data.bugs, { error: "HTTP 403: rate limit" });
});

test("gh is called with GET, and with the escape flag only when it knows it", () => {
  for (const [help, flags] of [
    ["  --allow-escape-sequences", ["--allow-escape-sequences"]],
    ["  --jq", []],
  ]) {
    const calls = [];
    const read = ghGet((_, args) => {
      calls.push(args);
      return args.includes("--help") ? help : "body";
    });
    read("a");
    read("b");
    assert.deepEqual(calls, [
      ["api", "--help"],
      ["api", "--method", "GET", ...flags, "a"],
      ["api", "--method", "GET", ...flags, "b"],
    ]);
  }
});

test("logs: both hosts directories are read, a missing directory is a gap", () => {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "gate-"));
  try {
    const stateDir = path.join(root, "state");
    const socket = path.join(root, "run");
    const absent = readLogs({ state: stateDir, socket });
    assert.equal(absent.files.length, 0);
    assert.equal(absent.gaps.length, 2);
    fs.mkdirSync(stateDir);
    fs.mkdirSync(path.join(socket, "hosts"), { recursive: true });
    fs.writeFileSync(path.join(stateDir, "server.log"), "a");
    fs.writeFileSync(path.join(stateDir, "server.log.1"), "b");
    fs.writeFileSync(path.join(socket, "hosts", "t1.log"), "c");
    fs.writeFileSync(path.join(socket, "hosts", "t1"), "no log");
    const found = readLogs({ state: stateDir, socket });
    assert.deepEqual(
      found.files.map((f) => [f.name, f.text]),
      [
        ["server.log", "a"],
        ["server.log.1", "b"],
        ["t1.log", "c"],
      ],
    );
    assert.deepEqual(found.gaps, []);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
});

test("log directories follow the server's paths", () => {
  const dirs = (env, platform = "linux") => logDirs({ env, platform, home: "/h", tmp: "/tmp" });
  assert.deepEqual(dirs({ USER: "u" }), {
    state: "/h/.local/state/poimen",
    socket: "/tmp/poimen-u",
  });
  assert.deepEqual(dirs({ XDG_STATE_HOME: "/s", XDG_RUNTIME_DIR: "/r" }), {
    state: "/s/poimen",
    socket: "/r/poimen",
  });
  assert.deepEqual(dirs({ POIMEN_STATE_DIR: "/d", POIMEN_SOCKET: "/k/server.sock" }), {
    state: "/d",
    socket: "/k",
  });
  assert.deepEqual(dirs({ LOCALAPPDATA: "C:\\l" }, "win32"), {
    state: "C:\\l\\poimen-server",
    socket: "C:\\l\\poimen-server",
  });
});

test("--since takes a date and rejects what is none", () => {
  assert.equal(parseSince("2027-01-10"), "2027-01-10T00:00:00Z");
  assert.equal(parseSince("2027-01-10T12:00:00+01:00"), "2027-01-10T11:00:00Z");
  for (const bad of [undefined, "", "yesterday", "2027-02-31", "2027-1-1"]) {
    assert.equal(parseSince(bad), null, String(bad));
  }
});

test("the command states its read calls and needs --since", () => {
  const help = execFileSync(process.execPath, [script, "--help"], { encoding: "utf8" });
  assert.match(help, /at most 43 read calls/);
  const bare = spawnSync(process.execPath, [script], { encoding: "utf8" });
  assert.equal(bare.status, 2);
  assert.match(bare.stderr, /--since/);
});

// A command that makes `made` in its temp directory, then exits with `exit`.
const makes = (made, exit = 0) => [
  process.execPath,
  "-e",
  `const fs = require("node:fs"), os = require("node:os");
   for (const name of ${JSON.stringify(made)}) fs.mkdirSync(os.tmpdir() + "/" + name);
   process.exit(${exit});`,
];

function withRoot(body) {
  const root = fs.mkdtempSync(path.join(os.tmpdir(), "gate-root-"));
  try {
    body(root);
  } finally {
    fs.rmSync(root, { recursive: true, force: true });
  }
}

test("test-dirs: names the directories a run left, passed or failed, and removes its base", () => {
  withRoot((root) => {
    // Another run's directory, which must not count.
    fs.mkdirSync(path.join(root, "poimen-other-run"));
    const options = { root, stdio: "ignore" };
    const left = runTestDirs(makes(["poimen-b", "poimen-a"]), options);
    assert.deepEqual(left, { status: 0, error: undefined, left: ["poimen-a", "poimen-b"] });
    const failed = runTestDirs(makes(["poimen-c"], 3), options);
    assert.deepEqual([failed.status, failed.left], [3, ["poimen-c"]]);
    assert.deepEqual(runTestDirs(makes([]), options).left, []);
    assert.deepEqual(fs.readdirSync(root), ["poimen-other-run"]);
  });
});

test("test-dirs: the base is short, its own, and named to the tests", () => {
  withRoot((root) => {
    const out = path.join(root, "seen");
    const script = `require("node:fs").writeFileSync(${JSON.stringify(out)},
      JSON.stringify([process.env.TMPDIR, process.env.TEST_TMPDIR]));`;
    runTestDirs([process.execPath, "-e", script], { root, stdio: "ignore" });
    const [tmp, sockets] = JSON.parse(fs.readFileSync(out, "utf8"));
    assert.equal(tmp, sockets);
    assert.equal(path.dirname(tmp), root);
    assert.match(path.basename(tmp), /^pgate-\d+-.{6}$/);
  });
});

test(
  "test-dirs: on Unix the base lies in TEST_TMPDIR",
  { skip: process.platform === "win32" },
  () => {
    withRoot((root) => {
      const inside = `process.exit(require("node:path").dirname(process.env.TEST_TMPDIR) === ${JSON.stringify(root)} ? 0 : 1)`;
      const run = spawnSync(
        process.execPath,
        [script, "test-dirs", process.execPath, "-e", inside],
        {
          env: { ...process.env, TEST_TMPDIR: root },
        },
      );
      assert.equal(run.status, 0);
    });
  },
);

test("test-dirs: the base of a killed run is removed, the one of a live run stays", () => {
  withRoot((root) => {
    const dead = spawnSync(process.execPath, ["-e", ""]).pid;
    fs.mkdirSync(path.join(root, `pgate-${dead}-abcdef`, "poimen-x"), { recursive: true });
    fs.mkdirSync(path.join(root, `pgate-${process.pid}-abcdef`));
    runTestDirs(makes([]), { root, stdio: "ignore" });
    assert.deepEqual(fs.readdirSync(root), [`pgate-${process.pid}-abcdef`]);
  });
});

test("test-dirs: the command exits 1 and names what is left", () => {
  const gate = (...args) => spawnSync(process.execPath, [script, ...args], { encoding: "utf8" });
  const left = gate("test-dirs", "--", ...makes(["poimen-left"]));
  assert.equal(left.status, 1);
  assert.match(left.stderr, /left 1 directories behind:\n {2}poimen-left\n/);
  assert.equal(gate("test-dirs", ...makes([])).status, 0);
  assert.equal(gate("test-dirs").status, 2);
});
