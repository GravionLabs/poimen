import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { TABLE } from "./release-carry.mjs";
import { FILES, setVersion } from "./release-set-version.mjs";
import { PROTOCOL, stamp } from "./release-stamp.mjs";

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

// release.yml without its comment lines.
const releaseWorkflow = () => readRepo(".github/workflows/release.yml").replace(/^ *#.*\n/gm, "");

// The text of one job of release.yml.
function job(name) {
  const workflow = releaseWorkflow();
  const start = workflow.indexOf(`\n  ${name}:\n`);
  assert.ok(start >= 0, `release.yml has the job ${name}`);
  const rest = workflow.slice(start + 1);
  const next = rest.slice(1).search(/\n {2}[A-Za-z0-9_-]+:\n/);
  return next < 0 ? rest : rest.slice(0, next + 1);
}

const BUILDS = ["installers", "server-linux", "server-macos", "cli", "srt"];
const GH_RELEASE = "uses: GravionLabs/ci/versioning/gh-release@v1";
const DRAFT_RELEASE = "uses: GravionLabs/ci/tauri/draft-release@v1";

test("release.yml creates the draft of a version without a commit or a tag", () => {
  for (const name of ["release", "prerelease"]) {
    const text = job(name);
    assert.match(text, /needs: test\n/);
    assert.ok(text.includes(DRAFT_RELEASE), `${name} creates the draft`);
    assert.match(text, /release-id: \$\{\{ steps\.draft\.outputs\.release-id \}\}/);
    assert.doesNotMatch(text, /git push|git commit|git tag|gh-release@|app-token/);
    assert.match(text, /persist-credentials: false/);
  }
  assert.match(
    job("prerelease"),
    /if: \$\{\{ steps\.version\.outputs\.channel == 'rc' \}\}\n {8}id: draft/,
  );
});

test("release.yml builds the commit of the run and writes a stable version into each checkout", () => {
  for (const name of [...BUILDS, "sbom"]) {
    const text = job(name);
    assert.match(text, /ref: \$\{\{ github\.sha \}\}/, name);
    assert.doesNotMatch(text, /ref: .*format\('v/, name);
    const stamp = text.indexOf('run: node scripts/release-stamp.mjs "$STABLE_VERSION"');
    assert.ok(stamp > text.indexOf("actions/checkout@"), `${name} writes the version`);
    assert.ok(stamp < text.indexOf("gh release upload") || name === "installers", name);
    assert.match(
      text,
      /if: \$\{\{ needs\.release\.outputs\.version != '' \}\}\n(?: {8}shell: bash\n)? {8}env:\n {10}STABLE_VERSION: \$\{\{ needs\.release\.outputs\.version \}\}/,
      name,
    );
    for (const build of [
      "cargo build",
      "prepare-sidecar.sh",
      "tauri/installers@",
      "build-srt.mts",
    ]) {
      const at = text.indexOf(build);
      assert.ok(at < 0 || at > stamp, `${name}: ${build} after the version`);
    }
  }
});

test("release.yml uploads into the draft only while it is the draft of the run", () => {
  for (const name of [...BUILDS, "sbom", "checksums"]) {
    const text = job(name);
    const check = text.indexOf('run: bash scripts/release-draft-check.sh "$TAG"');
    const upload = text.search(/gh release upload|uses: GravionLabs\/ci\/tauri\/installers@/);
    assert.ok(check > 0 && check < upload, `${name} checks before it uploads`);
  }
});

test("release.yml attaches the SBOM to the draft before the checksums", () => {
  assert.match(job("sbom"), /uses: GravionLabs\/ci\/sbom\/generate@v1/);
  assert.match(job("sbom"), /gh release upload "\$TAG" "\$RUNNER_TEMP\/sbom\.spdx\.json"/);
  assert.match(job("checksums"), /needs: \[.*\bsbom\]\n/);
  assert.match(job("checksums"), /needs\.sbom\.result == 'success'/);
  assert.match(job("publish"), /sbom: "false"/);
});

test("release.yml commits, tags and publishes in one job after every build and the checksums", () => {
  const workflow = releaseWorkflow();
  assert.doesNotMatch(workflow, /^\s*sed -i .*Cargo\.lock/m, "no sed of its own for the lock");
  assert.doesNotMatch(workflow, /git push origin HEAD:main|git tag /);
  assert.equal(workflow.split(GH_RELEASE).length, 2, "one gh-release step");
  const publish = job("publish");
  assert.ok(publish.includes(GH_RELEASE));
  for (const name of [...BUILDS, "checksums"])
    assert.match(publish, new RegExp(`needs: \\[.*\\b${name}\\b`));
  assert.match(publish, /needs\.checksums\.result == 'success'/);
  assert.match(publish, /expected-commit: \$\{\{ github\.sha \}\}/);
  assert.match(
    publish,
    /version-command: .*'node scripts\/release-stamp\.mjs "\$VERSION"' \|\| ''/,
  );
  assert.match(
    publish,
    /update-changelog: \$\{\{ needs\.release\.outputs\.version != '' && 'true' \|\| 'false' \}\}/,
  );
  assert.doesNotMatch(publish, /publish: "false"/, "gh-release publishes");
  assert.match(publish, /close-issues: "false"/);
  assert.match(publish, /close-milestones: "false"/);
  assert.match(
    publish,
    /actions\/create-github-app-token@/,
    "a token of its own, valid for an hour",
  );
});

test("release.yml carries, closes and packages only after the publishing", () => {
  for (const name of ["release-next-version", "close-delivered", "homebrew", "aur"]) {
    assert.match(job(name), /needs: \[[^\]]*\bpublish\]\n/, name);
    assert.match(job(name), /needs\.publish\.result == 'success'/, name);
  }
  assert.match(job("close-delivered"), /close-release-issues@v1/);
  assert.match(job("close-delivered"), /close-milestones@v1/);
  const carry = job("release-next-version");
  assert.match(carry, /node scripts\/release-carry\.mjs "\$VERSION"/);
  assert.match(carry, /fetch-depth: 0/);
  assert.match(carry, /permission-workflows: write/);
  assert.doesNotMatch(carry, /skip ci/, "the head of the release PR must run its checks");
  assert.doesNotMatch(readRepo("scripts/release-carry.mjs"), /skip ci|"ours"|=ours|-s ours/);
});

test("release.yml checks a pre-release version before the draft is created", () => {
  const text = job("prerelease");
  const check = text.indexOf('node scripts/release-check-version.mjs "$VERSION"');
  assert.ok(check > 0, "the job runs the check");
  assert.ok(check < text.indexOf(DRAFT_RELEASE), "before the draft");
  assert.match(text, /fetch-depth: 0/);
});

test("release.yml summarizes a release that stays a draft without a kept tag", () => {
  const text = job("failed-release");
  assert.match(text, /needs\.publish\.result != 'success'/);
  assert.match(text, /nothing was committed or tagged/);
  assert.doesNotMatch(text, /tag and the draft are kept/);
});

test("release-stamp.mjs writes the version and the protocol table, as the release commit holds them", () => {
  const scratch = mkdtempSync(join(tmpdir(), "scratch."));
  try {
    copyManifests(scratch);
    for (const path of [PROTOCOL, TABLE]) {
      mkdirSync(join(scratch, dirname(path)), { recursive: true });
      writeFileSync(join(scratch, path), readRepo(path));
    }
    // A Windows runner checks the files out with CRLF.
    for (const path of [FILES.cargoToml, FILES.cargoLock, PROTOCOL]) {
      writeFileSync(join(scratch, path), readRepo(path).replace(/\r?\n/g, "\r\n"));
    }
    const script = join(root, "scripts/release-stamp.mjs");
    execFileSync(process.execPath, [script, "9.9.9", scratch]);
    const read = (path) => readFileSync(join(scratch, path), "utf8");
    const lf = (path) => read(path).replace(/\r\n/g, "\n");
    assert.equal(workspaceVersion(lf(FILES.cargoToml)), "9.9.9");
    assert.deepEqual(drift(lf(FILES.cargoToml), lf(FILES.cargoLock)), []);
    assert.match(read(FILES.cargoLock), /version = "9\.9\.9"\r\n/);
    const protocol = Number(/PROTOCOL_VERSION: u32 = ([0-9]+)/.exec(read(PROTOCOL))[1]);
    const before = JSON.parse(readRepo(TABLE));
    assert.deepEqual(JSON.parse(read(TABLE)), { ...before, "v9.9.9": protocol });
    // Only the new row changes the table, in the layout it has.
    assert.equal(read(TABLE).split("\n").length, readRepo(TABLE).split("\n").length + 1);
    assert.throws(() => stamp(scratch, "9.9.9-rc001"), /unexpected version/);
    writeFileSync(join(scratch, PROTOCOL), "// nothing here\n");
    assert.throws(() => stamp(scratch, "9.9.10"), /no PROTOCOL_VERSION/);
    assert.equal(
      workspaceVersion(lf(FILES.cargoToml)),
      "9.9.9",
      "nothing written without a protocol",
    );
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});

test("release-draft-check.sh passes only for the draft of the commit of the run", () => {
  const scratch = mkdtempSync(join(tmpdir(), "scratch."));
  try {
    writeFileSync(join(scratch, "gh"), '#!/usr/bin/env bash\necho "$STATE"\n', { mode: 0o755 });
    const run = (state) =>
      spawnSync("bash", [join(root, "scripts/release-draft-check.sh"), "v9.9.9"], {
        encoding: "utf8",
        env: {
          ...process.env,
          PATH: `${scratch}:${process.env.PATH}`,
          STATE: state,
          GITHUB_SHA: "aaa",
          GITHUB_REPOSITORY: "o/r",
        },
      });
    assert.equal(run("true aaa").status, 0);
    for (const state of ["true bbb", "false aaa"]) {
      const done = run(state);
      assert.equal(done.status, 1, state);
      assert.match(done.stderr, /::error::/);
    }
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
});

// gh-release runs the version command and then adds every file of its checkout; git-cliff-action writes there.
test("the release commit does not take up the output of git-cliff-action", () => {
  const done = spawnSync("git", ["check-ignore", "-q", "git-cliff/CHANGELOG.md"], { cwd: root });
  assert.equal(done.status, 0);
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
