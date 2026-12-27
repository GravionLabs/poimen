import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { releaseNeeded } from "./release-needed.mjs";

// A push to main with the tree of the latest stable release releases nothing (#2645).
const root = fileURLToPath(new URL("../", import.meta.url));
const script = join(root, "scripts/release-needed.mjs");

// A scratch repository with one commit that holds `file`.
function withRepo(run) {
  const repo = mkdtempSync(join(tmpdir(), "scratch."));
  const git = (...args) =>
    execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.invalid", ...args], {
      cwd: repo,
      encoding: "utf8",
    }).trim();
  const commit = (text) => {
    writeFileSync(join(repo, "file"), text);
    git("add", "-A");
    git("commit", "-qm", text);
    return git("rev-parse", "HEAD");
  };
  try {
    git("init", "-q", "-b", "main");
    commit("one");
    run({ repo, git, commit });
  } finally {
    rmSync(repo, { recursive: true, force: true });
  }
}

// The script as the workflow runs it.
function runScript(repo, commit) {
  const output = join(repo, ".git/output");
  const summary = join(repo, ".git/summary");
  writeFileSync(output, "");
  writeFileSync(summary, "");
  const done = spawnSync(process.execPath, [script, commit], {
    cwd: repo,
    encoding: "utf8",
    env: { ...process.env, GITHUB_OUTPUT: output, GITHUB_STEP_SUMMARY: summary },
  });
  return {
    status: done.status,
    stderr: done.stderr,
    output: readFileSync(output, "utf8"),
    summary: readFileSync(summary, "utf8"),
  };
}

test("a commit with the tree of the latest stable tag releases nothing and says so", () => {
  withRepo(({ repo, git }) => {
    git("tag", "-a", "-m", "v0.9.0", "v0.9.0");
    // An empty merge: another commit, the same tree.
    git("switch", "-qc", "release/next");
    git("commit", "-qm", "carry", "--allow-empty");
    git("switch", "-q", "main");
    git("merge", "-q", "--no-ff", "--no-edit", "release/next");
    const done = runScript(repo, git("rev-parse", "HEAD"));
    assert.equal(done.status, 0);
    assert.equal(done.output, "changed=false\n");
    assert.match(done.summary, /Nothing to release.*v0\.9\.0/);
  });
});

test("one changed file is released", () => {
  withRepo(({ repo, git, commit }) => {
    git("tag", "v0.9.0");
    const done = runScript(repo, commit("two"));
    assert.equal(done.status, 0);
    assert.equal(done.output, "changed=true\n");
    assert.equal(done.summary, "");
  });
});

test("the given commit is compared, not the head of the checkout", () => {
  withRepo(({ repo, git, commit }) => {
    git("tag", "v0.9.0");
    const tagged = git("rev-parse", "HEAD");
    commit("two");
    assert.equal(releaseNeeded(repo, tagged).changed, false);
  });
});

test("a repository without a stable tag is released", () => {
  withRepo(({ repo, git }) => {
    git("tag", "v0.9.0-rc001");
    assert.equal(releaseNeeded(repo, "HEAD").changed, true);
  });
});

test("the highest stable version counts and a newer rc tag is ignored", () => {
  withRepo(({ repo, git, commit }) => {
    git("tag", "v0.9.0");
    commit("two");
    git("tag", "v0.10.0");
    assert.equal(releaseNeeded(repo, "HEAD").unchangedSince, "v0.10.0");
    commit("three");
    git("tag", "v0.11.0-rc001");
    assert.equal(releaseNeeded(repo, "HEAD").changed, true);
  });
});

test("an error of git fails the script and writes no output", () => {
  withRepo(({ repo, git }) => {
    // A stable tag whose tree cannot be read.
    const blob = git("hash-object", "-w", "file");
    git("tag", "v0.9.0", blob);
    for (const commit of ["HEAD", "0000000000000000000000000000000000000000"]) {
      const done = runScript(repo, commit);
      assert.equal(done.status, 1);
      assert.match(done.stderr, /::error::/);
      assert.equal(done.output, "");
    }
  });
});

// The text of one job of release.yml.
function job(workflow, name) {
  const start = workflow.indexOf(`\n  ${name}:\n`);
  assert.ok(start >= 0, `release.yml has the job ${name}`);
  const rest = workflow.slice(start + 1);
  const next = rest.slice(1).search(/\n {2}[A-Za-z0-9_-]+:\n/);
  return next < 0 ? rest : rest.slice(0, next + 1);
}

test("release.yml skips the release steps and every build and carry job without a version", () => {
  const workflow = readFileSync(join(root, ".github/workflows/release.yml"), "utf8");
  const release = job(workflow, "release");
  assert.match(release, /node scripts\/release-needed\.mjs "\$SHA"/);
  assert.match(release, /SHA: \$\{\{ github\.sha \}\}/);
  const steps = release.split(/\n {6}- /).slice(1);
  const check = steps.findIndex((step) => step.includes("release-needed.mjs"));
  assert.ok(
    check > 0 && steps[check - 1].includes("actions/checkout@"),
    "right after the checkout",
  );
  assert.ok(steps.length > check + 1, "there are steps to guard");
  for (const step of steps.slice(check + 1)) {
    assert.match(step, /^ {8}if: \$\{\{ steps\.check\.outputs\.changed == 'true' \}\}$/m, step);
  }

  const condition = (name) => job(workflow, name).match(/^ {4}if: (.*)$/m)?.[1] ?? "";
  for (const name of ["installers", "server-linux", "server-macos", "cli", "srt"]) {
    assert.ok(
      condition(name).includes(
        "&& (needs.release.outputs.version || needs.prerelease.outputs.version) != ''",
      ),
      `${name} depends on a version output`,
    );
  }
  assert.equal(
    condition("release-next-version"),
    "${{ !cancelled() && needs.release.outputs.version != '' && needs.publish.result == 'success' }}",
  );
});
