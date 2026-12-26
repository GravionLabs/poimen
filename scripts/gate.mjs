// Two commands: `pnpm gate test-dirs <command>` runs tests and fails when they leave directories behind
// (docs/agents/tests/environment.md), and `pnpm gate --since <date>` prints the state of the 1.0 release gate of ADR 0043 ("What must be true to release 1.0"),
// one line per item. That report only reads: GitHub with `gh api` GET requests, and the logs of poimen on this machine. It
// changes no label, issue, run or file. Items it cannot measure are printed as unknown with the place to look.
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const REPO = "GravionLabs/poimen";
const BRANCH = "release/next";
/** ADR 0043: the stability window starts no earlier than the feature freeze. */
const FREEZE = "2027-01-10T00:00:00Z";
const WINDOW_DAYS = 7;
const RUNS = 20;
const PAGE = 100;
/** Two issue lists, one run list, and per run its jobs and the log of its e2e job. */
export const MAX_READ_CALLS = 2 + 1 + 2 * RUNS;
const DAY = 24 * 3600 * 1000;
/** The server removes a host log that was not written for this long (`HOST_LOG_AGE`, poimen-server log.rs). */
const HOST_LOG_DAYS = 7;
const FAILED = new Set(["failure", "timed_out", "startup_failure"]);

export const HELP = `usage: pnpm gate --since <YYYY-MM-DD | YYYY-MM-DDTHH:MM:SSZ>
       pnpm gate test-dirs <command> [argument...]

test-dirs runs the command with a temp directory of its own and then fails, naming them, when
directories are left in it.

--since prints one line per item of the 1.0 release gate (ADR 0043) with pass, fail or unknown.
--since is the start of the stability window to check: bugs created and panics logged from then on count.

It only reads: at most ${MAX_READ_CALLS} read calls per run (\`gh api\` GET requests to ${REPO}: 2 issue
lists, 1 run list, and the jobs and the e2e log of up to ${RUNS} CI runs), plus the log files of poimen on
this machine (POIMEN_STATE_DIR and POIMEN_SOCKET override where they are).`;

/** `--since` as an ISO timestamp, or null when it is no date. A date alone is midnight UTC. */
export function parseSince(text) {
  const m = /^(\d{4}-\d{2}-\d{2})(T\d{2}:\d{2}(:\d{2}(\.\d+)?)?(Z|[+-]\d{2}:\d{2}))?$/.exec(
    text ?? "",
  );
  if (!m) return null;
  const day = new Date(m[1]);
  // `2027-02-31` parses as a day in March.
  if (Number.isNaN(day.getTime()) || day.toISOString().slice(0, 10) !== m[1]) return null;
  const time = new Date(text);
  return Number.isNaN(time.getTime()) ? null : time.toISOString().replace(".000Z", "Z");
}

const labeled = (issue, ...names) => {
  const labels = new Set(issue.labels.map((l) => l.name));
  return names.every((name) => labels.has(name));
};
// The issues endpoint of GitHub lists pull requests too.
const isBug = (issue) => !issue.pull_request;
const numbers = (issues) => issues.map((i) => `#${i.number}`).join(" ") || "none";
const line = (item, name, state, detail) => ({ item, name, state, detail });

function labelLines({ since, now, bugs }) {
  const unknown = (why) => [
    line(1, "labels", "unknown", why),
    line(2, "stability window", "unknown", why),
  ];
  if (bugs.error) return unknown(`could not list the bugs: ${bugs.error}`);
  const found = bugs.issues
    .filter((i) => isBug(i) && labeled(i, "regression", "critical"))
    .filter((i) => Date.parse(i.created_at) >= Date.parse(since))
    .sort((a, b) => Date.parse(b.created_at) - Date.parse(a.created_at));
  if (found.length === 0 && bugs.truncated)
    return unknown(`more than ${PAGE} issues since ${since}; give a later date`);

  const newest = found[0];
  const open = found.filter((i) => i.state === "open");
  const closed = found.filter((i) => i.state !== "open");
  const newestText = newest
    ? `; the stability window starts at ${newest.created_at} (#${newest.number})`
    : "";
  const labels = line(
    1,
    "labels",
    found.length ? "fail" : "pass",
    `regression + critical since ${since}: open ${numbers(open)}, closed ${numbers(closed)}` +
      (bugs.truncated ? ` (only the newest ${PAGE} issues read)` : "") +
      newestText,
  );

  const start = [newest?.created_at ?? since, since, FREEZE].reduce((a, b) =>
    Date.parse(b) > Date.parse(a) ? b : a,
  );
  const elapsed = now.getTime() - Date.parse(start);
  const window =
    elapsed < 0
      ? line(2, "stability window", "fail", `not started: it starts ${start} at the earliest`)
      : line(
          2,
          "stability window",
          elapsed >= WINDOW_DAYS * DAY ? "pass" : "fail",
          `${Math.floor(elapsed / DAY)} of ${WINDOW_DAYS} days since ${start}`,
        );
  return [labels, window];
}

function hardZeroLine({ openCritical }) {
  const name = "hard zero";
  if (openCritical.error)
    return line(3, name, "unknown", `could not list the bugs: ${openCritical.error}`);
  const open = openCritical.issues.filter(
    (i) => isBug(i) && i.state === "open" && labeled(i, "critical"),
  );
  if (open.length === 0 && openCritical.truncated)
    return line(3, name, "unknown", `more than ${PAGE} open items labeled critical`);
  return line(
    3,
    name,
    open.length ? "fail" : "pass",
    `open bugs labeled critical: ${numbers(open)}`,
  );
}

const STAMP = /^(\d{4}-\d{2}-\d{2}T\d{2}:\d{2}:\d{2}Z) /;

/**
 * The lines with `panicked at` that may be from `since` on. The line of the panic hook starts with its time stamp. A
 * panic message without one was written before the next stamped line, so it is left out only when that one is older
 * than `since`.
 */
export function countPanics(text, since) {
  const from = Date.parse(since);
  let count = 0;
  let open = 0;
  for (const text_line of text.split("\n")) {
    if (text_line.includes("panicked at")) open += 1;
    const stamp = STAMP.exec(text_line)?.[1];
    if (stamp) {
      if (Date.parse(stamp) >= from) count += open;
      open = 0;
    }
  }
  return count + open;
}

function panicLine({ since, now, logs }) {
  let count = 0;
  for (const file of logs.files) {
    // Not written since then: all its lines are older.
    if (file.mtime >= Date.parse(since)) count += countPanics(file.text, since);
  }
  const gaps = [...logs.gaps];
  const rotated = logs.files.find((f) => f.name === "server.log.1");
  const first =
    rotated && STAMP.exec(rotated.text.split("\n").find((l) => STAMP.test(l)) ?? "")?.[1];
  // Only one rotated copy is kept, so what it starts with may not be where the window starts.
  if (rotated && !(first && Date.parse(first) <= Date.parse(since)))
    gaps.push(`server.log.1 starts after ${since}, older lines are gone`);
  const removed =
    now.getTime() - Date.parse(since) > HOST_LOG_DAYS * DAY
      ? `; note: host logs older than ${HOST_LOG_DAYS} days are removed`
      : "";
  const state = count > 0 ? "fail" : gaps.length ? "unknown" : "pass";
  return line(
    4,
    "no crashes",
    state,
    `${count} lines with "panicked at" in ${logs.files.length} log files since ${since}` +
      (gaps.length ? `; ${gaps.join("; ")}` : "") +
      removed,
  );
}

const jobNamed = (run, prefix) => run.jobs?.find((j) => j.name.startsWith(prefix));

function previousReleaseLine({ runs }) {
  const result = (state, detail) => line(5, "upgrades: previous-release", state, detail);
  if (runs.error) return result("unknown", `could not read the CI runs: ${runs.error}`);
  const newest = runs.runs[0];
  if (!newest) return result("unknown", `no completed CI run on ${BRANCH}`);
  if (!newest.jobs) return result("unknown", `could not read the jobs of run ${newest.id}`);
  const job = jobNamed(newest, "previous-release");
  if (!job) return result("unknown", `run ${newest.id} has no previous-release job`);
  const state =
    job.conclusion === "success" ? "pass" : FAILED.has(job.conclusion) ? "fail" : "unknown";
  return result(state, `job ${job.conclusion} in the newest completed run ${newest.id}`);
}

/** Whether the log of a job has the `N flaky` line of Playwright's summary. */
export function hasFlaky(log) {
  return log.split("\n").some((raw) =>
    /^\s*[1-9]\d* flaky\s*$/.test(
      // oxlint-disable-next-line no-control-regex -- the colors of the list reporter
      raw.replace(/\u001b\[[0-9;]*m/g, "").replace(/^\uFEFF?\d{4}-\d{2}-\d{2}T[\d:.]+Z /, ""),
    ),
  );
}

function ciLine({ runs }) {
  const result = (state, detail) => line(7, "CI", state, detail);
  if (runs.error) return result("unknown", `could not read the CI runs: ${runs.error}`);
  const all = runs.runs;
  if (all.length === 0) return result("unknown", `no completed CI run on ${BRANCH}`);
  const failed = all.filter((r) => FAILED.has(r.conclusion));
  const flaky = all.filter((r) => r.e2eLog && hasFlaky(r.e2eLog));
  const unread = all.filter((r) => {
    const e2e = jobNamed(r, "e2e");
    if (!r.jobs) return true;
    if (!e2e || e2e.conclusion === "skipped") return false;
    return e2e.conclusion === "cancelled" || r.e2eLog === null;
  });
  const newest = all[0];
  const red = FAILED.has(newest.conclusion);
  const state =
    red || flaky.length
      ? "fail"
      : newest.conclusion !== "success" || unread.length
        ? "unknown"
        : "pass";
  const ids = (list) => (list.length ? ` (${list.map((r) => r.id).join(" ")})` : "");
  return result(
    state,
    `last ${all.length} runs on ${BRANCH}: newest ${newest.conclusion}, ${failed.length} failed, ` +
      `${flaky.length} with a flaky e2e test${ids(flaky)}` +
      (unread.length ? `, e2e not readable in ${unread.length}${ids(unread)}` : ""),
  );
}

/**
 * The lines of the report as `{ item, name, state, detail }`, from data already read:
 * `bugs` and `openCritical` are `{ issues, truncated }` (issues as the REST API returns them), `runs` is
 * `{ runs: [{ id, conclusion, jobs, e2eLog }] }` newest first, each of the three `{ error }` when unreadable, and
 * `logs` is `{ files: [{ name, mtime, text }], gaps: [why something is missing] }`.
 */
export function report(data) {
  return [
    ...labelLines(data),
    hardZeroLine(data),
    panicLine(data),
    previousReleaseLine(data),
    line(
      5,
      "upgrades: fixtures",
      "unknown",
      "not measured: the settings fixture tests of #2109 (src-tauri/src/settings_compat_tests.rs) cover the settings; check the project files too",
    ),
    line(
      6,
      "other platforms",
      "unknown",
      "not measured: manual acceptance, #2072 and docs/manual-acceptance.md",
    ),
    ciLine(data),
    line(
      8,
      "signed Windows build",
      "unknown",
      "not measured: #1598, a signed build or the owner's waiver in the release PR",
    ),
  ];
}

export function format(lines) {
  return lines
    .map((l) => `${l.state.padEnd(7)} ${l.item} ${l.name}: ${l.detail}`.replace(/[\r\n]+/g, " "))
    .join("\n");
}

/** The server's state directory and the directory of its socket (`poimen-protocol`), stable channel. */
export function logDirs({ env, platform, home, tmp }) {
  const p = platform === "win32" ? path.win32 : path.posix;
  if (platform === "win32") {
    const local = env.LOCALAPPDATA || p.join(home, "AppData", "Local");
    const dir = p.join(local, "poimen-server");
    return {
      state: env.POIMEN_STATE_DIR || dir,
      socket: env.POIMEN_SOCKET
        ? p.dirname(env.POIMEN_SOCKET)
        : env.LOCALAPPDATA
          ? dir
          : p.join(tmp, `poimen-${env.USERNAME || "user"}`),
    };
  }
  return {
    state:
      env.POIMEN_STATE_DIR ||
      p.join(env.XDG_STATE_HOME || p.join(home, ".local", "state"), "poimen"),
    socket: env.POIMEN_SOCKET
      ? p.dirname(env.POIMEN_SOCKET)
      : env.XDG_RUNTIME_DIR
        ? p.join(env.XDG_RUNTIME_DIR, "poimen")
        : p.join(tmp, `poimen-${env.USER || "user"}`),
  };
}

/**
 * `server.log`, `server.log.1` and the host logs. The hosts write next to their socket, which need not be in the
 * state directory, so both `hosts` directories are read.
 */
export function readLogs({ state, socket }) {
  const files = [];
  const gaps = [];
  const read = (file) => {
    try {
      files.push({
        name: path.basename(file),
        mtime: fs.statSync(file).mtimeMs,
        text: fs.readFileSync(file, "utf8"),
      });
    } catch (error) {
      if (error.code !== "ENOENT") gaps.push(`could not read ${file} (${error.code})`);
    }
  };
  if (!fs.existsSync(state)) gaps.push(`state directory ${state} is missing`);
  else {
    const server = path.join(state, "server.log");
    if (!fs.existsSync(server)) gaps.push(`${server} is missing`);
    read(server);
    read(`${server}.1`);
  }
  const hosts = [...new Set([path.join(state, "hosts"), path.join(socket, "hosts")])];
  const present = hosts.filter((dir) => fs.existsSync(dir));
  if (present.length === 0) gaps.push(`no host log directory (${hosts.join(", ")})`);
  for (const dir of present) {
    let names = [];
    try {
      names = fs.readdirSync(dir).filter((n) => n.endsWith(".log"));
    } catch (error) {
      gaps.push(`could not read ${dir} (${error.code})`);
    }
    for (const name of names.sort()) read(path.join(dir, name));
  }
  return { files, gaps };
}

/** A `get(path)` that runs `gh api` and returns the body as text. */
export function ghGet(run = execFileSync) {
  const options = { encoding: "utf8", maxBuffer: 64 * 1024 * 1024, stdio: "pipe" };
  let flags;
  return (endpoint) => {
    // Newer `gh` refuses to print a log with colors without this flag, older `gh` does not know it.
    flags ??= run("gh", ["api", "--help"], options).includes("--allow-escape-sequences")
      ? ["--allow-escape-sequences"]
      : [];
    return run("gh", ["api", "--method", "GET", ...flags, endpoint], options);
  };
}

const reason = (error) =>
  String(error.stderr || error.message)
    .trim()
    .split("\n")[0];

/** Reads the issues and runs with `get`, at most [`MAX_READ_CALLS`] times. A failed read is kept as such. */
export function collect(since, get) {
  const json = (endpoint) => JSON.parse(get(endpoint));
  const attempt = (read) => {
    try {
      return read();
    } catch (error) {
      return { error: reason(error) };
    }
  };
  const issues = (query) =>
    attempt(() => {
      const list = json(`repos/${REPO}/issues?${query}&per_page=${PAGE}`);
      return { issues: list, truncated: list.length === PAGE };
    });
  const runs = attempt(() => {
    // The pull request runs of release/next (the release PR) are not runs of the branch.
    const list = json(
      `repos/${REPO}/actions/workflows/ci.yml/runs?branch=${BRANCH}&status=completed&per_page=${PAGE}`,
    )
      .workflow_runs.filter((r) => r.event !== "pull_request")
      .slice(0, RUNS);
    return {
      runs: list.map(({ id, conclusion }) => {
        const run = { id, conclusion, jobs: null, e2eLog: null };
        try {
          run.jobs = json(`repos/${REPO}/actions/runs/${id}/jobs?per_page=${PAGE}`).jobs;
          const e2e = jobNamed(run, "e2e");
          if (e2e && e2e.conclusion !== "skipped")
            run.e2eLog = get(`repos/${REPO}/actions/jobs/${e2e.id}/logs`);
        } catch {
          // Stays null: the report says which runs it could not read.
        }
        return run;
      }),
    };
  });
  return {
    bugs: issues(`labels=regression,critical&state=all&since=${since}`),
    openCritical: issues("labels=critical&state=open"),
    runs,
  };
}

const BASE_NAME = /^pgate-(\d+)-/;

function isAlive(pid) {
  try {
    process.kill(pid, 0);
    return true;
  } catch (error) {
    return error.code !== "ESRCH";
  }
}

/** Removes the base directories of earlier runs that were killed before they could. */
function removeStaleBases(root) {
  for (const name of fs.readdirSync(root)) {
    const pid = BASE_NAME.exec(name)?.[1];
    if (!pid || isAlive(Number(pid))) continue;
    try {
      // Not another user's: that fails, or is not ours to try.
      const dir = path.join(root, name);
      if (process.getuid && fs.lstatSync(dir).uid !== process.getuid()) continue;
      fs.rmSync(dir, { recursive: true, force: true });
    } catch {
      // Another run removed it, or it cannot be removed: it does not count for this run.
    }
  }
}

/**
 * Runs `command` with a temp directory of its own (`TMPDIR`, and `TEST_TMPDIR` for the test
 * directories that are not below `TMPDIR`), so directories of other runs never count. Returns the
 * exit status and the directories the run left there; the base directory is removed afterwards.
 * The base is in `TEST_TMPDIR`, else `/tmp`, on Unix, because a socket path has a limit of about 100 bytes.
 */
export function runTestDirs(
  [command, ...args],
  {
    root = process.platform === "win32" ? os.tmpdir() : process.env.TEST_TMPDIR || "/tmp",
    stdio = "inherit",
  } = {},
) {
  removeStaleBases(root);
  const base = fs.mkdtempSync(path.join(root, `pgate-${process.pid}-`));
  try {
    const run = spawnSync(command, args, {
      stdio,
      env: { ...process.env, TMPDIR: base, TEMP: base, TMP: base, TEST_TMPDIR: base },
    });
    const left = fs
      .readdirSync(base, { withFileTypes: true })
      .filter((entry) => entry.isDirectory())
      .map((entry) => entry.name)
      .sort();
    return { status: run.status ?? 1, error: run.error?.message, left };
  } finally {
    fs.rmSync(base, { recursive: true, force: true });
  }
}

function testDirs(command) {
  if (command.length === 0) {
    console.error(HELP);
    return 2;
  }
  const { status, error, left } = runTestDirs(command);
  if (error) console.error(`could not run ${command[0]}: ${error}`);
  if (left.length === 0) return status;
  console.error(`test-dirs: the run left ${left.length} directories behind:`);
  for (const name of left) console.error(`  ${name}`);
  return status || 1;
}

function main(argv) {
  if (argv[0] === "test-dirs") {
    // Only a `--` before the command is pnpm's; later ones belong to the command.
    return testDirs(argv.slice(argv[1] === "--" ? 2 : 1));
  }
  // pnpm passes a `--` before the arguments on.
  const args = argv.filter((a) => a !== "--");
  if (args.includes("--help") || args.includes("-h")) {
    console.log(HELP);
    return 0;
  }
  const since = args.length === 2 && args[0] === "--since" ? parseSince(args[1]) : null;
  if (!since) {
    console.error(HELP);
    return 2;
  }
  const dirs = logDirs({
    env: process.env,
    platform: process.platform,
    home: os.homedir(),
    tmp: os.tmpdir(),
  });
  const data = { since, now: new Date(), ...collect(since, ghGet()), logs: readLogs(dirs) };
  console.log(format(report(data)));
  return 0;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exit(main(process.argv.slice(2)));
}
