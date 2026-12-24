import assert from "node:assert/strict";
import { readdirSync, readFileSync } from "node:fs";
import { join } from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";

// A job that reads a release secret names the environment that holds it (docs/releasing.md, "Environments"); without it
// the secret is empty and the job fails at the next release only. Read as text: this job runs without node_modules.
const workflowsDir = fileURLToPath(new URL("../.github/workflows/", import.meta.url));

const ENVIRONMENTS = [
  [/secrets\.(APPLE_|TAURI_SIGNING_)/, "signing"],
  [/secrets\.CI_APP_/, "ci-app"],
];

// The jobs of one workflow text that read a secret of an environment they do not name.
export function jobsWithoutEnvironment(text) {
  const jobs = text.slice(text.indexOf("\njobs:\n")).split(/^ {2}(?=[A-Za-z0-9_-]+:\s*$)/m);
  return jobs.slice(1).flatMap((job) => {
    const named = /^ {4}environment:(.*)$/m.exec(job)?.[1] ?? "";
    return ENVIRONMENTS.filter(
      ([secret, name]) => secret.test(job) && !new RegExp(`\\b${name}\\b`).test(named),
    ).map(([, name]) => `${job.slice(0, job.indexOf(":"))}: ${name}`);
  });
}

test("a job that reads a secret without its environment is reported", () => {
  const sample = [
    "name: Sample",
    "jobs:",
    "  sign:",
    "    steps:",
    "      - env: { A: ${{ secrets.APPLE_ID }} }",
    "  push:",
    "    environment: signing",
    "    steps:",
    "      - env: { A: ${{ secrets.CI_APP_ID }} }",
    "  good:",
    "    environment: ci-app",
    "    steps:",
    "      - env: { A: ${{ secrets.CI_APP_ID }} }",
    "",
  ].join("\n");
  assert.deepEqual(jobsWithoutEnvironment(sample), ["sign: signing", "push: ci-app"]);
});

test("every job that reads a release secret names its environment, and none reads GH_PAT", () => {
  for (const file of readdirSync(workflowsDir).filter((name) => /\.ya?ml$/.test(name))) {
    const text = readFileSync(join(workflowsDir, file), "utf8");
    assert.deepEqual(jobsWithoutEnvironment(text), [], file);
    assert.doesNotMatch(text, /secrets\.GH_PAT/, file);
  }
});
