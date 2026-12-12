import assert from "node:assert/strict";
import { test } from "node:test";
import {
  crateDeps,
  loadRules,
  plan,
  runSteps,
  select,
} from "./check-changed.mjs";

const rules = loadRules();
const deps = crateDeps();
const sel = (...files) => select(files, rules, deps);

test("a frontend file selects the frontend only", () => {
  assert.deepEqual(sel("src/app/app.ts"), {
    frontend: true,
    rust: false,
    crates: [],
  });
});

test("docs select nothing", () => {
  assert.deepEqual(sel("docs/agents/tests.md", "AGENTS.md"), {
    frontend: false,
    rust: false,
    crates: [],
  });
});

test("a leaf crate selects itself and its dependents", () => {
  const s = sel("src-tauri/crates/poimen-client/src/lib.rs");
  assert.equal(s.frontend, false);
  assert.deepEqual(s.crates, [
    "poimen-app",
    "poimen-client",
    "poimen-console",
    "poimen-pty-host",
    "poimen-server",
  ]);
});

test("the app crate selects only itself", () => {
  assert.deepEqual(sel("src-tauri/src/lib.rs").crates, ["poimen-app"]);
});

test("Cargo.lock, the toolchain and the workflow select every crate", () => {
  for (const f of [
    "src-tauri/Cargo.lock",
    "rust-toolchain.toml",
    ".github/workflows/ci.yml",
  ]) {
    assert.equal(sel(f).crates.length, 7, f);
  }
  assert.equal(sel(".github/workflows/ci.yml").frontend, true);
});

test("the root package.json selects both areas", () => {
  const s = sel("package.json");
  assert.equal(s.frontend, true);
  assert.equal(s.rust, true);
});

test("the plan names what it ran and skipped", () => {
  const p = plan(sel("src/app/app.ts"));
  assert.deepEqual(
    p.ran.map((s) => s.name),
    [
      "ratchets",
      "pnpm check",
      "pnpm lint",
      "pnpm format:check",
      "pnpm test",
      "pnpm build",
    ],
  );
  assert.equal(p.skipped.length, 1);
  assert.match(p.skipped[0].name, /^rust/);
});

test("a passing step is not logged; the run reports every step done", () => {
  const steps = [
    { name: "one", cmd: "fake" },
    { name: "two", cmd: "fake" },
  ];
  const seen = [];
  const run = (step, { verbose }) => {
    seen.push([step.name, verbose]);
    return { status: 0, output: `noise of ${step.name}` };
  };
  const logs = [];
  const r = runSteps(steps, { run, log: (m) => logs.push(m) });
  assert.deepEqual(r, { done: ["one", "two"], failed: null });
  assert.deepEqual(seen, [
    ["one", false],
    ["two", false],
  ]);
  assert.deepEqual(logs, []);
});

test("a failing step stops the run and carries its output and exit code", () => {
  const steps = [
    { name: "one", cmd: "fake" },
    { name: "two", cmd: "fake" },
    { name: "three", cmd: "fake" },
  ];
  const run = (step) =>
    step.name === "two"
      ? { status: 3, output: "boom\n" }
      : { status: 0, output: "" };
  const r = runSteps(steps, { run });
  assert.deepEqual(r.done, ["one"]);
  assert.equal(r.failed.step.name, "two");
  assert.equal(r.failed.status, 3);
  assert.equal(r.failed.output, "boom\n");
});

test("verbose logs each step header and asks the runner to stream", () => {
  const logs = [];
  const flags = [];
  const run = (step, opts) => {
    flags.push(opts.verbose);
    return { status: 0, output: "" };
  };
  runSteps([{ name: "one", cmd: "fake" }], {
    verbose: true,
    run,
    log: (m) => logs.push(m),
  });
  assert.deepEqual(logs, ["\n> one"]);
  assert.deepEqual(flags, [true]);
});
