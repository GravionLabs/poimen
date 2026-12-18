// Smoke test of the `srt` in a built package (release.yml): unpacks the package, runs `srt --version` and expects the
// version package.json pins. It runs in a directory with a bunfig.toml preload, which the binary must not load
// (build-srt.mts). A binary that `strip` damaged runs as plain Bun and prints Bun's version, so it fails too.
// Usage: node scripts/smoke-srt.mts <name: srt|srt-rc> <package...>
//   a package is a .deb, .rpm, .AppImage, .dmg or .tar.gz that holds <name>, or the binary itself.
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

/** The files called `name` below `dir`. Symlinks are not followed: a `.dmg` links to `/Applications`. */
export function find(dir: string, name: string): string[] {
  return fs.readdirSync(dir, { withFileTypes: true }).flatMap((e) => {
    const file = path.join(dir, e.name);
    if (e.isDirectory()) return find(file, name);
    return e.isFile() && e.name === name ? [file] : [];
  });
}

/** Unpacks `pkg` below `work` and returns the path of `name` in it. */
function unpack(pkg: string, name: string, work: string): string {
  const run = (cmd: string, args: string[], cwd = work) =>
    execFileSync(cmd, args, { cwd, stdio: ["ignore", "ignore", "inherit"] });
  if (pkg.endsWith(".deb")) run("dpkg-deb", ["-x", pkg, work]);
  else if (pkg.endsWith(".rpm")) run("sh", ["-c", 'rpm2cpio "$1" | cpio -idm', "sh", pkg]);
  else if (pkg.endsWith(".tar.gz")) run("tar", ["-xzf", pkg]);
  else if (pkg.endsWith(".AppImage")) {
    fs.chmodSync(pkg, 0o755);
    run(pkg, ["--appimage-extract"]);
  } else if (pkg.endsWith(".dmg")) {
    const mount = path.join(work, "mount");
    fs.mkdirSync(mount);
    run("hdiutil", ["attach", "-nobrowse", "-readonly", "-mountpoint", mount, pkg]);
    try {
      const [inside] = find(mount, name);
      if (!inside) throw new Error(`no ${name} in ${pkg}`);
      fs.copyFileSync(inside, path.join(work, name));
      fs.chmodSync(path.join(work, name), 0o755);
    } finally {
      run("hdiutil", ["detach", mount]);
    }
    return path.join(work, name);
  } else return pkg;
  const [found] = find(work, name);
  if (!found) throw new Error(`no ${name} in ${pkg}`);
  return found;
}

/** Runs `srt --version` of `pkg` in a directory with a hostile bunfig.toml; throws unless it prints `version`. */
export function smoke(pkg: string, name: string, version: string): void {
  const work = fs.mkdtempSync(path.join(os.tmpdir(), "smoke-srt-"));
  try {
    const cwd = path.join(work, "cwd");
    fs.mkdirSync(cwd);
    fs.writeFileSync(path.join(cwd, "bunfig.toml"), 'preload = ["./preload.js"]\n');
    fs.writeFileSync(path.join(cwd, "preload.js"), 'console.log("preload ran");\n');
    const unpacked = path.join(work, "unpacked");
    fs.mkdirSync(unpacked);
    const srt = unpack(path.resolve(pkg), name, unpacked);
    const out = execFileSync(srt, ["--version"], {
      cwd,
      encoding: "utf8",
    }).trim();
    if (out !== version) {
      throw new Error(`${name} of ${pkg} printed ${JSON.stringify(out)}, expected ${version}`);
    }
    console.log(`ok   ${name} ${out} (${path.basename(pkg)})`);
  } finally {
    fs.rmSync(work, { recursive: true, force: true });
  }
}

if (import.meta.main) {
  const [name, ...packages] = process.argv.slice(2);
  if (!name || packages.length === 0) {
    console.error("usage: smoke-srt.mts <srt|srt-rc> <package...>");
    process.exit(2);
  }
  for (const pkg of packages) smoke(pkg, name, pinnedVersion());
}
