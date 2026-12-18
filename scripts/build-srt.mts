// Compiles `srt` (`@anthropic-ai/sandbox-runtime`, ADR 0044) into one binary with `bun build --compile`, so no machine
// needs Node. The version is the exact devDependency of package.json (Renovate updates it). Needs `pnpm install` and
// Bun >= 1.4 on the PATH; Bun cross-compiles, so any host builds any of the platforms.
// Usage: node scripts/build-srt.mts <platform> <outfile>
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
export const ENTRY = "node_modules/@anthropic-ai/sandbox-runtime/dist/cli.js";

/** Platform of the release asset -> Bun target. x64 is `baseline`: it also runs on CPUs without AVX2. */
const PLATFORMS: Record<string, string> = {
  "linux-x64": "bun-linux-x64-baseline",
  "linux-arm64": "bun-linux-arm64",
  "macos-x64": "bun-darwin-x64-baseline",
  "macos-arm64": "bun-darwin-arm64",
};

/** The arguments of `bun` for one platform. */
export function bunArgs(platform: string, outfile: string): string[] {
  const target = PLATFORMS[platform];
  if (!target) throw new Error(`no srt build for platform '${platform}'`);
  return [
    "build",
    "--compile",
    // A compiled Bun program loads bunfig.toml (with its `preload` scripts) and .env from the working directory by
    // default. srt starts in an agent's worktree, so that would run the worktree's code outside the sandbox.
    "--no-compile-autoload-bunfig",
    "--no-compile-autoload-dotenv",
    `--target=${target}`,
    ENTRY,
    "--outfile",
    outfile,
  ];
}

if (import.meta.main) {
  const [platform, outfile] = process.argv.slice(2);
  if (!platform || !outfile) {
    console.error("usage: build-srt.mts <platform> <outfile>");
    process.exit(2);
  }
  const out = path.resolve(outfile);
  fs.mkdirSync(path.dirname(out), { recursive: true });
  const args = bunArgs(platform, out);
  console.log(`$ bun ${args.join(" ")}`);
  execFileSync("bun", args, { cwd: root, stdio: "inherit" });
}
