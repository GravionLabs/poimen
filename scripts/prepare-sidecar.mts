// Builds poimen-server, its PTY host poimen-pty-host (ADR 0009: the server starts every terminal in a host found next
// to its own binary), the poimen CLI (poimen-console, #519) and the agent-scripts runner (ADR 0019 "In the apps":
// the binary of the git dependency of src-tauri/Cargo.toml, so the tag of Cargo.lock, #1316) and copies them to
// src-tauri/binaries/<name>-<target-triple>[.exe], where Tauri's bundle.externalBin (src-tauri/tauri.bundle.conf.json)
// expects them. Release builds only: the files are not needed by `cargo test`, `clippy` or `pnpm tauri dev`, because
// externalBin lives in the release-only bundle config.
// With POIMEN_CHANNEL=rc (pre-release builds of release.yml) the names are poimen-server-rc, poimen-pty-host-rc,
// poimen-cli-rc and agent-scripts-rc, the externalBin of src-tauri/tauri.rc.conf.json.
// `--dev` instead builds agent-scripts in the debug profile into src-tauri/target/debug/, next to the poimen-app of
// `pnpm tauri dev`, where the app looks for it first (`agent_scripts_bin.rs`); poimen-server is built there by
// cargo already (a workspace member), agent-scripts is a dependency and is not.
// Plain TypeScript run by Node (type stripping), so it runs the same on Linux, macOS and Windows (#1660).
// Usage: node scripts/prepare-sidecar.mts [target-triple]   (default: the host triple)
//        node scripts/prepare-sidecar.mts --dev
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

export const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
export const appDir = path.join(root, "src-tauri");

export type Channel = "stable" | "rc";

/** Cargo binary name -> the name it ships under, per channel. */
export interface Sidecar {
  /** Binary cargo builds, without extension. */
  built: string;
  /** Name in the app directory (externalBin prefix, plain name in a portable build), without extension. */
  name: string;
}

export function channelOf(value: string | undefined): Channel {
  if (value === undefined || value === "" || value === "stable") return "stable";
  if (value === "rc") return "rc";
  throw new Error(`POIMEN_CHANNEL must be stable or rc, not '${value}'`);
}

export function sidecars(channel: Channel): Sidecar[] {
  const rc = channel === "rc";
  return [
    { built: "poimen-server", name: rc ? "poimen-server-rc" : "poimen-server" },
    { built: "poimen-pty-host", name: rc ? "poimen-pty-host-rc" : "poimen-pty-host" },
    { built: "poimen", name: rc ? "poimen-cli-rc" : "poimen" },
    { built: "agent-scripts", name: rc ? "agent-scripts-rc" : "agent-scripts" },
  ];
}

export const exeSuffix = (target: string): string => (target.includes("windows") ? ".exe" : "");

export interface Args {
  dev: boolean;
  target?: string;
}

export function parseArgs(argv: string[]): Args {
  const args = argv.filter((a) => a !== "--");
  if (args.length > 1) throw new Error("usage: prepare-sidecar.mts [target-triple | --dev]");
  if (args[0] === "--dev") return { dev: true };
  if (args[0]?.startsWith("-")) throw new Error(`unknown option '${args[0]}'`);
  return { dev: false, target: args[0] };
}

export function hostTarget(): string {
  const out = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
  const host = /^host: (.+)$/m.exec(out)?.[1]?.trim();
  if (!host) throw new Error("rustc -vV printed no host triple");
  return host;
}

function cargo(args: string[]): void {
  console.log(`$ cargo ${args.join(" ")}`);
  execFileSync("cargo", args, { cwd: appDir, stdio: "inherit" });
}

/** Builds the four binaries for `target` in release; returns their paths in target/<target>/release/. */
export function buildSidecars(target: string): Map<string, string> {
  // agent-scripts is not a workspace member: `-p` builds the package of the lock file (the pinned tag), `--bin` only
  // its runner (not the test-only fake-harness).
  cargo([
    "build",
    "--release",
    "--locked",
    "-p",
    "poimen-server",
    "-p",
    "poimen-pty-host",
    "-p",
    "poimen-console",
    "--target",
    target,
  ]);
  cargo([
    "build",
    "--release",
    "--locked",
    "-p",
    "agent-scripts",
    "--bin",
    "agent-scripts",
    "--target",
    target,
  ]);
  const ext = exeSuffix(target);
  const dir = path.join(appDir, "target", target, "release");
  return new Map(sidecars("stable").map((s) => [s.built, path.join(dir, s.built + ext)]));
}

/** Builds the sidecars and copies them target-suffixed into src-tauri/binaries/ for bundle.externalBin. */
export function prepareSidecars(target: string, channel: Channel): string[] {
  const built = buildSidecars(target);
  const ext = exeSuffix(target);
  const dest = path.join(appDir, "binaries");
  fs.mkdirSync(dest, { recursive: true });
  return sidecars(channel).map((s) => {
    const file = path.join(dest, `${s.name}-${target}${ext}`);
    fs.copyFileSync(built.get(s.built)!, file);
    console.log(`sidecar: ${path.relative(root, file)}`);
    return file;
  });
}

function main(): void {
  const args = parseArgs(process.argv.slice(2));
  if (args.dev) {
    cargo(["build", "--locked", "-p", "agent-scripts", "--bin", "agent-scripts"]);
    console.log("dev: src-tauri/target/debug/agent-scripts");
    return;
  }
  prepareSidecars(args.target ?? hostTarget(), channelOf(process.env.POIMEN_CHANNEL));
}

if (import.meta.main) {
  try {
    main();
  } catch (e) {
    // A failed cargo run already printed its errors; keep its exit code, 2 for usage errors.
    const status = (e as { status?: unknown }).status;
    if (typeof status !== "number") console.error(e instanceof Error ? e.message : e);
    process.exit(typeof status === "number" ? status : 2);
  }
}
