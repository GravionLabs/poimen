import assert from "node:assert/strict";
import { execFileSync, spawnSync } from "node:child_process";
import fs from "node:fs";
import os from "node:os";
import path from "node:path";
import { test } from "node:test";
import {
  agentsMdSize,
  answeredCommands,
  countClassAssertions,
  countHandWrittenConfigs,
  countServerStarts,
  countTestPatterns,
  denyExceptionProblems,
  docPaths,
  invokedCommands,
  isTrackedPath,
  leaksTempDirs,
  multiSentenceLines,
  pathsIn,
  sentenceLines,
  cssClassAssertions,
  testServerStarts,
  testServerConfigs,
  gitCalls,
  homeDirCalls,
  tuiJoins,
  testCommands,
  vendorDifferences,
  scriptTests,
  testsRunBy,
  tauriModuleMocks,
  coreImports,
  importCircles,
  importsOf,
} from "./checks.mjs";

const map = (o) => new Map(Object.entries(o));

test("AGENTS.md of 8000 characters passes, of 8001 fails", () => {
  // A multibyte character: the limit counts characters, not bytes.
  withFiles({ "AGENTS.md": "→".repeat(8000) }, (dir, files) =>
    assert.deepEqual(agentsMdSize(dir, files), map({})),
  );
  withFiles({ "AGENTS.md": "→".repeat(8001) }, (dir, files) =>
    assert.deepEqual(agentsMdSize(dir, files), map({ "AGENTS.md characters (limit 8000)": 8001 })),
  );
});

test("a nested AGENTS.md over 2000 characters fails, one of a fixture, a template or a skill is left alone", () => {
  withFiles(
    {
      "AGENTS.md": "→".repeat(2001),
      "e2e/AGENTS.md": "→".repeat(2000),
      "src-tauri/AGENTS.md": "→".repeat(2001),
      "src-tauri/tests/fixtures/repo/AGENTS.md": "→".repeat(2001),
      "site/templates/AGENTS.md": "→".repeat(2001),
      ".agents/skills/x/AGENTS.md": "→".repeat(2001),
      "docs/OTHER-AGENTS.md": "→".repeat(2001),
    },
    (dir, files) =>
      assert.deepEqual(
        agentsMdSize(dir, files),
        map({ "src-tauri/AGENTS.md characters (limit 2000)": 2001 }),
      ),
  );
});

test("a folder of reference files for agents fails", () => {
  withFiles({ "AGENTS.md": "x\n", "docs/agents/a.md": "x\n" }, (dir, files) =>
    assert.deepEqual(agentsMdSize(dir, files), map({ "docs/agents exists": 1 })),
  );
  withFiles({ "AGENTS.md": "x\n", "docs/agents-md-refs/notes.md": "x\n" }, (dir, files) =>
    assert.deepEqual(agentsMdSize(dir, files), map({ "docs/agents-md-refs exists": 1 })),
  );
});

test("doc paths and sentence lines check AGENTS.md at the root only", () => {
  withFiles(
    {
      "AGENTS.md": "See `docs/missing.md`. Two sentences.\n",
      "docs/x/y.md": "See `docs/missing.md`. Two sentences.\n",
      "src/app/a.ts": "\n",
    },
    (dir, files) => {
      assert.deepEqual(docPaths(dir, files), map({ "AGENTS.md docs/missing.md": 1 }));
      assert.deepEqual(sentenceLines(dir, files), map({ "AGENTS.md": 1 }));
    },
  );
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
  const files = ["src/app/a.ts", ".claude/settings.json", "docs/x.md"];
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
  const tui = "src-tauri/crates/poimen-console/tests/it/tui_x.rs";
  const other = "src-tauri/crates/poimen-console/tests/it/mcp.rs";
  const probe = {
    [tui]:
      'use ratatui::backend::TestBackend;\nfn t() { r.handle.join().unwrap(); dir.join("a"); }',
    [other]: "fn t() { writer.join().unwrap(); }",
  };
  assert.deepEqual(withFiles(probe, tuiJoins), map({ [tui]: 1 }));
});

test("a direct process spawn in test code fails, in production code and in test_env it passes", () => {
  const file = "src-tauri/src/a.rs";
  const call = 'std::process::Command::new("git");';
  const probe = {
    [file]: `fn a() { ${call} }\n#[cfg(test)]\nmod tests { fn b() { ${call} } }\n`,
    "src-tauri/src/b.rs": `#[cfg(test)]\nfn helper() {}\nfn a() { ${call} }\n`,
    "src-tauri/crates/poimen-core/tests/it/c.rs": 'fn a() { gui_path::command("git"); }\n',
    "src-tauri/test-support/d.rs": 'fn a() { CommandBuilder::new("sh"); }\n',
    "src-tauri/test-support/test_env.rs": `fn a() { ${call} }\n`,
    "src-tauri/crates/poimen-core/tests/it/e.rs": 'fn a() { test_env::command("git", d); }\n',
  };
  assert.deepEqual(
    withFiles(probe, testCommands),
    map({
      [file]: 1,
      "src-tauri/crates/poimen-core/tests/it/c.rs": 1,
      "src-tauri/test-support/d.rs": 1,
    }),
  );
});

test("a git call beside git_command fails, in test code it passes", () => {
  const file = "src-tauri/src/a.rs";
  const call = 'gui_path::command("git").arg("status");';
  const probe = {
    [file]: `fn a() { ${call} }\n#[cfg(test)]\nmod tests { fn b() { ${call} } }\n`,
    "src-tauri/crates/poimen-core/src/git_command.rs": `fn a() { ${call} }\n`,
    "src-tauri/crates/poimen-core/tests/b.rs": `fn a() { ${call} }\n`,
    "src-tauri/src/c_tests.rs": `fn a() { ${call} }\n`,
  };
  assert.deepEqual(withFiles(probe, gitCalls), map({ [file]: 1 }));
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
    withFiles({ "AGENTS.md": probes[0], "docs/other.md": probes[0] }, sentenceLines),
    map({ "AGENTS.md": 1 }),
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

const workflow = [
  "# node scripts/in-comment.test.mjs",
  "on:",
  "  pull_request:",
  '    paths: ["scripts/in-paths.test.mjs"]',
  "jobs:",
  "  a:",
  "    steps:",
  "      - run: node --test scripts/inline.test.mjs scripts/second.test.mts",
  "      - run: |",
  "          # bash scripts/in-comment.test.mjs",
  "          echo scripts/echoed.test.sh # bash scripts/in-comment.test.mjs",
  "          # later: true && node --test scripts/in-comment.test.mjs",
  "          # later: true; bash scripts/in-comment.test.mjs",
  '          A="x y" bash ./scripts/block.test.sh # node scripts/in-comment.test.mjs',
  "          node --test scripts/inline.test.mjs # scripts/in-comment.test.mjs",
  "          node --test \\",
  "            scripts/continued.test.mjs",
  "      - name: folded",
  "        run: >-",
  "          node --test",
  "          scripts/folded.test.mjs",
  "",
].join("\n");

const probe = (files, exceptions) =>
  withFiles(files, (dir, names) => [...scriptTests(dir, names, exceptions).keys()]);

test("a script test that no workflow runs fails, also when a comment names it", () => {
  const run = ["inline.test.mjs", "second.test.mts", "block.test.sh", "continued.test.mjs"];
  const files = { ".github/workflows/ci.yml": workflow };
  for (const name of [...run, "folded.test.mjs", "missing.test.mjs", "in-comment.test.mjs"])
    files[`scripts/${name}`] = "";
  files["scripts/in-paths.test.mjs"] = "";
  files["scripts/echoed.test.sh"] = "";
  files["scripts/helper.mjs"] = "";
  assert.deepEqual(probe(files, {}), [
    "scripts/missing.test.mjs is run by no workflow",
    "scripts/in-comment.test.mjs is run by no workflow",
    "scripts/in-paths.test.mjs is run by no workflow",
    "scripts/echoed.test.sh is run by no workflow",
  ]);
});

test("variables before a command are skipped, without backtracking on repeated quotes", () => {
  const set = `      - run: A= B='x y' C=a"b c"d node --test scripts/a.test.mjs`;
  assert.deepEqual([...testsRunBy(set)], ["scripts/a.test.mjs"]);
  // Ambiguous value patterns take longer than the test run here.
  assert.deepEqual([...testsRunBy(`      - run: a=${'""\ta='.repeat(5000)} x`)], []);
});

test("a script test that the include of vitest matches passes", () => {
  const files = {
    "vitest.config.mts": [
      "export default { test: {",
      '  // include: ["scripts/**"],',
      '  include: ["src/**/*.spec.ts", "scripts/videos/**/*.test.mjs"],',
      "} };",
    ].join("\n"),
    "scripts/videos/a.test.mjs": "",
    "scripts/videos/deep/b.test.mjs": "",
    "scripts/videos/c.test.sh": "",
    "scripts/d.test.mjs": "",
  };
  assert.deepEqual(probe(files, {}), [
    "scripts/videos/c.test.sh is run by no workflow",
    "scripts/d.test.mjs is run by no workflow",
  ]);
});

test("an exception passes; one without a reason or without its file fails", () => {
  const files = { "scripts/a.test.mjs": "", "scripts/b.test.mjs": "" };
  const exceptions = {
    "scripts/a.test.mjs": "runs from a copy",
    "scripts/b.test.mjs": " ",
    "scripts/gone.test.mjs": "was here",
  };
  assert.deepEqual(probe(files, exceptions), [
    "exception scripts/b.test.mjs has no reason",
    "exception scripts/gone.test.mjs names no file",
  ]);
});

test("a spec that mocks a module of @tauri-apps counts, the spec of TauriBridge does not", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ratchet-tauri-"));
  const files = {
    "src/app/a.spec.ts":
      'vi.mock("@tauri-apps/api/core", () => ({}));\nvi.mock("@tauri-apps/api/event");\n',
    "src/app/b.spec.ts": "vi.doMock(\n  '@tauri-apps/plugin-dialog',\n);\n",
    "mobile/src/c.spec.ts": 'vi.mock(import("@tauri-apps/plugin-opener"), () => ({}));\n',
    "src/app/fake.spec.ts":
      'vi.mock("./tauri");\nimport type { Channel } from "@tauri-apps/api/core";\n',
    "src/app/core/tauri.spec.ts": 'vi.mock("@tauri-apps/api/core");\n',
    "src/app/core/tauri.mock.ts": 'vi.mock("@tauri-apps/api/core");\n',
  };
  try {
    for (const [file, text] of Object.entries(files)) {
      fs.mkdirSync(path.join(dir, path.dirname(file)), { recursive: true });
      fs.writeFileSync(path.join(dir, file), text);
    }
    assert.deepEqual(
      [...tauriModuleMocks(dir, Object.keys(files))],
      [
        ["src/app/a.spec.ts", 1],
        ["src/app/b.spec.ts", 1],
        ["mobile/src/c.spec.ts", 1],
      ],
    );
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("a test file with a hand-written server config counts, one with a base or a return type does not", () => {
  const written = `
    fn config(dir: &Path) -> Config {
        Config {
            socket: dir.join("run}").join(".."),
            state_file: dir.join("state"), // ..not a base
            scrollback: (0..5).len(),
        }
    }
    fn other() { let c = ServerConfig { state_file, home: None }; }
  `;
  assert.equal(countHandWrittenConfigs(written), 2);
  const built = `
    fn config(dir: &ServerDir) -> Config {
        Config { state_file: dir.join("s"), ..dir.config() }
    }
    fn host() { let c = Config { token: None }; let m = MachineConfig { state_file }; }
  `;
  assert.equal(countHandWrittenConfigs(built), 0);
});

test("a config in a unit test file with only tokio tests counts, one in production code does not", () => {
  const tokio = `
    fn start() { Config { socket, state_file }; }
    #[tokio::test(start_paused = true)]
    async fn t() {}
  `;
  const files = {
    "src-tauri/crates/poimen-server/src/relay_client/stream_tests.rs": tokio,
    "src-tauri/crates/poimen-server/src/start.rs":
      "fn start() { Config { socket, state_file }; }\n",
  };
  withFiles(files, (dir) =>
    assert.deepEqual(
      testServerConfigs(dir, Object.keys(files)),
      map({ "src-tauri/crates/poimen-server/src/relay_client/stream_tests.rs": 1 }),
    ),
  );
});

test("calls of home_dir() below src-tauri/src are counted, not its definition or a comment", () => {
  const files = {
    "src-tauri/src/lib.rs":
      "fn home_dir() -> Option<PathBuf> {\n    std::env::home_dir()\n}\n// see home_dir()\nfn a() { crate::home_dir(); }\n",
    "src-tauri/src/other.rs": "fn b() { test_home_dir(); }\n",
    "src-tauri/crates/poimen-core/src/c.rs": "fn c() { home_dir(); }\n",
  };
  withFiles(files, (dir) =>
    assert.deepEqual(homeDirCalls(dir, Object.keys(files)), map({ "src-tauri/src/lib.rs": 2 })),
  );
});

const RUNNER = import.meta.dirname;

/** One new violation per check: the files that make each ratchet of an otherwise clean repository fail. */
const VIOLATIONS = {
  "max-lines": { "src/app/long.ts": "x\n".repeat(801) },
  "test-patterns": { "src/app/a.spec.ts": "setTimeout(done, 5);\n" },
  "test-temp-dirs": {
    "src-tauri/crates/poimen-core/tests/leak.rs":
      'fn t() { let d = std::env::temp_dir().join("a"); }\n',
  },
  "doc-paths": { "AGENTS.md": "See `scripts/missing.md`\n" },
  "agents-md-size": { "e2e/AGENTS.md": `${"x".repeat(2001)}\n` },
  "deny-exceptions": { "src-tauri/deny.toml": 'ignore = [\n  "RUSTSEC-1",\n]\n' },
  "demo-answers": {
    "src/demo/poimen/demo.ts": "\n",
    "src/app/b.ts": 'invoke("unanswered");\n',
  },
  "tui-join": {
    "src-tauri/crates/poimen-console/tests/it/tui.rs": "use TestBackend;\nfn t() { h.join(); }\n",
  },
  "git-calls": { "src-tauri/src/git.rs": 'fn a() { gui_path::command("git"); }\n' },
  "home-dir-calls": { "src-tauri/src/h.rs": "fn a() { home_dir(); }\n" },
  "test-command": {
    "src-tauri/crates/poimen-core/tests/it/spawn.rs": 'fn t() { Command::new("git"); }\n',
  },
  "test-server-start": {
    "src-tauri/crates/poimen-server/tests/s.rs": "fn t() { spawn_server(); }\n",
  },
  "test-server-config": {
    "src-tauri/crates/poimen-server/tests/it/config.rs":
      "fn t() { Config { socket, state_file }; }\n",
  },
  "css-class-assertions": { "e2e/a.spec.ts": "expect(el.classList).toContain('a');\n" },
  "sentence-lines": { "README.md": "One thing. Another thing.\n" },
  "raw-button": { "src/app/c.ts": 'document.createElement("button");\n' },
  "native-select": { "src/app/d.ts": "const t = `<select>`;\n" },
  "title-attributes": { "src/app/e.html": '<span title="x"></span>\n' },
  "tauri-module-mocks": {
    "src/app/g.spec.ts": 'vi.mock("@tauri-apps/api/core", () => ({}));\n',
  },
  "hand-built-rows": { "src/app/sidebar/f.html": '<div role="treeitem"></div>\n' },
  "import-circles": {
    "src/app/g/g.ts": 'import { h } from "./h";\n',
    "src/app/g/h.ts": 'import { g } from "./g";\n',
  },
  "core-imports": {
    "src/app/core/i.ts": 'import { j } from "../j/j";\n',
    "src/app/j/j.ts": "\n",
  },
  "script-tests": { "scripts/new.test.sh": "true\n" },
};

/** A git repository with the ratchets of this one and empty baselines, committed as the branch `base`. */
function withRepository(run) {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ratchet-runner-"));
  const ratchets = path.join(dir, "scripts/ratchets");
  const git = (...args) => execFileSync("git", ["-C", dir, ...args], { stdio: "pipe" });
  const write = (files) => {
    for (const [file, text] of Object.entries(files)) {
      fs.mkdirSync(path.dirname(path.join(dir, file)), { recursive: true });
      fs.writeFileSync(path.join(dir, file), text);
    }
    git("add", ".");
  };
  // No installed skill in this home, and none of the environment of a CI run.
  const env = { ...process.env, HOME: dir, GITHUB_BASE_REF: "", GITHUB_HEAD_REF: "", CI: "" };
  const runner = (...args) =>
    spawnSync(process.execPath, ["scripts/ratchets/run-ratchets.mts", "--base", "base", ...args], {
      cwd: dir,
      env,
      encoding: "utf8",
    });
  try {
    fs.cpSync(RUNNER, ratchets, { recursive: true });
    for (const file of fs.readdirSync(path.join(ratchets, "baselines")))
      fs.writeFileSync(path.join(ratchets, "baselines", file), "{}\n");
    git("init", "-q", "-b", "base");
    git("config", "user.email", "t@example.com");
    git("config", "user.name", "t");
    git("config", "commit.gpgsign", "false");
    write({
      "AGENTS.md": "clean\n",
      // The copied ratchets hold a script test, and the script-tests check has an exception that names a file.
      ".github/workflows/ci.yml": "- run: node --test scripts/ratchets/checks.test.mjs\n",
      "scripts/srt/entry.test.mjs": "",
    });
    git("commit", "-q", "-m", "base");
    git("checkout", "-q", "-b", "change");
    run({ dir, write, runner });
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
}

const failed = (output) => /^Failed: (.*)\. Each block/m.exec(output)?.[1].split(", ") ?? [];

test("the runner passes a clean repository and fails each check on one new violation", () => {
  withRepository(({ write, runner }) => {
    const clean = runner();
    assert.equal(clean.status, 0, clean.stdout + clean.stderr);
    for (const files of Object.values(VIOLATIONS)) write(files);
    const r = runner();
    assert.equal(r.status, 1, r.stdout + r.stderr);
    assert.deepEqual(failed(r.stdout), Object.keys(VIOLATIONS).sort(), r.stdout);
  });
});

test("a baseline raised against the base branch fails, although it matches the files", () => {
  withRepository(({ write, runner }) => {
    write(VIOLATIONS["raw-button"]);
    write({ "scripts/ratchets/baselines/raw-button.json": '{\n  "src/app/c.ts": 1\n}\n' });
    const r = runner();
    assert.equal(r.status, 1, r.stdout + r.stderr);
    assert.match(r.stdout, /Baseline grew against base/);
    assert.deepEqual(failed(r.stdout), ["raw-button"]);
  });
});

test("the vendored runner is compared with an installed skill and the difference is named", () => {
  const dir = fs.mkdtempSync(path.join(os.tmpdir(), "ratchet-vendor-"));
  try {
    const skill = path.join(dir, "skill");
    fs.mkdirSync(skill);
    for (const name of ["run-ratchets.mts", "baseline.mts"]) {
      const text = fs.readFileSync(path.join(RUNNER, name), "utf8");
      fs.writeFileSync(path.join(skill, name), text.split("// end of vendor header\n")[1]);
    }
    assert.deepEqual(vendorDifferences(RUNNER, [path.join(dir, "none"), skill]), []);
    assert.deepEqual(vendorDifferences(RUNNER, [path.join(dir, "none")]), []);
    fs.writeFileSync(path.join(skill, "baseline.mts"), "// a new rule\n");
    const [difference, ...rest] = vendorDifferences(RUNNER, [skill]);
    assert.match(difference, /^baseline\.mts differs from .* at its line 1: /);
    assert.deepEqual(rest, []);
  } finally {
    fs.rmSync(dir, { recursive: true, force: true });
  }
});

test("a circle of value imports in src/app is found, a type-only import closes none", () => {
  withFiles(
    {
      "src/app/a/one.ts": 'import { two } from "./two";\n',
      "src/app/a/two.ts": 'import {\n  three, // "kept"\n} from "../b/three";\n',
      "src/app/b/three.ts": 'export * from "../a/one";\n',
      "src/app/c/one.ts": 'import { two } from "./two";\n',
      "src/app/c/two.ts": [
        'import type { One } from "./one";',
        'import { type Other } from "./one";',
        'export type { One } from "./one";',
        '// import { one } from "./one";',
        'const example = `\nimport { one } from "./one";\n`;',
        'const later = () => import("./one");',
      ].join("\n"),
    },
    (dir, files) =>
      assert.deepEqual(
        importCircles(dir, files),
        map({
          "src/app/a/one.ts -> src/app/a/two.ts -> src/app/b/three.ts -> src/app/a/one.ts": 3,
        }),
      ),
  );
});

test("imports: only a clause of types alone is type-only", () => {
  const text = [
    'import type from "./a";',
    'import Main, { type B } from "./b";',
    'import { type C, d } from "./c";',
    'import "./e";',
    'import type * as f from "./f";',
    'export const g = "from";',
  ].join("\n");
  assert.deepEqual(
    importsOf(text).map((i) => [i.from, i.typeOnly]),
    [
      ["./a", false],
      ["./b", false],
      ["./c", false],
      ["./e", false],
      ["./f", true],
    ],
  );
});

test("an import from core into a feature is listed, from ui, themes or core or in a spec is not", () => {
  withFiles(
    {
      "src/app/core/a.ts": [
        'import { b } from "./b";',
        'import { u } from "../ui/u";',
        'import theme from "../themes/t";',
        'import type { S } from "../sidebar/s";',
        'const lazy = () => import("../sidebar/s");',
        'import { root } from "../root";',
      ].join("\n"),
      "src/app/core/a.spec.ts": 'import { s } from "../sidebar/s";\n',
      "src/app/core/b.ts": "\n",
      "src/app/ui/u.ts": "\n",
      "src/app/themes/t.ts": "\n",
      "src/app/sidebar/s.ts": 'import { b } from "../core/b";\n',
      "src/app/root.ts": "\n",
    },
    (dir, files) =>
      assert.deepEqual(
        coreImports(dir, files),
        map({
          "src/app/core/a.ts src/app/sidebar/s.ts": 2,
          "src/app/core/a.ts src/app/root.ts": 1,
        }),
      ),
  );
});
