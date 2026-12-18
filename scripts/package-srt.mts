// Packs a built `srt` (build-srt.mts) into its release asset, with the license texts of srt (from the npm package) and
// of the Bun runtime inside the binary (LICENSE.md of the tag of the `bun` on the PATH, so it needs the network).
// Usage: node scripts/package-srt.mts <binary> <asset.tar.gz>
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const SRT_LICENSE = path.join(root, "node_modules/@anthropic-ai/sandbox-runtime/LICENSE");

export const bunLicenseUrl = (version: string) =>
  `https://raw.githubusercontent.com/oven-sh/bun/bun-v${version}/LICENSE.md`;

/** Writes `asset` with `srt`, `LICENSE-srt` and `LICENSE-bun.md`. */
export function pack(binary: string, asset: string, bunLicense: string, srtLicense = SRT_LICENSE) {
  const stage = fs.mkdtempSync(path.join(os.tmpdir(), "package-srt-"));
  try {
    fs.copyFileSync(binary, path.join(stage, "srt"));
    fs.chmodSync(path.join(stage, "srt"), 0o755);
    fs.copyFileSync(srtLicense, path.join(stage, "LICENSE-srt"));
    fs.writeFileSync(path.join(stage, "LICENSE-bun.md"), bunLicense);
    const out = path.resolve(asset);
    fs.mkdirSync(path.dirname(out), { recursive: true });
    // COPYFILE_DISABLE: no AppleDouble files (._*) in an archive made on macOS.
    execFileSync("tar", ["-C", stage, "-czf", out, "srt", "LICENSE-srt", "LICENSE-bun.md"], {
      env: { ...process.env, COPYFILE_DISABLE: "1" },
    });
  } finally {
    fs.rmSync(stage, { recursive: true, force: true });
  }
}

if (import.meta.main) {
  const [binary, asset] = process.argv.slice(2);
  if (!binary || !asset) {
    console.error("usage: package-srt.mts <binary> <asset.tar.gz>");
    process.exit(2);
  }
  const version = execFileSync("bun", ["--version"], { encoding: "utf8" }).trim();
  const response = await fetch(bunLicenseUrl(version));
  if (!response.ok) throw new Error(`${response.status} for ${response.url}`);
  pack(binary, asset, await response.text());
}
