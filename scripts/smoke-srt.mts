// Smoke test of a built `srt` asset (release.yml): unpacks it, runs `srt --version` and expects the version
// package.json pins. It runs in a directory with a bunfig.toml preload, which the binary must not load
// (build-srt.mts). A binary that `strip` damaged runs as plain Bun and prints Bun's version, so it fails too.
// Usage: node scripts/smoke-srt.mts <srt-<platform>.tar.gz>
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

export function pinnedVersion(): string {
  const manifest = JSON.parse(fs.readFileSync(path.join(root, "package.json"), "utf8"));
  return manifest.devDependencies["@anthropic-ai/sandbox-runtime"];
}

/** Runs `srt --version` of `asset` in a directory with a hostile bunfig.toml; throws unless it prints `version`. */
export function smoke(asset: string, version: string): void {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), "smoke-srt-"));
  try {
    const cwd = path.join(work, "cwd");
    fs.mkdirSync(cwd);
    fs.writeFileSync(path.join(cwd, "bunfig.toml"), 'preload = ["./preload.js"]\n');
    fs.writeFileSync(path.join(cwd, "preload.js"), 'console.log("preload ran");\n');
    execFileSync("tar", ["-xzf", path.resolve(asset), "-C", work]);
    const out = execFileSync(path.join(work, "srt"), ["--version"], {
      cwd,
      encoding: "utf8",
    }).trim();
    if (out !== version) {
      throw new Error(`srt of ${asset} printed ${JSON.stringify(out)}, expected ${version}`);
    }
    console.log(`ok   srt ${out} (${path.basename(asset)})`);
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
}

if (import.meta.main) {
  const [asset] = process.argv.slice(2);
  if (!asset) {
    console.error("usage: smoke-srt.mts <srt-<platform>.tar.gz>");
    process.exit(2);
  }
  smoke(asset, pinnedVersion());
}
