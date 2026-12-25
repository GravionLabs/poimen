#!/usr/bin/env node
// Refuses a pre-release version that is not above the latest stable release (the job `prerelease` of release.yml,
// before anything is tagged). GitVersion counts from the stable tags in the history of the branch, so a branch without
// the latest one gets a version that is too low. All stable tags of the clone count here, reachable or not.
// Usage: node scripts/release-check-version.mjs <x.y.z-suffix>   (in a checkout with all tags)
import { execFileSync } from "node:child_process";
import { resolve } from "node:path";
import { fileURLToPath } from "node:url";

const parts = (version) => version.split("-")[0].split(".").map(Number);
const compare = (a, b) => {
  const [left, right] = [parts(a), parts(b)];
  return left[0] - right[0] || left[1] - right[1] || left[2] - right[2];
};

export function checkVersion(root, version) {
  const latest = execFileSync("git", ["tag", "--list", "v*"], { cwd: root, encoding: "utf8" })
    .split("\n")
    .filter((tag) => /^v[0-9]+\.[0-9]+\.[0-9]+$/.test(tag))
    .map((tag) => tag.slice(1))
    .sort(compare)
    .at(-1);
  if (latest && compare(version, latest) <= 0) {
    throw new Error(
      `${version} is not above the latest stable release v${latest}: the branch does not have that release in its ` +
        `history. Bring release/next into the branch; when release/next itself lacks it, merge v${latest} there ` +
        `(CONTRIBUTING.md, "Releases").`,
    );
  }
}

if (process.argv[1] && resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  try {
    checkVersion(process.cwd(), process.argv[2]);
  } catch (error) {
    console.error(`::error::${error.message}`);
    process.exit(1);
  }
}
