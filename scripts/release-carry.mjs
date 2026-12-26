#!/usr/bin/env node
// Brings a stable release to release/next (the job `release-next-version` of release.yml, on a checkout of main):
// it merges the tagged commit, so that GitVersion counts rc and beta versions of release/next and of the branches cut
// from it from this release and CHANGELOG.md there has the published entries, and it writes the version files (also
// of a crate that only release/next has) and the protocol table of main. One push, with both.
// A merge with conflicts is not pushed: the version files and the table are carried, then the script fails and names
// the files. Running it again for the same release changes nothing.
// Usage: node scripts/release-carry.mjs <x.y.z>   (in the checkout, with a git identity and `origin`)
import { spawnSync } from "node:child_process";
import { mkdtempSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import { join, resolve } from "node:path";
import { fileURLToPath } from "node:url";
import {
  FILES,
  setJsonVersion,
  setLockVersions,
  setVersion,
  setWorkspaceVersion,
} from "./release-set-version.mjs";

export const TABLE = "src-tauri/crates/poimen-server/tests/fixtures/release-protocols.json";
const BRANCH = "release/next";
const ATTEMPTS = 3;

function byHand(tag) {
  return (
    `Make the merge by hand: on a branch cut from ${BRANCH} run \`git merge --no-ff ${tag}\`, resolve, open a pull ` +
    `request into ${BRANCH} and merge it with a merge commit, never squash (CONTRIBUTING.md, "Releases").`
  );
}

const SET_VERSION = {
  [FILES.cargoToml]: setWorkspaceVersion,
  [FILES.cargoLock]: setLockVersions,
  [FILES.packageJson]: setJsonVersion,
  [FILES.tauriConf]: setJsonVersion,
};

// A version file can conflict on its version lines alone: a crate that only release/next has stands next to a line
// that main changed. Merges such a file again with the released version on all three sides (base, release/next, tag),
// so only the other differences remain. False when a conflict is left.
function mergeVersionFile(run, root, path, version) {
  const set = SET_VERSION[path];
  if (!set) return false;
  const stages = [2, 1, 3].map((stage) => run("show", `:${stage}:${path}`));
  if (stages.some((stage) => stage.status !== 0)) return false;
  const scratch = mkdtempSync(join(tmpdir(), "carry."));
  try {
    const files = stages.map((stage, i) => {
      const file = join(scratch, String(i));
      writeFileSync(file, set(stage.stdout, version));
      return file;
    });
    const merged = run("merge-file", "-p", ...files);
    if (merged.status !== 0) return false;
    writeFileSync(join(root, path), merged.stdout);
    return run("add", "--", path).status === 0;
  } finally {
    rmSync(scratch, { recursive: true, force: true });
  }
}

export async function carry(root, version, { log = console.log, retryDelayMs = 10_000 } = {}) {
  if (!/^[0-9]+\.[0-9]+\.[0-9]+$/.test(version ?? ""))
    throw new Error(`unexpected version: ${version}`);
  const tag = `v${version}`;
  const run = (...args) => spawnSync("git", args, { cwd: root, encoding: "utf8" });
  const git = (...args) => {
    const done = run(...args);
    if (done.status !== 0)
      throw new Error(`git ${args.join(" ")} failed: ${done.stderr || done.stdout}`);
    return done.stdout.trim();
  };
  const tagged = git("rev-parse", "--verify", `refs/tags/${tag}^{commit}`);
  // Read before the switch: the table of main is the one that has the row of this release.
  const table = readFileSync(join(root, TABLE), "utf8");

  for (let attempt = 1; attempt <= ATTEMPTS; attempt++) {
    // Exit status 2 is "no such branch"; any other failure must not pass as "nothing to carry".
    const branch = run("ls-remote", "--exit-code", "--heads", "origin", `refs/heads/${BRANCH}`);
    if (branch.status === 2) {
      log(`no ${BRANCH}, nothing to carry`);
      return;
    }
    if (branch.status !== 0) throw new Error(`git ls-remote failed: ${branch.stderr}`);
    git("fetch", "origin", BRANCH);
    git("switch", "--force-create", "carry-version", "FETCH_HEAD");
    const head = git("rev-parse", "HEAD");

    let conflicts = [];
    if (run("merge-base", "--is-ancestor", tagged, "HEAD").status !== 0) {
      const merge = run("merge", "--no-ff", "--no-commit", tagged);
      if (merge.status !== 0) {
        const unmerged = git("diff", "--name-only", "--diff-filter=U").split("\n").filter(Boolean);
        if (unmerged.length === 0) throw new Error(`git merge ${tag} failed: ${merge.stderr}`);
        conflicts = unmerged.filter((path) => !mergeVersionFile(run, root, path, version));
      }
      if (conflicts.length === 0) {
        git("commit", "-m", `chore(release): merge ${tag} into ${BRANCH}`);
      } else {
        git("merge", "--abort");
      }
    }

    setVersion(root, version);
    writeFileSync(join(root, TABLE), table);
    if (run("diff", "--quiet").status !== 0) {
      git("commit", "-am", `chore(release): set version ${version} on ${BRANCH}`);
    }

    const conflict = conflicts.length
      ? `${tag} has conflicts with ${BRANCH} in: ${conflicts.join(", ")}. ${byHand(tag)}`
      : "";
    let pushed = "";
    if (git("rev-parse", "HEAD") === head) {
      log(`${BRANCH} already carries ${version}`);
    } else {
      // A work PR merged between fetch and push fails here; the next attempt starts from the new head.
      const push = run("push", "origin", `HEAD:${BRANCH}`);
      pushed = push.status === 0 ? "" : push.stderr;
    }
    if (!pushed) {
      if (conflict) throw new Error(`${conflict} The version files are carried.`);
      return;
    }
    log(`push to ${BRANCH} failed, attempt ${attempt}: ${pushed}`);
    if (attempt === ATTEMPTS) {
      throw new Error(
        `could not push ${BRANCH}; ${tag} is not carried. ${conflict || byHand(tag)}`,
      );
    }
    await new Promise((done) => setTimeout(done, retryDelayMs));
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    await carry(process.cwd(), process.argv[2]);
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}
