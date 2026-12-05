// `pnpm portable [--target <triple>]` builds a complete app directory that runs without an installer (#1660):
// dist/portable/poimen-portable-<version>-<target>/ with the app executable next to poimen-server, poimen-pty-host,
// the CLI poimen and agent-scripts, under the plain names the app and the server look for beside their own
// executable (`poimen_server.rs::resolve`, `agent_scripts_bin.rs`), as an installer lays them out. With
// POIMEN_CHANNEL=rc it builds Poimen RC (overlay src-tauri/tauri.rc.conf.json, `-rc` names).
// No updater (the update archives come from the release-only bundle config) and on macOS no .app bundle.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import {
  appDir,
  buildSidecars,
  channelOf,
  exeSuffix,
  hostTarget,
  root,
  sidecars,
  type Channel,
} from "./prepare-sidecar.mts";

export interface Args {
  target?: string;
}

export function parseArgs(argv: string[]): Args {
  const args = argv.filter((a) => a !== "--");
  const out: Args = {};
  for (let i = 0; i < args.length; i++) {
    const a = args[i];
    if (a === "--target") {
      const value = args[++i];
      if (!value || value.startsWith("-")) throw new Error("--target needs a target triple");
      out.target = value;
    } else if (a.startsWith("--target=")) {
      out.target = a.slice("--target=".length);
    } else {
      throw new Error(`unknown argument '${a}' (usage: pnpm portable [--target <triple>])`);
    }
  }
  return out;
}

/** Candidate names of the app executable after `tauri build`: mainBinaryName of the channel's overlay, then the
 * cargo name poimen-app. */
export function appBinaries(channel: Channel): string[] {
  return channel === "rc" ? ["poimen-rc", "poimen-app"] : ["poimen-app"];
}

export function outputDir(version: string, target: string, channel: Channel): string {
  const name = channel === "rc" ? "poimen-rc-portable" : "poimen-portable";
  return path.join(root, "dist", "portable", `${name}-${version}-${target}`);
}

/** Source -> file name in the portable directory; `built` maps cargo binary names to their release paths. */
export function layout(
  appExe: string,
  appName: string,
  built: Map<string, string>,
  target: string,
  channel: Channel,
): Array<{ from: string; name: string }> {
  const ext = exeSuffix(target);
  return [
    { from: appExe, name: appName },
    ...sidecars(channel).map((s) => ({ from: built.get(s.built)!, name: s.name + ext })),
  ];
}

function readVersion(): string {
  const conf = JSON.parse(fs.readFileSync(path.join(appDir, "tauri.conf.json"), "utf8")) as {
    version: string;
  };
  return conf.version;
}

function tauriBuild(target: string, channel: Channel): void {
  const args = ["exec", "tauri", "build", "--no-bundle", "--target", target];
  if (channel === "rc") args.push("--config", "src-tauri/tauri.rc.conf.json");
  console.log(`$ pnpm ${args.join(" ")}`);
  // pnpm is pnpm.cmd on Windows, which only a shell runs; the arguments hold no shell characters.
  execFileSync("pnpm", args, { cwd: root, stdio: "inherit", shell: process.platform === "win32" });
}

function main(): void {
  const args = parseArgs(process.argv.slice(2));
  const channel = channelOf(process.env.POIMEN_CHANNEL);
  const target = args.target ?? hostTarget();
  const ext = exeSuffix(target);

  const built = buildSidecars(target);
  tauriBuild(target, channel);

  const release = path.join(appDir, "target", target, "release");
  const candidates = appBinaries(channel).map((name) => path.join(release, name + ext));
  const found = candidates.find((file) => fs.existsSync(file));
  if (!found) throw new Error(`tauri build left no app executable: ${candidates.join(", ")}`);
  // The rc overlay's mainBinaryName names the app; a fallback to poimen-app is renamed to it.
  const appExe = found;
  const appName = path.basename(candidates[0]);

  const dir = outputDir(readVersion(), target, channel);
  fs.rmSync(dir, { recursive: true, force: true });
  fs.mkdirSync(dir, { recursive: true });
  for (const { from, name } of layout(appExe, appName, built, target, channel)) {
    const to = path.join(dir, name);
    fs.copyFileSync(from, to);
    fs.chmodSync(to, 0o755);
  }
  console.log(`portable: ${path.relative(root, dir)}`);
  console.log(`start:    ${path.join(path.relative(root, dir), appName)}`);
}

if (import.meta.main) {
  try {
    main();
  } catch (e) {
    const status = (e as { status?: unknown }).status;
    if (typeof status !== "number") console.error(e instanceof Error ? e.message : e);
    process.exit(typeof status === "number" ? status : 2);
  }
}
