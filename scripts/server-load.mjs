// The load measurement of the server (#2529, docs/agents/backend-and-server/server-load.md): starts a throwaway
// poimen-server with its own home, state directory and socket, creates N terminals that fill their scrollback and
// then print at a set rate, and prints one JSON object with the resident memory of the server and of all PTY hosts,
// the latency of terminal.input, the time until all terminals run and the time until a restarted server has adopted
// the hosts. It ends every process it started and removes its directory, also when it fails or is interrupted.
// Linux only: processes are found and measured through /proc.
// Usage: node scripts/server-load.mjs [--terminals N] [--rate LINES] [--fill LINES] [--inputs N] [--settle SECONDS]
//          [--server <poimen-server>]
//   --terminals  terminals to create (default 50)
//   --rate       lines of 100 bytes each terminal prints per second (default 10)
//   --fill       lines each terminal prints first, to fill the server's scrollback (default 10000)
//   --inputs     terminal.input requests to time (default 500)
//   --settle     seconds between the last fill and the memory reading (default 5)
//   --server     the server to measure (default: the release build of this checkout); its poimen-pty-host is the
//                one next to it
// There is no option for a socket: the script only ever talks to the server it started on its own socket.
import { execFileSync, spawn } from "node:child_process";
import fs from "node:fs";
import net from "node:net";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

/** Prints the fill, then `rate` lines per second until its terminal is gone. */
export const PRINTER = `
use Time::HiRes qw(time);
my ($fill, $rate, $started, $filled) = @ARGV;
$| = 1;
sub mark { open(my $f, ">", $_[0]) or die; close($f) }
my $line = substr("poimen load " x 9, 0, 99) . "\\n";
mark($started);
for (1 .. $fill) { print($line) or exit 0 }
mark($filled);
my $next = time;
while (1) {
  print($line) or exit 0;
  $next += 1 / $rate;
  my $wait = $next - time;
  select(undef, undef, undef, $wait) if $wait > 0;
}
`;

const DEFAULTS = { terminals: 50, rate: 10, fill: 10000, inputs: 500, settle: 5 };
const REQUEST_TIMEOUT_MS = 120_000;
const START_TIMEOUT_MS = 60_000;
const FILL_TIMEOUT_MS = 900_000;
const INPUT_GAP_MS = 20;
/** Every so many inputs a terminal is renamed beside it, so that server.json is written during the measurement. */
const RENAME_EVERY = 10;

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const round = (n, digits) => Math.round(n * 10 ** digits) / 10 ** digits;

/** The nearest-rank percentile `p` (0 to 100) of `values`. */
export function percentile(values, p) {
  const sorted = [...values].sort((a, b) => a - b);
  return sorted[Math.max(0, Math.ceil((p / 100) * sorted.length) - 1)];
}

class Usage extends Error {}

export function parseArgs(list) {
  const options = { ...DEFAULTS, server: undefined };
  for (let i = 0; i < list.length; i += 2) {
    const name = list[i].replace(/^--/, "");
    const value = list[i + 1];
    if (list[i] === "--socket") {
      throw new Usage(
        "--socket is refused: the script measures only a server it starts on a socket it creates",
      );
    }
    if (!list[i].startsWith("--") || !(name === "server" || name in DEFAULTS)) {
      throw new Usage(`unknown argument ${list[i]}`);
    }
    if (value === undefined) throw new Usage(`${list[i]} needs a value`);
    if (name === "server") {
      options.server = path.resolve(value);
      continue;
    }
    const number = Number(value);
    const whole = name !== "rate" && name !== "settle";
    const least = name === "terminals" || name === "inputs" ? 1 : 0;
    const bad =
      value.trim() === "" ||
      !Number.isFinite(number) ||
      (whole && !Number.isInteger(number)) ||
      number < least ||
      (name === "rate" && number === 0);
    if (bad) throw new Usage(`${list[i]} ${value} is not a valid number`);
    options[name] = number;
  }
  return options;
}

/** A connection to the server: requests only, it subscribes to nothing. */
function connect(socket) {
  return new Promise((resolve, reject) => {
    const conn = net.createConnection(socket);
    const pending = new Map();
    let buffer = "";
    let nextId = 1;
    let closed = false;
    const failAll = () => {
      closed = true;
      for (const waiter of pending.values()) waiter.reject(new Error("the server closed"));
      pending.clear();
    };
    conn.setEncoding("utf8");
    conn.on("data", (chunk) => {
      buffer += chunk;
      let nl;
      while ((nl = buffer.indexOf("\n")) >= 0) {
        const message = JSON.parse(buffer.slice(0, nl));
        buffer = buffer.slice(nl + 1);
        const waiter = pending.get(message.id);
        if (!waiter) continue;
        pending.delete(message.id);
        if (message.error) {
          waiter.reject(new Error(`${message.error.code}: ${message.error.message}`));
        } else waiter.resolve(message.result);
      }
    });
    conn.on("close", failAll);
    conn.once("error", reject);
    conn.once("connect", () => {
      conn.off("error", reject);
      conn.on("error", failAll);
      resolve({
        request(method, params = {}) {
          if (closed) return Promise.reject(new Error("the server closed"));
          const id = String(nextId++);
          return new Promise((done, fail) => {
            const timer = setTimeout(() => {
              pending.delete(id);
              fail(new Error(`${method}: no answer within ${REQUEST_TIMEOUT_MS / 1000} s`));
            }, REQUEST_TIMEOUT_MS);
            pending.set(id, {
              resolve: (result) => (clearTimeout(timer), done(result)),
              reject: (error) => (clearTimeout(timer), fail(error)),
            });
            conn.write(JSON.stringify({ id, method, params }) + "\n");
          });
        },
        close: () => conn.destroy(),
      });
    });
  });
}

/** The processes whose environment has the throwaway HOME: the server, its hosts and their programs. */
function processesOf(home) {
  const marker = `\0HOME=${home}\0`;
  const found = [];
  for (const entry of fs.readdirSync("/proc")) {
    const pid = Number(entry);
    if (!Number.isInteger(pid) || pid === process.pid) continue;
    try {
      if (!`\0${fs.readFileSync(`/proc/${pid}/environ`, "utf8")}`.includes(marker)) continue;
      found.push({ pid, comm: fs.readFileSync(`/proc/${pid}/comm`, "utf8").trim() });
    } catch {
      // Gone meanwhile, or another user's process.
    }
  }
  return found;
}

// `comm` holds 15 characters, so an rc host is cut to the same name.
const hostsOf = (home) => processesOf(home).filter((p) => p.comm.startsWith("poimen-pty-host"));

/** The `field` line of a /proc file in bytes; 0 once the process is gone. */
function procBytes(pid, file, field) {
  try {
    const text = fs.readFileSync(`/proc/${pid}/${file}`, "utf8");
    return Number(new RegExp(`^${field}:\\s+(\\d+) kB`, "m").exec(text)?.[1] ?? 0) * 1024;
  } catch {
    return 0;
  }
}

async function waitFor(what, timeoutMs, condition) {
  const deadline = performance.now() + timeoutMs;
  while (!(await condition())) {
    if (performance.now() > deadline) throw new Error(`timed out waiting for ${what}`);
    await sleep(10);
  }
}

/** The throwaway directory with its server. `stop` is safe to call at any point and more than once. */
function throwaway(serverBin) {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), "poimen-load-"));
  const home = path.join(work, "home");
  const socket = path.join(work, "run", "server.sock");
  for (const dir of ["run", "home", "state", "tmp", "marks"]) {
    fs.mkdirSync(path.join(work, dir), { mode: 0o700 });
  }
  const env = {
    ...process.env,
    HOME: home,
    XDG_CONFIG_HOME: path.join(home, ".config"),
    XDG_STATE_HOME: path.join(home, ".local", "state"),
    XDG_CACHE_HOME: path.join(home, ".cache"),
    XDG_DATA_HOME: path.join(home, ".local", "share"),
    TMPDIR: path.join(work, "tmp"),
    POIMEN_SOCKET: socket,
    POIMEN_STATE_DIR: path.join(work, "state"),
  };
  for (const name of ["POIMEN_TERMINAL_ID", "POIMEN_SCROLLBACK", "AGENT_EVENTS_DIR"]) {
    delete env[name];
  }
  let server;
  let stopping;
  const exited = () => !server || server.exitCode !== null || server.signalCode !== null;

  async function start() {
    if (stopping) throw new Error("interrupted");
    const log = fs.openSync(path.join(work, "server.out"), "a");
    let failed;
    server = spawn(serverBin, [], { cwd: work, env, stdio: ["ignore", log, log] });
    server.on("error", (error) => (failed = error));
    fs.closeSync(log);
    let conn;
    await waitFor("the server to answer", START_TIMEOUT_MS, async () => {
      if (failed) throw new Error(`could not start ${serverBin}: ${failed.message}`);
      if (exited()) {
        const output = fs.readFileSync(path.join(work, "server.out"), "utf8");
        throw new Error(`the server ended at its start: ${output.trim()}`);
      }
      conn = await connect(socket).catch(() => undefined);
      return conn !== undefined;
    });
    return conn;
  }

  /** `server.shutdown`, then waits for the process to end. */
  async function shutdown(conn, keep) {
    await conn.request("server.shutdown", keep ? { keep_terminals: true } : {});
    conn.close();
    await waitFor("the server to end", START_TIMEOUT_MS, exited);
  }

  async function end() {
    if (!exited()) {
      try {
        await shutdown(await connect(socket), false);
      } catch {
        server.kill("SIGKILL");
      }
    }
    // What `server.shutdown` left: a host of a failed run, or one that waits for its orphan timeout.
    for (const signal of [undefined, "SIGTERM", "SIGKILL"]) {
      if (signal) {
        for (const { pid } of processesOf(home)) {
          try {
            process.kill(pid, signal);
          } catch {
            // Ended meanwhile.
          }
        }
      }
      const gone = await waitFor(
        "its processes to end",
        5000,
        () => !processesOf(home).length,
      ).then(
        () => true,
        () => false,
      );
      if (gone) break;
    }
    const left = processesOf(home);
    fs.rmSync(work, { recursive: true, force: true, maxRetries: 3 });
    if (left.length) {
      throw new Error(`processes still run: ${left.map((p) => `${p.comm} ${p.pid}`).join(", ")}`);
    }
  }

  return {
    work,
    home,
    start,
    shutdown,
    serverPid: () => server.pid,
    stop: () => (stopping ??= end()),
  };
}

async function measure(options, box) {
  const { terminals, rate, fill, inputs, settle } = options;
  const marks = path.join(box.work, "marks");
  const marked = (kind) => fs.readdirSync(marks).filter((n) => n.startsWith(kind)).length;
  const load = () => os.loadavg().map((n) => round(n, 2));
  const loadBefore = load();
  let conn = await box.start();
  const ping = await conn.request("ping");
  const space = (await conn.request("space.create", { name: "load", cwd: box.work, layout: false }))
    .space;

  const startedAt = performance.now();
  const ids = [];
  for (let i = 0; i < terminals; i += 1) {
    const command = [
      "sh",
      "-c",
      'stty -echo; exec perl -e "$0" -- "$@"',
      PRINTER,
      String(fill),
      String(rate),
      path.join(marks, `started-${i}`),
      path.join(marks, `filled-${i}`),
    ];
    const params = { space_id: space.id, cwd: box.work, cols: 120, rows: 40, command };
    ids.push((await conn.request("terminal.create", params)).terminal.id);
  }
  const running = async () => {
    const list = (await conn.request("terminal.list")).terminals;
    return list.filter((t) => ids.includes(t.id) && t.status === "running" && !t.from_history)
      .length;
  };
  await waitFor("all terminals to run", START_TIMEOUT_MS, () => marked("started-") === terminals);
  if ((await running()) !== terminals) throw new Error("not every terminal runs");
  const allRunningSeconds = (performance.now() - startedAt) / 1000;

  await waitFor("the scrollback to fill", FILL_TIMEOUT_MS, () => marked("filled-") === terminals);
  await sleep(settle * 1000);

  const hosts = hostsOf(box.home);
  const sum = (file, field) =>
    hosts.reduce((total, host) => total + procBytes(host.pid, file, field), 0);
  const memory = {
    serverRssBytes: procBytes(box.serverPid(), "status", "VmRSS"),
    hosts: hosts.length,
    hostsRssBytes: sum("status", "VmRSS"),
    // Shared pages (the host binary) divided among the hosts, so they are not counted once per host.
    hostsPssBytes: sum("smaps_rollup", "Pss"),
  };

  const writer = await connect(path.join(box.work, "run", "server.sock"));
  const renames = [];
  const latencies = [];
  for (let i = 0; i < inputs; i += 1) {
    if (i % RENAME_EVERY === 0) {
      const terminal_id = ids[renames.length % ids.length];
      renames.push(writer.request("terminal.rename", { terminal_id, name: `load ${i}` }));
      // Awaited after the loop; a failure must not be unhandled until then.
      renames.at(-1).catch(() => {});
    }
    const sent = performance.now();
    await conn.request("terminal.input", { terminal_id: ids[i % ids.length], data: "x" });
    latencies.push(performance.now() - sent);
    await sleep(INPUT_GAP_MS);
  }
  await Promise.all(renames);
  writer.close();

  await box.shutdown(conn, true);
  const hostsBefore = hostsOf(box.home).length;
  const restartAt = performance.now();
  conn = await box.start();
  const adopted = await running();
  const adoptionSeconds = (performance.now() - restartAt) / 1000;
  const adoption = {
    seconds: round(adoptionSeconds, 3),
    adopted,
    lost: terminals - adopted,
    hostsBefore,
    hostsAfter: hostsOf(box.home).length,
  };
  conn.close();

  return {
    date: new Date().toISOString(),
    commit: commit(),
    version: ping.version,
    machine: {
      cpu: os.cpus()[0]?.model.trim(),
      cpus: os.cpus().length,
      memoryBytes: os.totalmem(),
      loadAvgBefore: loadBefore,
      loadAvgAfter: load(),
    },
    terminals,
    linesPerSecond: rate,
    fillLines: fill,
    allRunningSeconds: round(allRunningSeconds, 3),
    memory,
    input: {
      samples: latencies.length,
      medianMs: round(percentile(latencies, 50), 3),
      p99Ms: round(percentile(latencies, 99), 3),
      maxMs: round(Math.max(...latencies), 3),
      renames: renames.length,
    },
    adoption,
  };
}

/** The commit of this checkout; `null` without git. */
function commit() {
  try {
    return execFileSync("git", ["rev-parse", "HEAD"], {
      cwd: root,
      encoding: "utf8",
      stdio: ["ignore", "pipe", "ignore"],
    }).trim();
  } catch {
    return null;
  }
}

function releaseServer() {
  const metadata = execFileSync("cargo", ["metadata", "--format-version", "1", "--no-deps"], {
    cwd: path.join(root, "src-tauri"),
    encoding: "utf8",
    maxBuffer: 1 << 26,
  });
  return path.join(JSON.parse(metadata).target_directory, "release", "poimen-server");
}

async function main(argv) {
  const options = parseArgs(argv);
  if (process.platform !== "linux") throw new Usage("the measurement runs on Linux only");
  const server = options.server ?? releaseServer();
  for (const bin of [server, path.join(path.dirname(server), "poimen-pty-host")]) {
    if (!fs.existsSync(bin)) {
      throw new Usage(
        `${bin} is missing: cargo build --release -p poimen-server -p poimen-pty-host`,
      );
    }
  }
  const box = throwaway(server);
  const signals = ["SIGINT", "SIGTERM", "SIGHUP"];
  let interrupted = false;
  for (const signal of signals) {
    process.on(signal, () => {
      interrupted = true;
      box
        .stop()
        .catch((error) => console.error(`server-load: ${error.message}`))
        .finally(() => process.exit(128 + os.constants.signals[signal]));
    });
  }
  let result;
  try {
    result = await measure(options, box);
  } catch (error) {
    // The signal handler exits once everything is ended.
    if (interrupted) return new Promise(() => {});
    throw error;
  } finally {
    await box.stop();
  }
  if (result.adoption.lost > 0) console.error(`server-load: ${result.adoption.lost} hosts lost`);
  if (result.input.maxMs > 1000) {
    console.error(`server-load: an input took ${result.input.maxMs} ms`);
  }
  console.log(JSON.stringify(result, null, 2));
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  await main(process.argv.slice(2)).catch((error) => {
    console.error(`server-load: ${error.message}`);
    process.exitCode = error instanceof Usage ? 2 : 1;
  });
}
