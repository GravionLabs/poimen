import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import { fileURLToPath } from "node:url";
import { crateDeps, loadRules, plan, runSteps, select } from "./check-changed.mjs";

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
    "poimen-mobile",
    "poimen-pty-host",
    "poimen-server",
  ]);
});

test("the relay selects itself and the server with its dependents: the relay client links it", () => {
  assert.deepEqual(sel("src-tauri/crates/poimen-relay/src/lib.rs").crates, [
    "poimen-app",
    "poimen-console",
    "poimen-mobile",
    "poimen-pty-host",
    "poimen-relay",
    "poimen-server",
  ]);
});

test("the link selects itself and the server with its dependents", () => {
  assert.deepEqual(sel("src-tauri/crates/poimen-link/src/lib.rs").crates, [
    "poimen-app",
    "poimen-console",
    "poimen-link",
    "poimen-mobile",
    "poimen-pty-host",
    "poimen-server",
  ]);
});

test("the app crate selects only itself", () => {
  assert.deepEqual(sel("src-tauri/src/lib.rs").crates, ["poimen-app"]);
});

test("the phone app's crate selects only itself, and its frontend the frontend", () => {
  assert.deepEqual(sel("mobile/src-tauri/src/link.rs"), {
    frontend: false,
    rust: true,
    crates: ["poimen-mobile"],
  });
  for (const f of ["mobile/src/app/app.ts", "mobile/package.json"]) {
    assert.deepEqual(sel(f), { frontend: true, rust: false, crates: [] }, f);
  }
});

test("Cargo.lock, the toolchain and the workflow select every crate", () => {
  for (const f of ["src-tauri/Cargo.lock", "rust-toolchain.toml", ".github/workflows/ci.yml"]) {
    assert.deepEqual(
      sel(f).crates,
      [
        "poimen-app",
        "poimen-client",
        "poimen-console",
        "poimen-core",
        "poimen-link",
        "poimen-mobile",
        "poimen-protocol",
        "poimen-pty-host",
        "poimen-relay",
        "poimen-server",
      ],
      f,
    );
  }
  assert.equal(sel(".github/workflows/ci.yml").frontend, true);
});

test("the root package.json selects both areas", () => {
  const s = sel("package.json");
  assert.equal(s.frontend, true);
  assert.equal(s.rust, true);
});

test("the scripts that rust-server tests against its binaries select the rust jobs", () => {
  for (const f of [
    "scripts/server-load.mjs",
    "scripts/server-load.test.mjs",
    "scripts/videos/console-env.sh",
    "scripts/videos/console-env.test.sh",
    "scripts/videos/demo-agent.sh",
  ]) {
    assert.equal(sel(f).rust, true, f);
  }
  assert.equal(sel("scripts/videos/console.sh").rust, false);
});

function fixture(t, files) {
  const base = fs.mkdtempSync(path.join(os.tmpdir(), "check-changed-"));
  t.after(() => fs.rmSync(base, { recursive: true, force: true }));
  for (const [file, text] of Object.entries(files)) {
    fs.mkdirSync(path.join(base, path.dirname(file)), { recursive: true });
    fs.writeFileSync(path.join(base, file), text);
  }
  return base;
}

const planFor = (files, options) => plan(sel(...files), { files, rules, ...options });
const names = (steps) => steps.map((s) => s.name);
const relatedArgs = (p) => {
  const step = p.ran.find((s) => s.name.startsWith("vitest related"));
  assert.deepEqual(step.args.slice(0, 5), [
    "exec",
    "vitest",
    "related",
    "--run",
    "--passWithNoTests",
  ]);
  return step.args.slice(5);
};

test("a changed source runs the related specs, not the suite, and no build", (t) => {
  const base = fixture(t, { "src/app/a.ts": "" });
  const p = planFor(["src/app/a.ts"], { base });
  assert.deepEqual(names(p.ran), [
    "ratchets",
    "pnpm check",
    "pnpm lint",
    "pnpm format:check",
    "vitest related (1 file(s))",
  ]);
  assert.deepEqual(relatedArgs(p), ["src/app/a.ts"]);
  assert.equal(p.skipped[0].name, "pnpm build");
  assert.match(p.skipped[1].name, /^rust/);
});

test("a changed template or stylesheet stands for the components that load it", (t) => {
  const base = fixture(t, {
    "src/app/a.ts": 'templateUrl: "./a.html"',
    "src/app/b.ts": 'styleUrl: "./shared.css"',
    "src/app/c.ts": 'styleUrl: "./shared.css"',
    "src/app/c.spec.ts": 'readFileSync("./shared.css")',
    "src/app/a.html": "",
    "src/app/shared.css": "",
  });
  const p = planFor(["src/app/a.html", "src/app/shared.css"], { base });
  assert.deepEqual(relatedArgs(p), ["src/app/a.ts", "src/app/b.ts", "src/app/c.ts"]);
});

test("a deleted file and a file outside the frontend are not passed to vitest", (t) => {
  const base = fixture(t, { "docs/x.md": "" });
  const p = planFor(["src/app/gone.ts", "docs/x.md"], { base });
  assert.equal(
    p.ran.some((s) => s.name.startsWith("vitest") || s.name === "pnpm test"),
    false,
  );
  assert.equal(p.skipped[0].name, "tests");
});

test("a change of the test or compiler setup runs the full suite, without a build", () => {
  for (const f of [
    "package.json",
    "pnpm-lock.yaml",
    "vitest.config.mts",
    "vitest.setup.ts",
    "tsconfig.json",
    "tsconfig.spec.json",
  ]) {
    const ran = names(planFor([f]).ran);
    assert.ok(ran.includes("pnpm test"), f);
    assert.ok(!ran.includes("pnpm build"), f);
  }
});

test("--all runs the suite, the build and every crate, whatever changed", () => {
  const all = { ...sel(), rust: true, crates: [...deps.keys()] };
  const p = plan(all, { files: [], rules, all: true });
  assert.deepEqual(names(p.ran).slice(0, 7), [
    "ratchets",
    "pnpm check",
    "pnpm lint",
    "pnpm format:check",
    "pnpm test",
    "pnpm build",
    "cargo fmt --check",
  ]);
  assert.deepEqual(p.skipped, []);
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
    step.name === "two" ? { status: 3, output: "boom\n" } : { status: 0, output: "" };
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

// The release pull request (#2302): the `diff` step of the `changes` job in ci.yml, run on a real merge ref.

const repoRoot = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");

/** The shell text and the `env` expressions of the `diff` step. */
function diffStep() {
  const lines = fs
    .readFileSync(path.join(repoRoot, ".github/workflows/ci.yml"), "utf8")
    .split("\n");
  const start = lines.indexOf("      - id: diff");
  const run = lines.indexOf("        run: |", start);
  const end = lines.findIndex((l, i) => i > run && l !== "" && !l.startsWith(" ".repeat(10)));
  const env = lines.slice(start + 2, run).map((l) => l.trim().match(/^(\w+): \$\{\{ (.+) \}\}$/));
  return {
    env: env.map((m) => [m[1], m[2]]),
    script: lines
      .slice(run + 1, end)
      .map((l) => l.slice(10))
      .join("\n"),
  };
}

/**
 * The areas the step reports for a release pull request: `release/next` is the second parent of the checked out merge
 * commit, `main` (the first) has the commit that writes `onMain` on top of the common base.
 */
function releaseAreas(t, onMain) {
  const copy = (file) => fs.readFileSync(path.join(repoRoot, file), "utf8");
  const gate = ["scripts/check-changed.mjs", "scripts/changed-paths.json"];
  const repo = fixture(t, {
    ...Object.fromEntries(gate.map((file) => [file, copy(file)])),
    "src-tauri/crates/.keep": "",
  });
  const git = (...args) =>
    execFileSync("git", ["-c", "user.name=t", "-c", "user.email=t@example.invalid", ...args], {
      cwd: repo,
      encoding: "utf8",
    }).trim();
  const commit = (files) => {
    for (const [file, text] of Object.entries(files)) {
      fs.mkdirSync(path.join(repo, path.dirname(file)), { recursive: true });
      fs.writeFileSync(path.join(repo, file), text);
    }
    git("add", "-A");
    git("commit", "-q", "--no-gpg-sign", "-m", "c");
    return git("rev-parse", "HEAD");
  };
  git("init", "-q", "-b", "main");
  commit({});
  git("switch", "-q", "-c", "release/next");
  // What release/next adds against main must not count.
  const head = commit({ "src/app/app.ts": "new", "src-tauri/src/lib.rs": "new" });
  git("switch", "-q", "main");
  const base = commit(onMain);
  git("merge", "-q", "--no-ff", "--no-gpg-sign", "-m", "merge", head);

  const temp = fixture(t, {});
  const output = path.join(temp, "output");
  const values = {
    "github.event_name": "pull_request",
    "github.event.pull_request.base.sha": base,
    "github.event.pull_request.head.sha": head,
    "github.event.before": "",
    "github.head_ref": "release/next",
  };
  const step = diffStep();
  const env = Object.fromEntries(step.env.map(([name, expression]) => [name, values[expression]]));
  // GitHub runs a `run` step with `bash -e`.
  execFileSync("bash", ["-e", "-c", step.script], {
    cwd: repo,
    env: { ...process.env, ...env, GITHUB_OUTPUT: output, RUNNER_TEMP: temp },
    stdio: "pipe",
  });
  return Object.fromEntries(
    fs
      .readFileSync(output, "utf8")
      .split("\n")
      .filter(Boolean)
      .map((line) => line.split("=")),
  );
}

const noArea = { frontend: "false", rust: "false", compat: "false", e2e: "false" };

test("release PR: a Cargo lock or manifest only main changes runs the rust jobs", (t) => {
  for (const file of ["src-tauri/Cargo.lock", "src-tauri/Cargo.toml"]) {
    assert.deepEqual(
      releaseAreas(t, { [file]: "main" }),
      { ...noArea, rust: "true", compat: "true" },
      file,
    );
  }
});

test("release PR: a pnpm lock only main changes runs the frontend jobs", (t) => {
  assert.deepEqual(releaseAreas(t, { "pnpm-lock.yaml": "main" }), {
    ...noArea,
    frontend: "true",
    e2e: "true",
  });
});

test("release PR: a changelog commit on main runs no area", (t) => {
  assert.deepEqual(releaseAreas(t, { "CHANGELOG.md": "main" }), noArea);
});

test("release PR: a path rule script only main changes runs every area", (t) => {
  const script = fs.readFileSync(path.join(repoRoot, "scripts/check-changed.mjs"), "utf8");
  assert.deepEqual(releaseAreas(t, { "scripts/check-changed.mjs": `${script}// main\n` }), {
    frontend: "true",
    rust: "true",
    compat: "true",
    e2e: "true",
  });
});
