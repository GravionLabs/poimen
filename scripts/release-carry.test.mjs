// The stable release on release/next (scripts/release-carry.mjs) and the pre-release version check
// (scripts/release-check-version.mjs), on temporary git repositories. GitVersion is not available here, so the tests
// look at what it reads: whether the stable tag is an ancestor of the branch.
import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { chmodSync, mkdirSync, mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { dirname, join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { carry, TABLE } from "./release-carry.mjs";
import { checkVersion } from "./release-check-version.mjs";
import { FILES, setVersion } from "./release-set-version.mjs";

const script = (name) => fileURLToPath(new URL(name, import.meta.url));

// The runner and a developer's machine must give the same git: no user or system config.
Object.assign(process.env, {
  GIT_CONFIG_GLOBAL: "/dev/null",
  GIT_CONFIG_NOSYSTEM: "1",
  GIT_AUTHOR_NAME: "t",
  GIT_AUTHOR_EMAIL: "t@example.invalid",
  GIT_COMMITTER_NAME: "t",
  GIT_COMMITTER_EMAIL: "t@example.invalid",
});

const quiet = { log: () => {}, retryDelayMs: 0 };

// A remote with main at the stable release 0.2.0 and release/next behind it, and the job's checkout of main.
function setup(t, { releaseNext = () => {}, hotfix = () => {}, noBranch = false } = {}) {
  const scratch = mkdtempSync(join(tmpdir(), "scratch."));
  t.after(() => rmSync(scratch, { recursive: true, force: true }));
  const remote = join(scratch, "remote.git");
  const repo = join(scratch, "repo");
  execFileSync("git", ["init", "-q", "--bare", "-b", "main", remote]);
  execFileSync("git", ["init", "-q", "-b", "main", repo]);
  const git = (...args) => execFileSync("git", args, { cwd: repo, encoding: "utf8" }).trim();
  const write = (path, text) => {
    mkdirSync(join(repo, dirname(path)), { recursive: true });
    writeFileSync(join(repo, path), text);
  };
  const read = (path) => readFileSync(join(repo, path), "utf8");
  const commit = (message) => {
    git("add", "-A");
    git("commit", "-qm", message);
  };
  const entry = (name) => `\n[[package]]\nname = "${name}"\nversion = "0.1.0"\n`;

  write(FILES.cargoToml, `[workspace.package]\nversion = "0.1.0"\n`);
  write(FILES.packageJson, `{\n  "name": "poimen",\n  "version": "0.1.0"\n}\n`);
  write(FILES.tauriConf, `{\n  "productName": "Poimen",\n  "version": "0.1.0"\n}\n`);
  write(FILES.cargoLock, `version = 4\n${entry("poimen-core")}`);
  write(TABLE, `{\n  "v0.1.0": 1\n}\n`);
  write("CHANGELOG.md", "## 0.1.0\n");
  write("shared.txt", "base\n");
  commit("base");
  git("tag", "v0.1.0");
  git("remote", "add", "origin", remote);

  git("switch", "-qc", "release/next");
  write("feature.txt", "new\n");
  releaseNext({ write, read, entry });
  commit("feat: work on release/next");
  if (!noBranch) git("push", "-q", "origin", "release/next");

  // The stable release on main: a hotfix, the version commit and the changelog commit with the tag.
  git("switch", "-q", "main");
  write("hotfix.txt", "fixed\n");
  hotfix({ write, read });
  commit("fix: hotfix");
  setVersion(repo, "0.2.0");
  write(TABLE, `{\n  "v0.1.0": 1,\n  "v0.2.0": 2\n}\n`);
  commit("chore(release): set version 0.2.0");
  write("CHANGELOG.md", "## 0.2.0\n\n## 0.1.0\n");
  commit("chore(release): changelog");
  git("tag", "v0.2.0");
  git("push", "-q", "origin", "main", "--tags");

  const show = (path) => git("show", `release/next:${path}`);
  const head = () =>
    execFileSync("git", ["--git-dir", remote, "rev-parse", "release/next"], {
      encoding: "utf8",
    }).trim();
  const fetch = () => git("fetch", "-q", "origin", "+release/next:release/next");
  // The job's checkout is on main; the tests switch back before they run it again.
  const again = () => git("switch", "-q", "main");
  const isAncestor = (a, b) =>
    spawnSync("git", ["merge-base", "--is-ancestor", a, b], { cwd: repo }).status === 0;
  return { scratch, remote, repo, git, show, head, fetch, again, isAncestor, entry };
}

function versions(show) {
  return [
    show(FILES.cargoToml).match(/version = "([^"]*)"/)[1],
    JSON.parse(show(FILES.packageJson)).version,
    JSON.parse(show(FILES.tauriConf)).version,
    ...[...show(FILES.cargoLock).matchAll(/name = "poimen[^\n]*\nversion = "([^"]*)"/g)].map(
      (match) => match[1],
    ),
  ];
}

test("the tag is merged with a merge commit and both sides are kept", async (t) => {
  const r = setup(t);
  const before = r.head();
  await carry(r.repo, "0.2.0", quiet);
  r.again();
  r.fetch();
  assert.ok(r.isAncestor("v0.2.0", "release/next"));
  assert.equal(
    r.git("describe", "--tags", "--abbrev=0", "--exclude", "*-*", "release/next"),
    "v0.2.0",
  );
  const merge = r.git("rev-list", "--merges", "--parents", `${before}..release/next`).split(" ");
  assert.deepEqual(merge.slice(1), [before, r.git("rev-parse", "v0.2.0")]);
  assert.equal(r.show("feature.txt"), "new");
  assert.equal(r.show("hotfix.txt"), "fixed");
  assert.equal(r.show("CHANGELOG.md"), "## 0.2.0\n\n## 0.1.0");
  assert.equal(JSON.parse(r.show(TABLE))["v0.2.0"], 2);
  assert.deepEqual(versions(r.show), ["0.2.0", "0.2.0", "0.2.0", "0.2.0"]);
});

test("a crate that exists only on release/next gets the released version", async (t) => {
  const r = setup(t, {
    releaseNext: ({ write, read, entry }) =>
      write(FILES.cargoLock, read(FILES.cargoLock) + entry("poimen-mobile")),
  });
  await carry(r.repo, "0.2.0", quiet);
  r.fetch();
  assert.ok(r.isAncestor("v0.2.0", "release/next"));
  assert.match(r.show(FILES.cargoLock), /name = "poimen-mobile"/);
  assert.deepEqual(versions(r.show), ["0.2.0", "0.2.0", "0.2.0", "0.2.0", "0.2.0"]);
});

test("a change next to a version line of package.json is kept on both sides", async (t) => {
  const r = setup(t, {
    releaseNext: ({ write, read }) =>
      write(
        FILES.packageJson,
        read(FILES.packageJson).replace(`"0.1.0"\n`, `"0.1.0",\n  "type": "module"\n`),
      ),
  });
  await carry(r.repo, "0.2.0", quiet);
  r.fetch();
  assert.ok(r.isAncestor("v0.2.0", "release/next"));
  assert.deepEqual(JSON.parse(r.show(FILES.packageJson)), {
    name: "poimen",
    version: "0.2.0",
    type: "module",
  });
});

test("another conflict in a version file is still a conflict", async (t) => {
  const rename =
    (name) =>
    ({ write, read }) =>
      write(FILES.packageJson, read(FILES.packageJson).replace(`"poimen"`, `"${name}"`));
  const r = setup(t, { releaseNext: rename("next"), hotfix: rename("main") });
  await assert.rejects(carry(r.repo, "0.2.0", quiet), /in: package\.json\./);
  r.fetch();
  assert.ok(!r.isAncestor("v0.2.0", "release/next"));
  assert.equal(JSON.parse(r.show(FILES.packageJson)).name, "next");
});

test("a second run for the same release changes nothing", async (t) => {
  const r = setup(t);
  await carry(r.repo, "0.2.0", quiet);
  const first = r.head();
  r.again();
  const log = [];
  await carry(r.repo, "0.2.0", { ...quiet, log: (line) => log.push(line) });
  assert.equal(r.head(), first);
  assert.deepEqual(log, ["release/next already carries 0.2.0"]);
});

test("a conflict pushes no merge, carries the version files and names the files", async (t) => {
  const r = setup(t, {
    releaseNext: ({ write }) => write("shared.txt", "next\n"),
    hotfix: ({ write }) => write("shared.txt", "main\n"),
  });
  const before = r.head();
  const run = spawnSync(process.execPath, [script("release-carry.mjs"), "0.2.0"], {
    cwd: r.repo,
    encoding: "utf8",
  });
  assert.equal(run.status, 1);
  assert.match(run.stderr, /::error::v0\.2\.0 has conflicts with release\/next in: shared\.txt\./);
  assert.match(run.stderr, /git merge --no-ff v0\.2\.0.*merge commit, never squash/);
  r.again();
  r.fetch();
  assert.ok(!r.isAncestor("v0.2.0", "release/next"));
  assert.equal(r.git("rev-list", "--merges", `${before}..release/next`), "");
  assert.equal(r.git("rev-list", "--count", `${before}..release/next`), "1");
  assert.equal(r.show("shared.txt"), "next");
  assert.deepEqual(versions(r.show), ["0.2.0", "0.2.0", "0.2.0", "0.2.0"]);
  assert.equal(JSON.parse(r.show(TABLE))["v0.2.0"], 2);

  const carried = r.head();
  await assert.rejects(carry(r.repo, "0.2.0", quiet), /in: shared\.txt\./);
  assert.equal(r.head(), carried, "the second run changes nothing");
});

// A pre-receive hook that refuses the first `refusals` pushes, as a push that lost a race does.
function refusePushes(r, refusals) {
  const hook = join(r.remote, "hooks/pre-receive");
  const count = join(r.scratch, "pushes");
  writeFileSync(count, "");
  writeFileSync(
    hook,
    `#!/bin/sh\necho x >> '${count}'\n[ "$(wc -l < '${count}')" -gt ${refusals} ]\n`,
  );
  chmodSync(hook, 0o755);
}

test("a refused push is tried again from the head of release/next", async (t) => {
  const r = setup(t);
  refusePushes(r, 1);
  await carry(r.repo, "0.2.0", quiet);
  r.fetch();
  assert.ok(r.isAncestor("v0.2.0", "release/next"));
  assert.equal(r.git("rev-list", "--merges", "--count", "release/next"), "1");
});

test("a push that keeps failing leaves release/next as it was", async (t) => {
  const r = setup(t);
  refusePushes(r, 3);
  const before = r.head();
  await assert.rejects(carry(r.repo, "0.2.0", quiet), /could not push release\/next.*by hand/);
  assert.equal(r.head(), before);
});

test("without release/next there is nothing to carry", async (t) => {
  const r = setup(t, { noBranch: true });
  const log = [];
  await carry(r.repo, "0.2.0", { ...quiet, log: (line) => log.push(line) });
  assert.deepEqual(log, ["no release/next, nothing to carry"]);
});

test("an unreachable remote, a missing tag or a version that is not x.y.z fails", async (t) => {
  const r = setup(t);
  await assert.rejects(carry(r.repo, "0.3.0", quiet), /refs\/tags\/v0\.3\.0/);
  await assert.rejects(carry(r.repo, "0.2.0-rc001", quiet), /unexpected version/);
  r.git("remote", "set-url", "origin", join(r.scratch, "gone.git"));
  await assert.rejects(carry(r.repo, "0.2.0", quiet), /ls-remote failed/);
});

test("a pre-release must be above the latest stable tag, also one that is no ancestor", (t) => {
  const r = setup(t);
  r.git("switch", "-q", "release/next");
  assert.ok(!r.isAncestor("v0.2.0", "HEAD"));
  assert.throws(() => checkVersion(r.repo, "0.1.1-rc001"), /not above the latest stable.*v0\.2\.0/);
  assert.throws(() => checkVersion(r.repo, "0.2.0-beta001"), /not above/);
  checkVersion(r.repo, "0.2.1-rc001");
  // Numbers, not text; pre-release tags do not count.
  r.git("tag", "v0.10.0");
  r.git("tag", "v9.0.0-rc001");
  assert.throws(() => checkVersion(r.repo, "0.9.0-rc001"), /v0\.10\.0/);
  checkVersion(r.repo, "0.11.0-rc001");

  const run = spawnSync(process.execPath, [script("release-check-version.mjs"), "0.1.1-rc001"], {
    cwd: r.repo,
    encoding: "utf8",
  });
  assert.equal(run.status, 1);
  assert.match(run.stderr, /::error::0\.1\.1-rc001 is not above/);
});

test("any pre-release passes in a repository without a stable tag", (t) => {
  const r = setup(t);
  r.git("tag", "-d", "v0.1.0", "v0.2.0");
  checkVersion(r.repo, "0.1.0-rc001");
});
