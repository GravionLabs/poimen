#!/usr/bin/env node
// Decides whether a push to main has anything to release (the job `release` of release.yml, right after the checkout).
// Nothing when the tree of the pushed commit equals the tree of the highest stable tag v<major>.<minor>.<patch>, as after
// merging a release pull request that changes no file (#2645). Writes `changed=true|false` to GITHUB_OUTPUT and, when
// false, says so in the job summary. An error of git fails the script: it never counts as "nothing to release".
// Usage: node scripts/release-needed.mjs <commit>   (in a checkout with all tags)
import { execFileSync } from "node:child_process";
import { appendFileSync } from "node:fs";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const parts = (tag) => tag.slice(1).split(".").map(Number);
const compare = (a, b) => {
  const [left, right] = [parts(a), parts(b)];
  return left[0] - right[0] || left[1] - right[1] || left[2] - right[2];
};

// `unchangedSince` is the stable tag with the same tree as `commit`, or undefined when there is something to release.
export function releaseNeeded(root, commit) {
  if (!commit) throw new Error("no commit given");
  const git = (...args) => execFileSync("git", args, { cwd: root, encoding: "utf8" }).trim();
  const tree = (ref) => git("rev-parse", "--verify", `${ref}^{tree}`);
  const pushed = tree(commit);
  const latest = git("tag", "--list", "v*")
    .split("\n")
    .filter((tag) => /^v[0-9]+\.[0-9]+\.[0-9]+$/.test(tag))
    .sort(compare)
    .at(-1);
  const unchangedSince = latest && tree(`refs/tags/${latest}`) === pushed ? latest : undefined;
  return { changed: !unchangedSince, unchangedSince };
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    const { changed, unchangedSince } = releaseNeeded(process.cwd(), process.argv[2]);
    const { GITHUB_OUTPUT, GITHUB_STEP_SUMMARY } = process.env;
    if (GITHUB_OUTPUT) appendFileSync(GITHUB_OUTPUT, `changed=${changed}\n`);
    if (!changed) {
      const message = `Nothing to release: no file changed since ${unchangedSince}.`;
      console.log(message);
      if (GITHUB_STEP_SUMMARY) appendFileSync(GITHUB_STEP_SUMMARY, `### ${message}\n`);
    }
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}
