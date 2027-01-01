import assert from "node:assert/strict";
import { test } from "node:test";
import { withRetry } from "./retry.mjs";

const failing = (times) => {
  let calls = 0;
  return {
    calls: () => calls,
    attempt: async () => {
      if (++calls <= times) throw new Error(`timeout ${calls}\nCall log: waiting for getByText`);
      return "shot";
    },
  };
};

test("a first try that passes runs once and logs nothing", async () => {
  const view = failing(0);
  const lines = [];
  assert.equal(await withRetry("board (light)", view.attempt, (l) => lines.push(l)), "shot");
  assert.equal(view.calls(), 1);
  assert.deepEqual(lines, []);
});

test("one failure is tried again and logged with its call log", async () => {
  const view = failing(1);
  const lines = [];
  assert.equal(await withRetry("board (light)", view.attempt, (l) => lines.push(l)), "shot");
  assert.equal(view.calls(), 2);
  assert.match(lines[0], /^board \(light\): .*\ntimeout 1\nCall log: waiting for getByText$/);
});

test("a view that fails twice fails with the second error", async () => {
  const view = failing(2);
  await assert.rejects(
    withRetry("board (light)", view.attempt, () => {}),
    /timeout 2/,
  );
  assert.equal(view.calls(), 2);
});
