// The PTY flood measurement (#1615): one terminal of a running poimen-server prints a file (`cat`) and a headless
// client attaches to it. It reports the throughput of the output stream and the CPU time of the server, its
// poimen-pty-host, the stdio bridge (when used) and the client over the run, and checks that the bytes the client
// gets equal the file. Run it through `scripts/pty-flood-bench.sh`, which starts a separate server with its own
// directories; never point it at the installed server.
// Usage: node scripts/pty-flood-bench.mjs --socket <path> --file <path> --server-pid <pid>
//          [--stdio <poimen-server binary>] [--out <json>]
// The client is this Node process, a stand-in for the app: it buffers the raw record lines during the timed window
// and decodes them after it, so its CPU is the receive cost only; the decode is reported apart. The Rust client and
// the app's Tauri Channel are not measured here.
import { spawn, execFileSync } from "node:child_process";
import { createHash } from "node:crypto";
import { readFileSync, writeFileSync } from "node:fs";
import net from "node:net";

// Newline-delimited JSON reader over a readable stream; `onLine` gets each complete line.
class Lines {
  constructor(writable, readable) {
    this.writable = writable;
    this.buffer = "";
    this.decoder = new TextDecoder();
    this.onLine = () => {};
    readable.on("data", (chunk) => {
      this.buffer +=
        typeof chunk === "string" ? chunk : this.decoder.decode(chunk, { stream: true });
      let nl;
      while ((nl = this.buffer.indexOf("\n")) >= 0) {
        const line = this.buffer.slice(0, nl);
        this.buffer = this.buffer.slice(nl + 1);
        if (line.length > 0) this.onLine(line);
      }
    });
    readable.on("error", () => {});
    writable.on("error", () => {});
  }
  write(text) {
    this.writable.write(text);
  }
}

const args = parseArgs(process.argv.slice(2));
const { socket, file, serverPid, stdio, out } = args;
if (!socket || !file || !serverPid) {
  console.error(
    "usage: pty-flood-bench.mjs --socket <path> --file <path> --server-pid <pid> [--stdio <bin>] [--out <json>]",
  );
  process.exit(2);
}

const fileBytes = readFileSync(file);
const fileHash = createHash("sha256").update(fileBytes).digest("hex");
const transport = stdio ? spawnStdio(stdio, socket) : connectSocket(socket);
const conn = new Lines(transport.input, transport.output);
let nextId = 1;
const pending = new Map();
const early = [];
let onEvent = null;

// Before the attach every line is a response; after it, the stream's records go to onEvent.
conn.onLine = (line) => {
  if (onEvent) return onEvent(line);
  if (line.startsWith('{"event"')) early.push(line);
  else dispatch(line);
};

// Responses only; events are handled by the caller's onEvent.
function dispatch(line) {
  const msg = JSON.parse(line);
  if ("event" in msg) return;
  const waiter = pending.get(msg.id);
  if (waiter) {
    pending.delete(msg.id);
    msg.error
      ? waiter.reject(new Error(`${msg.error.code}: ${msg.error.message}`))
      : waiter.resolve(msg.result);
  }
}

function request(method, params = {}) {
  const id = String(nextId++);
  conn.write(JSON.stringify({ id, method, params }) + "\n");
  return new Promise((resolve, reject) => pending.set(id, { resolve, reject }));
}

const sleep = (ms) => new Promise((r) => setTimeout(r, ms));
const TICK = 1 / 100; // USER_HZ on Linux

// utime + stime of a process in clock ticks; undefined once it has exited.
function cpuTicks(pid) {
  try {
    const stat = readFileSync(`/proc/${pid}/stat`, "utf8");
    const f = stat.slice(stat.lastIndexOf(")") + 2).split(" ");
    return Number(f[11]) + Number(f[12]);
  } catch {
    return undefined;
  }
}

// `pgrep` exits 1 without children; that is an empty list here.
function children(pid) {
  try {
    return execFileSync("pgrep", ["-P", String(pid)], { encoding: "utf8" })
      .split("\n")
      .filter(Boolean)
      .map(Number);
  } catch {
    return [];
  }
}

const loadavg = () => readFileSync("/proc/loadavg", "utf8").split(" ").slice(0, 3).join(" ");

// Samples the CPU of each watched process every 20 ms. A process that exits keeps its last sample, so the work it
// did up to its exit is counted.
function sampler(pids) {
  const first = {};
  const last = {};
  const tick = () => {
    for (const [name, pid] of Object.entries(pids)) {
      if (pid === undefined || pid === null) continue;
      const t = cpuTicks(pid);
      if (t === undefined) continue;
      first[name] ??= t;
      last[name] = t;
    }
  };
  tick();
  const timer = setInterval(tick, 20);
  return {
    stop() {
      tick();
      clearInterval(timer);
      return Object.fromEntries(
        Object.keys(pids).map((name) => [
          name,
          first[name] === undefined ? null : round((last[name] - first[name]) * TICK, 3),
        ]),
      );
    },
  };
}

async function run() {
  const pingResult = await request("ping");
  const space = (
    await request("space.create", { name: "bench", cwd: process.cwd(), layout: false })
  ).space;
  const before = new Set(children(serverPid));
  const terminal = (
    await request("terminal.create", {
      space_id: space.id,
      cwd: process.cwd(),
      cols: 200,
      rows: 50,
      // Raw mode: no echo and no CR translation, so the output equals the file byte for byte.
      command: ["sh", "-c", `stty raw -echo; read _; cat '${file}'`],
    })
  ).terminal;
  await sleep(1000);
  const hostPid = children(serverPid).find((p) => !before.has(p));

  const attached = await request("terminal.attach", { terminal_id: terminal.id, mode: "control" });
  const outputLines = [];
  let finished;
  const done = new Promise((resolve) => (finished = resolve));
  let endReason = null;
  onEvent = (line) => {
    // Cheap routing without parsing every record: only this terminal's records are kept raw.
    if (!line.includes(terminal.id)) return dispatch(line);
    if (line.startsWith('{"event":"terminal.output"')) {
      outputLines.push(line);
    } else if (line.startsWith('{"event":"terminal.exited"')) {
      endReason = "exited";
      finished();
    } else if (line.startsWith('{"event":"terminal.detached"')) {
      endReason = `detached: ${JSON.parse(line).data.reason}`;
      finished();
    } else {
      dispatch(line);
    }
  };
  for (const line of early.splice(0)) onEvent(line);

  const sample = sampler({ server: serverPid, host: hostPid, bridge: transport.pid });
  const clientBefore = process.cpuUsage();
  const load = loadavg();
  const t0 = performance.now();
  await request("terminal.input", { terminal_id: terminal.id, data: "\n" });
  await done;
  const seconds = (performance.now() - t0) / 1000;
  const clientCpu = process.cpuUsage(clientBefore);
  const cpu = sample.stop();
  const loadAfter = loadavg();

  // Decoding happens after the timed window: parse the records, check their seq and rebuild the bytes.
  const decodeBefore = process.cpuUsage();
  const chunks = [];
  let expectSeq;
  let seqContiguous = true;
  for (const line of outputLines) {
    const { data } = JSON.parse(line);
    chunks.push(Buffer.from(data.data, "base64"));
    if (expectSeq !== undefined && data.seq !== expectSeq) seqContiguous = false;
    expectSeq = data.seq + 1;
  }
  const decode = process.cpuUsage(decodeBefore);
  const got = Buffer.concat(chunks);
  const lossless =
    got.length === fileBytes.length &&
    got.equals(fileBytes) &&
    createHash("sha256").update(got).digest("hex") === fileHash;

  const result = {
    via: stdio ? "stdio bridge" : "unix socket",
    bytes: fileBytes.length,
    received: got.length,
    seconds: round(seconds, 3),
    // The bytes that arrived, not the file: a run that loses output must not look faster.
    mibPerSecond: round(got.length / 1048576 / seconds, 2),
    cpuSeconds: {
      server: cpu.server,
      host: cpu.host,
      bridge: cpu.bridge,
      client: round((clientCpu.user + clientCpu.system) / 1e6, 3),
      clientDecodeAfterRun: round((decode.user + decode.system) / 1e6, 3),
    },
    records: outputLines.length,
    // A gap of the host's ring is marked in the stream as text (`gap_marker`) and counted here.
    gapMarkers:
      got.indexOf("[poimen: earlier output lost") >= 0
        ? got.toString("latin1").split("[poimen: earlier output lost").length - 1
        : 0,
    seqContiguous,
    lossless,
    end: endReason,
    loadAvgBefore: load,
    loadAvgAfter: loadAfter,
    protocol: pingResult.protocol,
    attachedSeq: attached.seq,
    hostFound: hostPid !== undefined,
  };
  console.log(JSON.stringify(result));
  if (out) writeFileSync(out, JSON.stringify(result, null, 2) + "\n");
}

function round(n, digits) {
  return Math.round(n * 10 ** digits) / 10 ** digits;
}

function connectSocket(path) {
  const socketConn = net.createConnection(path);
  return {
    input: socketConn,
    output: socketConn,
    pid: null,
    ready: new Promise((r) => socketConn.once("connect", r)),
  };
}

function spawnStdio(bin, path) {
  const child = spawn(bin, ["stdio"], {
    env: { ...process.env, POIMEN_SOCKET: path },
    stdio: ["pipe", "pipe", "inherit"],
  });
  return { input: child.stdin, output: child.stdout, pid: child.pid, ready: Promise.resolve() };
}

function parseArgs(list) {
  const map = {};
  for (let i = 0; i < list.length; i += 2) map[list[i].replace(/^--/, "")] = list[i + 1];
  return {
    socket: map.socket,
    file: map.file,
    serverPid: map["server-pid"],
    stdio: map.stdio,
    out: map.out,
  };
}

await transport.ready;
await run().catch((err) => {
  console.error(err);
  process.exitCode = 1;
});
if (stdio) transport.input.end();
else transport.output.destroy();
