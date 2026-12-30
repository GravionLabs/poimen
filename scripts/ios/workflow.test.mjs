import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

// Only the upload job, on a manual run of main or release/next, may read a secret. Read as text: no node_modules.
const text = readFileSync(
  new URL("../../.github/workflows/testflight.yml", import.meta.url),
  "utf8",
).replace(/^\s*#.*$/gm, "");
const [head, ...jobs] = text.split(/^ {2}(?=(?:version|archive|upload):$)/m);

test("only the upload job reads a secret", () => {
  assert.equal(jobs.length, 3);
  assert.doesNotMatch(head, /secrets\b/);
  for (const job of jobs.filter((job) => !job.startsWith("upload:"))) {
    assert.doesNotMatch(job, /secrets\b|environment:/);
  }
});

test("the upload job runs only on a manual run of main or release/next", () => {
  const upload = jobs.find((job) => job.startsWith("upload:"));
  assert.match(
    upload,
    /^ {4}if: github\.event_name == 'workflow_dispatch' && \(github\.ref == 'refs\/heads\/main' \|\| github\.ref == 'refs\/heads\/release\/next'\)$/m,
  );
  assert.match(upload, /^ {4}environment: signing$/m);
  assert.doesNotMatch(upload, /pnpm|cargo/);
});

test("no trigger runs code of a fork with the secrets", () => {
  assert.doesNotMatch(text, /pull_request_target|workflow_run|secrets: inherit/);
});
