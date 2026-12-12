import assert from "node:assert/strict";
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import {
  agentsMdSize,
  answeredCommands,
  countClassAssertions,
  countServerStarts,
  countTestPatterns,
  denyExceptionProblems,
  invokedCommands,
  isTrackedPath,
  leaksTempDirs,
  multiSentenceLines,
  pathsIn,
  sentenceLines,
  cssClassAssertions,
  testServerStarts,
  tuiJoins,
} from "./checks.mjs";
import { compare, formatBaseline, parseBaseline, prune } from "./core.mjs";
import { runRatchet } from "./run.mjs";

const map = (o) => new Map(Object.entries(o));

test("baseline round trip, sorted", () => {
  const text = formatBaseline(map({ "b file.rs": 2, "a.rs": 900 }));
  assert.equal(text, "a.rs\t900\nb file.rs\t2\n");
  assert.deepEqual(parseBaseline(text), map({ "a.rs": 900, "b file.rs": 2 }));
});

test("a new entry fails", () => {
  const r = compare(map({ "a.rs": 900 }), map({ "a.rs": 900, "b.rs": 801 }));
  assert.equal(r.ok, false);
  assert.deepEqual(r.added, [{ key: "b.rs", count: 801 }]);
});

test("a higher count fails", () => {
  const r = compare(map({ "a.rs": 900 }), map({ "a.rs": 901 }));
  assert.equal(r.ok, false);
  assert.deepEqual(r.higher, [{ key: "a.rs", count: 901, was: 900 }]);
});

test("a stale entry fails", () => {
  const r = compare(map({ "a.rs": 900 }), map({}));
  assert.equal(r.ok, false);
  assert.deepEqual(r.stale, [{ key: "a.rs", was: 900 }]);
});

test("equal and lower counts pass", () => {
  assert.equal(compare(map({ "a.rs": 900 }), map({ "a.rs": 900 })).ok, true);
  const r = compare(map({ "a.rs": 900 }), map({ "a.rs": 850 }));
  assert.equal(r.ok, true);
  assert.equal(r.lower.length, 1);
});

test("prune removes and lowers, never adds or raises", () => {
  const baseline = map({ gone: 5, lower: 9, same: 3, higher: 4 });
  const current = map({ lower: 7, same: 3, higher: 6, fresh: 2 });
  assert.deepEqual(prune(baseline, current), map({ lower: 7, same: 3, higher: 4 }));
});

test("prune on disk leaves a new entry failing", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ratchets-"));
  fs.writeFileSync(path.join(dir, "demo.txt"), "gone\t5\nkept\t3\n");
  const ratchet = { name: "demo", measure: () => map({ kept: 2, fresh: 1 }) };
  const r = runRatchet(ratchet, { prune: true, dir });
  assert.equal(fs.readFileSync(path.join(dir, "demo.txt"), "utf8"), "kept\t2\n");
  assert.equal(r.ok, false);
  assert.deepEqual(r.added, [{ key: "fresh", count: 1 }]);
});

test("a fixed ratchet ignores a baseline", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ratchets-"));
  fs.writeFileSync(path.join(dir, "size.txt"), "AGENTS.md\t99999\n");
  const r = runRatchet(
    { name: "size", fixed: true, measure: () => map({ "AGENTS.md": 99999 }) },
    { dir },
  );
  assert.equal(r.ok, false);
});

test("AGENTS.md of 8000 characters passes, of 8001 fails", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ratchets-"));
  const file = path.join(dir, "AGENTS.md");
  // A multibyte character: the limit counts characters, not bytes.
  fs.writeFileSync(file, "→".repeat(8000));
  assert.deepEqual(agentsMdSize(dir), map({}));
  fs.writeFileSync(file, "→".repeat(8001));
  assert.deepEqual(agentsMdSize(dir), map({ "AGENTS.md characters (limit 8000)": 8001 }));
  fs.rmSync(dir, { recursive: true });
});

test("test patterns count waits and unnumbered skips", () => {
  const text = [
    "std::thread::sleep(d);",
    "setTimeout(() => {}, 5);",
    "#[ignore]",
    '#[ignore = "live"]',
    "// #12 needs a server",
    "#[ignore]",
    "it.skip('x', () => {});",
    "it.skip('y'); // #99",
  ].join("\n");
  assert.deepEqual(countTestPatterns(text), { waits: 2, skips: 3 });
});

test("doc paths: backticked paths and link targets in repository directories only", () => {
  const tops = new Set(["src", "docs"]);
  const text =
    "`src/app/a.ts` `src/x/{a,b}.ts` `core/b.ts` `src/app/c.ts:12` [adr](../adr/x.md) `docs/p.md`";
  assert.deepEqual([...pathsIn(text, tops)].sort(), ["docs/p.md", "src/app/a.ts", "src/app/c.ts"]);
});

test("doc paths: only tracked files and their directories exist, not ignored local ones", () => {
  const files = ["src/app/a.ts", ".claude/settings.json", "docs/agents/x.md"];
  assert.equal(isTrackedPath("src/app/a.ts", files), true);
  assert.equal(isTrackedPath("src/app", files), true);
  assert.equal(isTrackedPath("src/app/", files), true);
  assert.equal(isTrackedPath("./src/app", files), true);
  assert.equal(isTrackedPath("src/ap", files), false);
  assert.equal(isTrackedPath(".claude/worktrees", files), false);
});

test("deny exceptions need a reason and a future expiry", () => {
  const ok = 'ignore = [\n  { id = "RUSTSEC-1", reason = "no fix, expires 2027-01-01" },\n]\n';
  assert.equal(denyExceptionProblems(ok, "2026-11-21").size, 0);
  assert.equal(denyExceptionProblems(ok, "2027-01-02").size, 1);
  const noDate = 'ignore = [\n  { id = "RUSTSEC-1", reason = "no fix" },\n]\n';
  assert.equal(denyExceptionProblems(noDate, "2026-11-21").size, 1);
  const noReason = 'ignore = [\n  "RUSTSEC-1",\n]\n';
  assert.equal(denyExceptionProblems(noReason, "2026-11-21").size, 1);
  const lic = '[[licenses.exceptions]]\ncrate = "x"\nallow = ["GPL-3.0"]\n';
  assert.equal(denyExceptionProblems(lic, "2026-11-21").size, 1);
  assert.equal(denyExceptionProblems('ignore = [\n  # { id = "x" },\n]\n').size, 0);
});

test("a test directory under temp_dir() that nothing removes is a leak", () => {
  const leak = `#[cfg(test)]
mod tests {
    fn temp(name: &str) -> PathBuf {
        let dir = std::env::temp_dir().join(format!("poimen-x-{}-{name}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }
}`;
  assert.equal(leaksTempDirs(leak), true);
  assert.equal(leaksTempDirs(leak.replace("create_dir_all(&dir)", 'write(&dir, "")')), true);
});

test("a TempDir or TestDir guard is not a leak", () => {
  const guarded = `#[cfg(test)]
mod tests {
    fn temp() -> tempfile::TempDir {
        std::fs::write(a_file_below(std::env::temp_dir()), "").unwrap();
        tempfile::tempdir().unwrap()
    }
}`;
  assert.equal(leaksTempDirs(guarded), false);
  assert.equal(leaksTempDirs(guarded.replace("tempfile::TempDir", "TestDir")), false);
});

test("an integration test may not make a temp path of its own, also with a removal or a guard", () => {
  const removed = `fn t() {
    let _guard = tempfile::tempdir().unwrap();
    let dir = std::env::temp_dir()
        .join("a");
    std::fs::create_dir_all(&dir).unwrap();
    std::fs::remove_dir_all(&dir).unwrap();
}`;
  assert.equal(leaksTempDirs(removed, "src-tauri/crates/poimen-server/tests/a.rs"), true);
  const tmp = `fn t() { let dir = PathBuf::from("/tmp").join("a"); }`;
  assert.equal(leaksTempDirs(tmp, "src-tauri/crates/poimen-console/tests/a.rs"), true);
  const guarded = `fn t() { let dir = ServerDir::new("a-"); let cwd = std::env::temp_dir(); }`;
  assert.equal(leaksTempDirs(guarded, "src-tauri/crates/poimen-server/tests/a.rs"), false);
});

test("a unit test may not make a temp path of its own, also with a removal after use", () => {
  const removed = `fn prod() {}
#[cfg(test)]
mod tests {
    fn t() {
        let dir = std::env::temp_dir().join("a");
        std::fs::create_dir_all(&dir).unwrap();
        assert!(dir.exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }
}`;
  assert.equal(leaksTempDirs(removed, "src-tauri/src/a.rs"), true);
  // A `*_tests.rs` file has no `#[cfg(test)]` of its own.
  const own = `fn t() { let d = std::env::temp_dir().join("a"); }`;
  assert.equal(leaksTempDirs(own, "src-tauri/src/a_tests.rs"), true);
});

test("a test-only declaration does not turn the production code after it into test code", () => {
  const prod = `#[cfg(test)]
mod fake;
#[cfg(test)]
use fake::Fake;
fn cache() -> PathBuf { std::env::temp_dir().join("x") }
#[cfg(test)]
#[path = "a_tests.rs"]
mod tests;`;
  assert.equal(leaksTempDirs(prod, "src-tauri/src/lib.rs"), false);
});

test("production code that names temp_dir() and creates files is not a leak", () => {
  const prod = `fn socket() { let d = std::env::temp_dir().join("x"); std::fs::create_dir_all(&d).unwrap(); }
#[cfg(test)]
mod tests { #[test] fn t() { assert!(true); } }`;
  assert.equal(leaksTempDirs(prod), false);
  assert.equal(leaksTempDirs("fn t() { let h = std::env::temp_dir(); }"), false);
});

test("parseBaseline keeps the higher count of a duplicate key and formatBaseline writes one line", () => {
  const parsed = parseBaseline("a.rs\t900\nb.rs\t2\na.rs\t950\na.rs\t910\n");
  assert.equal(parsed.get("a.rs"), 950);
  assert.equal(formatBaseline(parsed), "a.rs\t950\nb.rs\t2\n");
});

test("baselines merge by union without a conflict in a temporary git repository", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ratchet-union-"));
  try {
    const git = (...args) =>
      execFileSync("git", ["-C", dir, ...args], {
        encoding: "utf8",
        stdio: "pipe",
      });
    const root = path.resolve(import.meta.dirname, "../..");
    git("init", "-q", "-b", "main");
    git("config", "user.email", "t@example.com");
    git("config", "user.name", "t");
    git("config", "commit.gpgsign", "false");
    fs.copyFileSync(path.join(root, ".gitattributes"), path.join(dir, ".gitattributes"));
    const file = path.join(dir, "scripts/ratchets/baselines/max-lines.txt");
    fs.mkdirSync(path.dirname(file), { recursive: true });
    fs.writeFileSync(file, "a.rs\t900\nd.rs\t900\n");
    git("add", ".");
    git("commit", "-q", "-m", "base");
    git("checkout", "-q", "-b", "one");
    fs.writeFileSync(file, "a.rs\t900\nb.rs\t850\nd.rs\t900\n");
    git("commit", "-qam", "one");
    git("checkout", "-q", "main");
    git("checkout", "-q", "-b", "two");
    fs.writeFileSync(file, "a.rs\t900\nc.rs\t820\nd.rs\t900\n");
    git("commit", "-qam", "two");
    git("merge", "-q", "--no-edit", "one");
    const merged = parseBaseline(fs.readFileSync(file, "utf8"));
    assert.deepEqual([...merged.keys()].sort(), ["a.rs", "b.rs", "c.rs", "d.rs"]);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("invoked commands come out of a source text, also over several lines", () => {
  const text = `
    await this.bridge.invoke("a_cmd", { x: 1 });
    await invoke<Foo | null>('b_cmd');
    await this.bridge.invoke<Partial<T> | null>(
      "c_cmd",
      {},
    );
    await this.bridge.invoke(command, args);
  `;
  assert.deepEqual([...invokedCommands(text)].sort(), ["a_cmd", "b_cmd", "c_cmd"]);
});

test("answered commands are the keys of the demo tables, not nested keys", () => {
  const text = `
  backend.fixed({
    app_version: "1",
    snapshot: {
      nested_key: 1,
    },
  });
  backend.answer({
    fs_list: (args) => [],
  });
`;
  assert.deepEqual([...answeredCommands(text)].sort(), ["app_version", "fs_list", "snapshot"]);
});

/** A temporary directory with the given files, removed after `run`. */
function withFiles(files, run) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ratchet-probe-"));
  try {
    for (const [file, text] of Object.entries(files)) {
      fs.mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
      fs.writeFileSync(path.join(dir, file), text);
    }
    return run(dir, Object.keys(files));
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

test("a bare join in a TUI test fails, join_within and other joins pass", () => {
  const tui = "src-tauri/crates/poimen-console/tests/tui_x.rs";
  const other = "src-tauri/crates/poimen-console/tests/mcp.rs";
  const probe = {
    [tui]:
      'use ratatui::backend::TestBackend;\nfn t() { r.handle.join().unwrap(); dir.join("a"); }',
    [other]: "fn t() { writer.join().unwrap(); }",
  };
  assert.deepEqual(withFiles(probe, tuiJoins), map({ [tui]: 1 }));
});

test("a server start in test code fails, in production code it passes", () => {
  const file = "src-tauri/src/a.rs";
  const text = `fn prod() { SystemRunner::new(); }
#[cfg(test)]
mod tests {
    fn spawn_server() {}
    #[test]
    fn t() { ensure_running(&SystemRunner::new(), true); }
}`;
  assert.deepEqual(withFiles({ [file]: text }, testServerStarts), map({ [file]: 1 }));
  const tests = "src-tauri/crates/poimen-server/tests/a.rs";
  assert.equal(countServerStarts("fn t() { stdio::spawn_server(); }", tests), 1);
  assert.equal(countServerStarts("fn t() { ensure_for_console(); }", tests), 1);
});

test("assertions on a CSS class fail", () => {
  const probes = [
    'expect(el.classList).toContain("card");',
    'expect(el.classList.contains("card")).toBe(true);',
    'expect(el.querySelector(".mark")?.className).toContain("s-added");',
    'await expect(page.locator("x")).toHaveClass(/on/);',
    'expect(el.getAttribute("class")).toBe("a");',
    'expect(el.querySelector(".title")).toBeNull();',
    'expect(\n  root(f).querySelector<HTMLElement>("app-x .bar"),\n).not.toBeNull();',
    'expect(el.querySelectorAll("li.item").length).toBe(2);',
    'expect(el.querySelectorAll(".row")).toHaveLength(1);',
  ];
  for (const probe of probes) assert.equal(countClassAssertions(probe), 1, probe);
  const spec = "src/app/a.spec.ts";
  assert.deepEqual(withFiles({ [spec]: probes[0] }, cssClassAssertions), map({ [spec]: 1 }));
});

test("assertions on what the user sees pass, also when a class finds the element", () => {
  const valid = [
    'expect(el.querySelector(".title")?.textContent).toBe("Ports");',
    'expect(el.querySelector("[role=alert]")).not.toBeNull();',
    "expect(el.querySelector('a[href=\"b.ts\"]')).toBeTruthy();",
    'el.querySelector<HTMLButtonElement>(".save")!.click(); expect(saved).toBe(true);',
    'document.documentElement.classList.add("app-dark"); expect(colors()).toBe("dark");',
  ];
  for (const text of valid) assert.equal(countClassAssertions(text), 0, text);
});

test("a line with two sentences fails", () => {
  const probes = [
    "One thing. Another thing.",
    "- Start it: `a.ts`. `b.ts` reads it.",
    "1. It ends. poimen goes on.",
    "Is it done? [the list](x.md) says so.",
  ];
  for (const probe of probes) assert.deepEqual(multiSentenceLines(probe), [1], probe);
  assert.deepEqual(
    withFiles({ "docs/agents/a.md": probes[0], "docs/other.md": probes[0] }, sentenceLines),
    map({ "docs/agents/a.md": 1 }),
  );
});

test("one sentence, code, tables, comments and abbreviations pass", () => {
  const text = [
    "One sentence, e.g. This one, i.e. `Another`.",
    "Version 1.2 of `a. B` is in [x](a.md#b. C).",
    '"Create pull requests..." (`a.ts`) opens a dialog.',
    "## 2. Heading",
    "| A. B | C |",
    "```sh",
    "echo A. B",
    "```",
    "<!-- A. B",
    "C. D -->",
  ].join("\n");
  assert.deepEqual(multiSentenceLines(text), []);
});
