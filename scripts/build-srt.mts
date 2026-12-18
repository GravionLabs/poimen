// Compiles `srt` (`@anthropic-ai/sandbox-runtime`, ADR 0044) into one binary with `bun build --compile`, so no machine
// needs Node. The version is the exact devDependency of package.json (Renovate updates it). Needs `pnpm install` and
// Bun >= 1.4 on the PATH; Bun cross-compiles, so any host builds any of the targets.
// Usage: node scripts/build-srt.mts <rust-target-triple> <outfile>
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
export const ENTRY = "node_modules/@anthropic-ai/sandbox-runtime/dist/cli.js";

/** Rust target triple -> Bun target. x64 is `baseline`: it also runs on CPUs without AVX2. */
const TARGETS: Record<string, string> = {
  "x86_64-unknown-linux-gnu": "bun-linux-x64-baseline",
  // The musl archives get a glibc `srt` too: Bun's musl builds need libstdc++ and do not run on glibc hosts.
  "x86_64-unknown-linux-musl": "bun-linux-x64-baseline",
  "aarch64-unknown-linux-gnu": "bun-linux-arm64",
  "aarch64-unknown-linux-musl": "bun-linux-arm64",
  "x86_64-apple-darwin": "bun-darwin-x64-baseline",
  "aarch64-apple-darwin": "bun-darwin-arm64",
};

/** The arguments of `bun` for one target. */
export function bunArgs(target: string, outfile: string): string[] {
  const bunTarget = TARGETS[target];
  if (!bunTarget) throw new Error(`no srt build for target '${target}'`);
  return [
    "build",
    "--compile",
    // A compiled Bun program loads bunfig.toml (with its `preload` scripts) and .env from the working directory by
    // default. srt starts in an agent's worktree, so that would run the worktree's code outside the sandbox.
    "--no-compile-autoload-bunfig",
    "--no-compile-autoload-dotenv",
    `--target=${bunTarget}`,
    ENTRY,
    "--outfile",
    outfile,
  ];
}

if (import.meta.main) {
  const [target, outfile] = process.argv.slice(2);
  if (!target || !outfile) {
    console.error("usage: build-srt.mts <rust-target-triple> <outfile>");
    process.exit(2);
  }
  const out = path.resolve(outfile);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  const args = bunArgs(target, out);
  console.log(`$ bun ${args.join(" ")}`);
  execFileSync("bun", args, { cwd: root, stdio: "inherit" });
}
