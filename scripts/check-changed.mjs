// `pnpm check:changed [base]` runs the checks the changed paths need. The path rules are in scripts/changed-paths.json,
// which the `changes` job of .github/workflows/ci.yml reads too (`--github-output`; `--last-green` for a push).
// The frontend runs only the specs related to the changed files and no build; `--all` runs everything.
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";
import { fileURLToPath } from "node:url";

const root = path.resolve(path.dirname(fileURLToPath(import.meta.url)), "..");
const CRATES_DIR = "src-tauri/crates/";
const APP_CRATE = "poimen-app";
/** The phone app's crate: outside `src-tauri`, a member of its workspace. */
const MOBILE_DIR = "mobile/src-tauri/";
const MOBILE_CRATE = "poimen-mobile";

export function loadRules(file = path.join(root, "scripts", "changed-paths.json")) {
  const json = JSON.parse(fs.readFileSync(file, "utf8"));
  const compile = (list) => list.map((source) => new RegExp(source));
  return {
    frontend: compile(json.frontend),
    rust: compile(json.rust),
    rustAll: compile(json.rustAll),
    compat: compile(json.compat ?? []),
    releaseScripts: compile(json.releaseScripts),
    testsAll: compile(json.testsAll),
  };
}

const matches = (patterns, files) => files.some((f) => patterns.some((re) => re.test(f)));

/** Crate name -> names of the workspace crates it depends on (path dependencies). */
export function crateDeps(
  cratesRoot = path.join(root, "src-tauri", "crates"),
  mobileManifest = path.join(root, MOBILE_DIR, "Cargo.toml"),
) {
  const pathDeps = (manifest) =>
    [...fs.readFileSync(manifest, "utf8").matchAll(/^(poimen-[\w-]+)\s*=\s*\{[^}]*path\s*=/gm)].map(
      (m) => m[1],
    );
  const deps = new Map();
  for (const name of fs.readdirSync(cratesRoot)) {
    const manifest = path.join(cratesRoot, name, "Cargo.toml");
    if (!fs.existsSync(manifest)) continue;
    deps.set(name, pathDeps(manifest));
  }
  deps.set(APP_CRATE, [...deps.keys()]);
  if (fs.existsSync(mobileManifest)) deps.set(MOBILE_CRATE, pathDeps(mobileManifest));
  return deps;
}

/** The changed crates and every crate that depends on one of them, in name order. */
export function selectCrates(files, rules, deps) {
  if (!matches(rules.rust, files)) return [];
  if (matches(rules.rustAll, files)) return [...deps.keys()].sort();
  const changed = new Set();
  for (const f of files) {
    if (f.startsWith(CRATES_DIR)) {
      const name = f.slice(CRATES_DIR.length).split("/")[0];
      if (deps.has(name)) changed.add(name);
    } else if (f.startsWith(MOBILE_DIR)) {
      if (deps.has(MOBILE_CRATE)) changed.add(MOBILE_CRATE);
    } else if (f.startsWith("src-tauri/")) changed.add(APP_CRATE);
  }
  let grew = true;
  while (grew) {
    grew = false;
    for (const [name, list] of deps) {
      if (!changed.has(name) && list.some((d) => changed.has(d))) {
        changed.add(name);
        grew = true;
      }
    }
  }
  return [...changed].sort();
}

export function select(files, rules, deps) {
  const crates = selectCrates(files, rules, deps);
  return {
    frontend: matches(rules.frontend, files),
    rust: crates.length > 0,
    crates,
  };
}

/** The component sources that load a template or stylesheet: the `.ts` files beside it that name it. */
function componentsOf(file, base) {
  const dir = path.posix.dirname(file);
  const abs = path.join(base, dir);
  if (!fs.existsSync(abs)) return [];
  const url = `./${path.posix.basename(file)}`;
  return fs
    .readdirSync(abs)
    .filter((name) => name.endsWith(".ts") && !name.endsWith(".spec.ts"))
    .filter((name) => fs.readFileSync(path.join(abs, name), "utf8").includes(url))
    .map((name) => `${dir}/${name}`);
}

/**
 * The arguments of `vitest related` for the changed files. Templates and stylesheets are not in the import graph
 * (vitest.config.mts inlines a template), so they stand for the components that load them. Deleted files are left out.
 */
export function relatedSources(files, rules, base = root) {
  const sources = new Set();
  for (const file of files) {
    if (!matches(rules.frontend, [file])) continue;
    if (/\.(html|css)$/.test(file)) {
      for (const source of componentsOf(file, base)) sources.add(source);
    } else if (fs.existsSync(path.join(base, file))) sources.add(file);
  }
  return [...sources].sort();
}

function testStep(files, rules, base) {
  if (matches(rules.testsAll, files)) return { name: "pnpm test", cmd: "pnpm", args: ["test"] };
  const sources = relatedSources(files, rules, base);
  if (sources.length === 0) return null;
  return {
    name: `vitest related (${sources.length} file(s))`,
    cmd: "pnpm",
    args: ["exec", "vitest", "related", "--run", "--passWithNoTests", ...sources],
  };
}

/**
 * The steps to run and the ones to skip, as { name, cmd, args } and { name, reason }.
 * `files` are the changed files; `all` runs every area with the full suite and the build.
 */
export function plan(selection, { files = [], rules, all = false, base = root } = {}) {
  const ran = [{ name: "ratchets", cmd: "pnpm", args: ["ratchets"] }];
  const skipped = [];
  if (all || selection.frontend) {
    for (const s of ["check", "lint", "format:check"]) {
      ran.push({ name: `pnpm ${s}`, cmd: "pnpm", args: [s] });
    }
    if (all) {
      for (const s of ["test", "build"]) ran.push({ name: `pnpm ${s}`, cmd: "pnpm", args: [s] });
    } else {
      const tests = testStep(files, rules, base);
      if (tests) ran.push(tests);
      else skipped.push({ name: "tests", reason: "no changed file a spec can import" });
      skipped.push({ name: "pnpm build", reason: "CI builds; --all runs it here" });
    }
  } else {
    skipped.push({
      name: "frontend (check, lint, format:check, test, build)",
      reason: "no frontend paths changed",
    });
  }
  if (selection.rust) {
    const pkgs = selection.crates.flatMap((c) => ["-p", c]);
    const cwd = "src-tauri";
    ran.push({
      name: "cargo fmt --check",
      cmd: "cargo",
      args: ["fmt", "--check"],
      cwd,
    });
    ran.push({
      name: `cargo clippy (${selection.crates.join(", ")})`,
      cmd: "cargo",
      args: ["clippy", ...pkgs, "--all-targets", "--locked", "--", "-D", "warnings"],
      cwd,
    });
    ran.push({
      name: `cargo nextest run (${selection.crates.join(", ")})`,
      // Through the gate, which fails when the tests leave directories behind.
      cmd: "node",
      args: ["../scripts/gate.mjs", "test-dirs", "cargo", "nextest", "run", ...pkgs, "--locked"],
      cwd,
    });
    ran.push({
      name: `cargo test --doc (${selection.crates.join(", ")})`,
      cmd: "cargo",
      args: ["test", "--doc", ...pkgs, "--locked"],
      cwd,
    });
  } else {
    skipped.push({
      name: "rust (fmt, clippy, test)",
      reason: "no rust paths changed",
    });
  }
  return { ran, skipped };
}

function git(...args) {
  return execFileSync("git", args, { cwd: root, encoding: "utf8" }).trim();
}

/** Files changed since the merge base with `base`: committed, uncommitted and untracked. */
export function changedFiles(base) {
  const mergeBase = git("merge-base", base, "HEAD");
  const lines = [
    ...git("diff", "--name-only", mergeBase).split("\n"),
    ...git("ls-files", "--others", "--exclude-standard").split("\n"),
  ];
  return [...new Set(lines.filter(Boolean))].sort();
}

/**
 * The commit a push to `branch` is compared with: the newest of `commits` (HEAD and its ancestors, newest first) whose
 * run of the workflow ended green; undefined without one. A run of the release pull request has the same branch, but
 * covers only what `main` adds, so it does not count.
 */
export function lastGreen(runs, commits, branch) {
  const green = new Set(
    runs
      .filter((r) => r.conclusion === "success" && r.head_branch === branch)
      .filter((r) => r.event === "push" || r.event === "workflow_dispatch")
      .map((r) => r.head_sha),
  );
  return commits.find((sha) => green.has(sha));
}

/**
 * Runs one step. Quiet (the default): stdout and stderr are captured and returned, so a passing step prints nothing.
 * Verbose: the output streams as it is produced and `output` is empty.
 */
export function runStep(step, { verbose = false } = {}) {
  const r = spawnSync(step.cmd, step.args, {
    cwd: step.cwd ? path.join(root, step.cwd) : root,
    stdio: verbose ? "inherit" : "pipe",
    encoding: "utf8",
    shell: process.platform === "win32",
  });
  const output = verbose
    ? ""
    : `${r.stdout ?? ""}${r.stderr ?? ""}${r.error ? `${r.error.message}\n` : ""}`;
  return { status: r.status ?? 1, output };
}

/**
 * Runs the steps in order and stops at the first failure.
 * Returns { done: names of the passed steps, failed: { step, status, output } | null }.
 */
export function runSteps(steps, { verbose = false, run = runStep, log = () => {} } = {}) {
  const done = [];
  for (const step of steps) {
    if (verbose) log(`\n> ${step.name}`);
    const { status, output } = run(step, { verbose });
    if (status !== 0) return { done, failed: { step, status, output } };
    done.push(step.name);
  }
  return { done, failed: null };
}

function main(argv) {
  const args = argv.filter((a) => !a.startsWith("--"));
  if (argv.includes("--last-green")) {
    // CI: `changes` job of a push. Prints the commit, or nothing when no ancestor has a green run.
    const { workflow_runs: runs } = JSON.parse(fs.readFileSync(args[0], "utf8"));
    const commits = git("rev-list", "--topo-order", "HEAD").split("\n");
    console.log(lastGreen(runs, commits, args[1]) ?? "");
    return 0;
  }
  const rules = loadRules();
  const deps = crateDeps();
  if (argv.includes("--github-output")) {
    // CI: `changes` job. Without a base everything runs (decided in the workflow). A moved file counts with both names,
    // or a move out of an area would not run it.
    const files = git("diff", "--name-only", "--no-renames", args[0], "HEAD")
      .split("\n")
      .filter(Boolean);
    console.log(files.join("\n"));
    const s = select(files, rules, deps);
    const compat = matches(rules.compat, files);
    const releaseScripts = matches(rules.releaseScripts, files);
    const out =
      [
        `frontend=${s.frontend}`,
        `rust=${s.rust}`,
        `compat=${compat}`,
        `release_scripts=${releaseScripts}`,
      ].join("\n") + "\n";
    if (process.env.GITHUB_OUTPUT) fs.appendFileSync(process.env.GITHUB_OUTPUT, out);
    else process.stdout.write(out);
    return 0;
  }
  const base = args[0] ?? "origin/release/next";
  const files = changedFiles(base);
  const all = argv.includes("--all");
  const selection = select(files, rules, deps);
  if (all) {
    selection.crates = [...deps.keys()].sort();
    selection.rust = true;
  }
  const { ran, skipped } = plan(selection, { files, rules, all });
  if (argv.includes("--dry-run")) {
    console.log(`check:changed against ${base}: ${files.length} changed file(s)`);
    for (const s of skipped) console.log(`skip  ${s.name}: ${s.reason}`);
    for (const s of ran) console.log(`run   ${s.name}`);
    return 0;
  }
  const verbose = argv.includes("--verbose");
  const { done, failed } = runSteps(ran, { verbose, log: console.log });
  const skippedNames = skipped.map((s) => s.name).join(", ") || "-";
  if (!failed) {
    // A pass prints one line: the steps that ran and the ones skipped.
    console.log(
      `check:changed ok against ${base} (${files.length} changed file(s)); ran: ${done.join(", ") || "-"}; skipped: ${skippedNames}`,
    );
    return 0;
  }
  const { step, status, output } = failed;
  console.log(`\nFAILED ${step.name} (exit ${status})`);
  if (!verbose && output) process.stdout.write(output.endsWith("\n") ? output : `${output}\n`);
  console.log(`ran: ${done.join(", ") || "-"}`);
  console.log(`skipped: ${skippedNames}`);
  return status;
}

if (process.argv[1] && path.resolve(process.argv[1]) === fileURLToPath(import.meta.url)) {
  process.exit(main(process.argv.slice(2)));
}
