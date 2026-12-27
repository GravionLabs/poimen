import assert from "node:assert/strict";
import { spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { compare, readLimits } from "./server-load-check.mjs";

const here = path.dirname(fileURLToPath(import.meta.url));

/** An output of the load script with 40 MiB per terminal, 10 ms and 2 s. */
function output() {
  return {
    commit: "abc",
    terminals: 50,
    memory: { serverRssBytes: 1900 * 1024 ** 2, hostsPssBytes: 100 * 1024 ** 2, hosts: 50 },
    input: { p99Ms: 10 },
    adoption: { seconds: 2, lost: 0, hostsAfter: 50 },
  };
}

const AT = { memoryPerTerminalBytes: 40 * 1024 ** 2, inputP99Ms: 10, adoptionSeconds: 2 };
const scaled = (factor) =>
  Object.fromEntries(Object.entries(AT).map(([key, limit]) => [key, limit * factor]));

test("numbers below and at their limits pass, each next to its limit", () => {
  for (const limits of [scaled(2), AT]) {
    assert.deepEqual(compare(output(), limits).failures, []);
  }
  const { rows } = compare(output(), AT);
  assert.deepEqual(
    rows.map((r) => [r.value, r.limit]),
    [
      ["40.0 MiB", "40.0 MiB"],
      ["10 ms", "10 ms"],
      ["2 s", "2 s"],
      ["0", "0"],
    ],
  );
});

test("each number above its limit fails", () => {
  assert.equal(compare(output(), scaled(0.99)).failures.length, 3);
  for (const key of Object.keys(AT)) {
    const limits = { ...AT, [key]: AT[key] * 0.99 };
    assert.equal(compare(output(), limits).failures.length, 1, key);
  }
});

test("without limits the numbers are only reported", () => {
  for (const limits of [{}, readLimits({ limits: { inputP99Ms: null } })]) {
    const { rows, failures } = compare(output(), limits);
    assert.deepEqual(failures, []);
    assert.deepEqual(
      rows.slice(0, 3).map((r) => r.limit),
      ["no limit yet", "no limit yet", "no limit yet"],
    );
    assert.equal(rows[0].value, "40.0 MiB");
  }
});

test("a missing number fails, also without limits", () => {
  const paths = [
    "terminals",
    "memory.serverRssBytes",
    "memory.hostsPssBytes",
    "memory.hosts",
    "input.p99Ms",
    "adoption.seconds",
    "adoption.lost",
    "adoption.hostsAfter",
  ];
  for (const name of paths) {
    const result = output();
    const keys = name.split(".");
    const last = keys.pop();
    delete keys.reduce((o, key) => o[key], result)[last];
    const { rows, failures } = compare(result, {});
    assert.ok(failures.length > 0, name);
    assert.ok(
      rows.some((r) => r.value === "missing"),
      name,
    );
  }
  assert.equal(compare(undefined, {}).failures.length, 4);
  // The load script reads 0 bytes from a process that is gone.
  const result = output();
  result.memory.serverRssBytes = 0;
  assert.equal(compare(result, {}).failures.length, 1);
});

test("a lost host fails, also without limits", () => {
  for (const [part, key, value] of [
    ["adoption", "lost", 1],
    ["adoption", "hostsAfter", 49],
    ["memory", "hosts", 49],
  ]) {
    const result = output();
    result[part][key] = value;
    assert.deepEqual(compare(result, {}).failures, ["1 hosts lost"], `${part}.${key}`);
  }
});

test("a misspelled or unusable limit is refused", () => {
  for (const file of [{}, { limits: { inputP99: 1 } }, { limits: { inputP99Ms: "10" } }]) {
    assert.throws(() => readLimits(file), undefined, JSON.stringify(file));
  }
});

test("the limits file of the repository is valid", () => {
  const file = JSON.parse(fs.readFileSync(path.join(here, "server-load-limits.json"), "utf8"));
  readLimits(file);
  assert.ok(Array.isArray(file.runs));
});

test("the script writes the job summary and exits with the verdict", (t) => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "load-check-test-"));
  t.after(() => fs.rmSync(dir, { recursive: true, force: true }));
  const write = (name, value) => {
    const file = path.join(dir, name);
    fs.writeFileSync(file, typeof value === "string" ? value : JSON.stringify(value));
    return file;
  };
  const summaryFile = path.join(dir, "summary.md");
  const run = (...args) =>
    spawnSync(process.execPath, [path.join(here, "server-load-check.mjs"), ...args], {
      env: { ...process.env, GITHUB_STEP_SUMMARY: summaryFile },
      encoding: "utf8",
    });
  const good = write("good.json", output());

  assert.equal(run(good, write("none.json", { limits: {} })).status, 0);
  assert.match(fs.readFileSync(summaryFile, "utf8"), /\| 40\.0 MiB \| no limit yet \|/);
  assert.equal(run(good, write("low.json", { limits: { inputP99Ms: 9 } })).status, 1);
  assert.match(fs.readFileSync(summaryFile, "utf8"), /\| 10 ms \| 9 ms \| failed \|/);
  // A load script that failed leaves an empty file.
  assert.equal(run(write("empty.json", ""), path.join(dir, "none.json")).status, 1);
});
