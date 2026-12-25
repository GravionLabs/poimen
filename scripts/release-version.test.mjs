import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { FILES, setVersion } from "./release-set-version.mjs";

// The release job writes one version into every poimen* crate of src-tauri/Cargo.lock and into the workspace
// (#477 #620 #1197 #1251 #2064). A stale lock makes a --locked release job fail, so the drift is checked here on
// the static files: cargo would rewrite a stale lock and hide it.
const root = fileURLToPath(new URL("../", import.meta.url));
const readRepo = (path) => readFileSync(join(root, path), "utf8");

// The version of [workspace.package] in Cargo.toml.
function workspaceVersion(cargoToml) {
  let inWorkspacePackage = false;
  for (const line of cargoToml.split("\n")) {
    if (line.startsWith("[")) inWorkspacePackage = line.trim() === "[workspace.package]";
    const match = inWorkspacePackage && line.match(/^version = "([^"]*)"/);
    if (match) return match[1];
  }
  return undefined;
}

// The name and version of every [[package]] entry of Cargo.lock named poimen or poimen-*.
function poimenPackages(cargoLock) {
  const packages = [];
  for (const block of cargoLock.split(/^\[\[package\]\]$/m).slice(1)) {
    const name = block.match(/^name = "([^"]*)"$/m)?.[1];
    const version = block.match(/^version = "([^"]*)"$/m)?.[1];
    if (name === "poimen" || name?.startsWith("poimen-")) packages.push({ name, version });
  }
  return packages;
}

// The poimen* entries whose version is not the workspace version.
function drift(cargoToml, cargoLock) {
  const expected = workspaceVersion(cargoToml);
  return poimenPackages(cargoLock).filter((pkg) => pkg.version !== expected);
}

test("a poimen* entry at another version than the workspace is reported by name", () => {
  const cargoToml = `[package]\nname = "x"\nversion = "9.9.9"\n\n[workspace.package]\nversion = "0.2.0"\nedition = "2024"\n`;
  const cargoLock = [
    "version = 4",
    "",
    "[[package]]",
    'name = "poimen"',
    'version = "0.2.0"',
    "",
    "[[package]]",
    'name = "poimen-core"',
    'version = "0.1.0"',
    "",
    "[[package]]",
    'name = "poimen-link"',
    'version = "0.2.0"',
    "",
    "[[package]]",
    'name = "poimenx"',
    'version = "0.1.0"',
    "",
    "[[package]]",
    'name = "serde"',
    'version = "0.1.0"',
    "",
  ].join("\n");
  assert.deepEqual(drift(cargoToml, cargoLock), [{ name: "poimen-core", version: "0.1.0" }]);
});

test("a lock with every poimen* entry at the workspace version has no drift", () => {
  const cargoToml = `[workspace.package]\nversion = "1.2.3"\n`;
  const cargoLock = `[[package]]\nname = "poimen-server"\nversion = "1.2.3"\n\n[[package]]\nname = "poimen"\nversion = "1.2.3"\n`;
  assert.deepEqual(drift(cargoToml, cargoLock), []);
});

test("the real Cargo.lock carries the workspace version in every poimen* entry", () => {
  const cargoToml = readRepo("src-tauri/Cargo.toml");
  const cargoLock = readRepo("src-tauri/Cargo.lock");
  assert.ok(workspaceVersion(cargoToml), "[workspace.package] has a version");
  assert.ok(poimenPackages(cargoLock).length > 0, "the lock has poimen* entries");
  assert.deepEqual(drift(cargoToml, cargoLock), []);
});

// A copy of the four manifests of the repository in a scratch folder.
function copyManifests(scratch) {
  for (const path of Object.values(FILES)) {
    mkdirSync(join(scratch, dirname(path)), { recursive: true });
    writeFileSync(join(scratch, path), readRepo(path));
  }
}

test("release-set-version.mjs writes the workspace, every poimen* entry and both JSON manifests", () => {
  const scratch = mkdtempSync(join(tmpdir(), "scratch."));
  try {
    copyManifests(scratch);
    execFileSync(process.execPath, [
      join(root, "scripts/release-set-version.mjs"),
      "9.9.9",
      scratch,
    ]);
    const read = (path) => readFileSync(join(scratch, path), "utf8");
    const cargoToml = read(FILES.cargoToml);
    const cargoLock = read(FILES.cargoLock);
    assert.equal(workspaceVersion(cargoToml), "9.9.9");
    assert.ok(poimenPackages(cargoLock).length > 0, "the lock has poimen* entries");
    assert.deepEqual(drift(cargoToml, cargoLock), []);
    assert.equal(JSON.parse(read(FILES.packageJson)).version, "9.9.9");
    assert.equal(JSON.parse(read(FILES.tauriConf)).version, "9.9.9");
    // Only version lines change.
    const changed = (path) => {
      const before = readRepo(path).split("\n");
      return read(path)
        .split("\n")
        .filter((line, i) => line !== before[i]);
    };
    for (const path of Object.values(FILES)) {
      for (const line of changed(path)) assert.match(line, /version"?:? =? ?"9\.9\.9"/);
    }
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});

test("release-set-version.mjs refuses a version that is not x.y.z", () => {
  assert.throws(() => setVersion(tmpdir(), "1.2.3-rc001"), /unexpected version/);
  assert.throws(() => setVersion(tmpdir(), undefined), /unexpected version/);
});

test("release.yml sets the version with the script on main and on release/next", () => {
  const workflow = readRepo(".github/workflows/release.yml");
  assert.doesNotMatch(workflow, /^\s*sed -i .*Cargo\.lock/m, "no sed of its own for the lock");
  const release = workflow.slice(
    workflow.indexOf("\n  release:\n"),
    workflow.indexOf("\n  release-next-version:\n"),
  );
  assert.match(release, /node scripts\/release-set-version\.mjs "\$VERSION"/);
  assert.match(release, /git push origin HEAD:main/);
  const carry = workflow.slice(
    workflow.indexOf("\n  release-next-version:\n"),
    workflow.indexOf("\n  prerelease:\n"),
  );
  assert.match(carry, /needs: release\n/);
  assert.match(carry, /node scripts\/release-carry\.mjs "\$VERSION"/);
  assert.match(carry, /fetch-depth: 0/);
  assert.match(carry, /permission-workflows: write/);
  assert.doesNotMatch(carry, /skip ci/, "the head of the release PR must run its checks");
  assert.doesNotMatch(readRepo("scripts/release-carry.mjs"), /skip ci|"ours"|=ours|-s ours/);
});

test("release.yml checks a pre-release version before anything is tagged", () => {
  const workflow = readRepo(".github/workflows/release.yml");
  const job = workflow.slice(
    workflow.indexOf("\n  prerelease:\n"),
    workflow.indexOf("\n  installers:\n"),
  );
  const check = job.indexOf('node scripts/release-check-version.mjs "$VERSION"');
  assert.ok(check > 0, "the job runs the check");
  assert.ok(check < job.indexOf("gh-release@v1"), "before the tag and the release");
  assert.match(job, /fetch-depth: 0/);
});

test("release.yml keeps a release a draft until publish and closes issues only after it", () => {
  const workflow = readRepo(".github/workflows/release.yml");
  const creates = workflow.split("uses: GravionLabs/ci/versioning/gh-release@v1").slice(1);
  assert.equal(creates.length, 2, "stable and rc");
  for (const step of creates) {
    const inputs = step.slice(0, step.indexOf("- name:"));
    assert.match(inputs, /publish: "false"/);
    assert.match(inputs, /close-issues: "false"/);
    assert.match(inputs, /close-milestones: "false"/);
  }
  const close = workflow.slice(
    workflow.indexOf("\n  close-delivered:\n"),
    workflow.indexOf("\n  homebrew:\n"),
  );
  assert.match(close, /needs: \[release, publish\]\n/);
  assert.match(close, /needs\.publish\.result == 'success'/);
  assert.match(close, /close-release-issues@v1/);
  assert.match(close, /close-milestones@v1/);
});

// #2284: the release PR is checked on its merge ref. Release on main, a new crate on release/next, then the merge.
test("a crate added on release/next after a release has no drift on the merge ref of the release PR", () => {
  const repo = mkdtempSync(join(tmpdir(), "scratch."));
  const git = (...args) =>
    execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.invalid", ...args], {
      cwd: repo,
      encoding: "utf8",
    });
  const lock = (versions) =>
    [
      "version = 4",
      ...Object.entries(versions).flatMap(([name, version]) => [
        "",
        "[[package]]",
        `name = "${name}"`,
        `version = "${version}"`,
      ]),
    ].join("\n") + "\n";
  const write = (path, text) => {
    mkdirSync(join(repo, dirname(path)), { recursive: true });
    writeFileSync(join(repo, path), text);
  };
  const manifests = (version) => {
    write(
      FILES.cargoToml,
      `[workspace]\nmembers = ["."]\n\n[workspace.package]\nversion = "${version}"\n`,
    );
    write(FILES.packageJson, `{\n  "name": "poimen",\n  "version": "${version}"\n}\n`);
    write(FILES.tauriConf, `{\n  "productName": "Poimen",\n  "version": "${version}"\n}\n`);
  };
  try {
    git("init", "-q", "-b", "main");
    manifests("0.1.0");
    write(FILES.cargoLock, lock({ "poimen-app": "0.1.0", "poimen-core": "0.1.0", serde: "1.0.0" }));
    git("add", "-A");
    git("commit", "-qm", "base");
    git("branch", "release/next");
    // The release job on main.
    setVersion(repo, "0.2.0");
    git("commit", "-qam", "chore(release): set version 0.2.0");
    // The carry job: the same version on release/next.
    git("switch", "-q", "release/next");
    setVersion(repo, "0.2.0");
    git("commit", "-qam", "chore(release): set version 0.2.0 on release/next");
    // A work PR adds a crate; cargo writes the workspace version into its lock entry.
    const current = readFileSync(join(repo, FILES.cargoLock), "utf8");
    write(
      FILES.cargoLock,
      current +
        `\n[[package]]\nname = "poimen-mobile"\nversion = "${workspaceVersion(readFileSync(join(repo, FILES.cargoToml), "utf8"))}"\n`,
    );
    git("commit", "-qam", "feat: phone crate");
    // The merge ref of the release PR.
    git("switch", "-q", "main");
    git("merge", "-q", "--no-edit", "release/next");
    const cargoToml = readFileSync(join(repo, FILES.cargoToml), "utf8");
    const cargoLock = readFileSync(join(repo, FILES.cargoLock), "utf8");
    assert.equal(workspaceVersion(cargoToml), "0.2.0");
    assert.deepEqual(drift(cargoToml, cargoLock), []);
    assert.deepEqual(
      poimenPackages(cargoLock).map((pkg) => pkg.name),
      ["poimen-app", "poimen-core", "poimen-mobile"],
    );
  } finally {
    rmSync(repo, { recursive: true, force: true });
  }
});
