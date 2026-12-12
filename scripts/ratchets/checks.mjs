// The ratchets: each measures the repository and returns a Map of key to count. `fixed` ratchets have no baseline:
// any entry fails.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

export const MAX_LINES = 800;
export const AGENTS_MD_LIMIT = 8000;

function tracked(root) {
  const out = execFileSync("git", ["ls-files", "-z"], {
    cwd: root,
    maxBuffer: 1 << 28,
  }).toString("utf8");
  return out.split("\0").filter((f) => f !== "" && fs.existsSync(path.join(root, f)));
}

const read = (root, file) => fs.readFileSync(path.join(root, file), "utf8");
const lineCount = (text) =>
  text === "" ? 0 : text.split("\n").length - (text.endsWith("\n") ? 1 : 0);

const SOURCE = /^(src|src-tauri)\/.*\.(rs|ts|html|css)$/;
const EXCLUDED = /(^|\/)(vendor|gen|node_modules|target)\//;
const GENERATED = /\.(generated|gen)\.[a-z]+$|\.d\.ts$/;

export function maxLines(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!SOURCE.test(file) || EXCLUDED.test(file) || GENERATED.test(file)) continue;
    const n = lineCount(read(root, file));
    if (n > MAX_LINES) map.set(file, n);
  }
  return map;
}

const isTestFile = (file, text) =>
  /^(src|src-tauri)\//.test(file) &&
  !EXCLUDED.test(file) &&
  (/\.spec\.ts$/.test(file) ||
    (file.endsWith(".rs") && (/\/tests\//.test(file) || /#\[(cfg\(test\)|test)\]/.test(text))));

const WAIT = /\bthread::sleep\(|\bsetTimeout\(/;
const SKIP = /#\[ignore\b|\b(it|describe|test)\.skip\(|\bxit\(|\bxdescribe\(/;
const ISSUE = /#\d+/;

/** Counts of real-time waits and of skipped tests without an issue number (on the line or the line before). */
export function countTestPatterns(text) {
  const lines = text.split("\n");
  let waits = 0;
  let skips = 0;
  lines.forEach((line, i) => {
    if (WAIT.test(line)) waits += 1;
    if (SKIP.test(line) && !ISSUE.test(line) && !(i > 0 && ISSUE.test(lines[i - 1]))) skips += 1;
  });
  return { waits, skips };
}

export function testPatterns(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!/\.(rs|ts)$/.test(file)) continue;
    const text = read(root, file);
    if (!isTestFile(file, text)) continue;
    const { waits, skips } = countTestPatterns(text);
    if (waits > 0) map.set(`${file} waits`, waits);
    if (skips > 0) map.set(`${file} skips`, skips);
  }
  return map;
}

// A Rust test that makes a directory under `temp_dir()` and nothing ever removes it: every run leaves the
// directory behind, and `/tmp` (a tmpfs on many Linux systems) runs out of inodes and the desktop with it.
const TEMP_ROOT = /\benv::temp_dir\(\)/;
const TEMP_CREATES = /\bcreate_dir(_all)?\(|\bfs::write\(|\bFile::create\(|\bOpenOptions\b/;
const TEMP_GUARD = /\bTempDir\b|\bTestDir\b|\bServerDir\b|\btempdir\(|\btempfile::/;
const INTEGRATION_TEST = /(^|\/)tests\/.*\.rs$/;
// A path of the test's own under the temp directory (`/tmp` too): nothing removes it by itself.
const TEMP_OWN_PATH = /(\benv::temp_dir\(\)|"\/tmp"\))\s*\.join\(/;
const REMOVE = /\bremove_dir_all\(/g;
// `#[cfg(test)]` on anything but a `use` or a `mod x;`: those only declare, production code follows them.
const TEST_SECTION =
  /#\[cfg\(test\)\](?!\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?(?:use\b|mod\s+\w+\s*;))/;

/** The part of a Rust source file that is test code; a file without `#[cfg(test)]` is test code as a whole. */
function testSection(text) {
  if (!text.includes("#[cfg(test)]")) return text;
  const at = text.search(TEST_SECTION);
  return at === -1 ? "" : text.slice(at);
}

/**
 * Removals of a directory that come after the test made it. A removal right before a `create_dir` only
 * clears an earlier run's directory: with a process id in the name, every run then leaves a new one.
 */
function removalsAfterUse(text) {
  let n = 0;
  for (const m of text.matchAll(REMOVE)) {
    if (!/\bcreate_dir(_all)?\(/.test(text.slice(m.index, m.index + 200))) n += 1;
  }
  return n;
}

/**
 * True when a test names a path of its own under `temp_dir()` (a removal at its end does not run when an assertion
 * fails, and a server still running writes the directory back), or creates files under `temp_dir()` and nothing
 * removes them (a guard or a removal after use). An integration test (`file` under `tests/`) is test code as a
 * whole; elsewhere only its test section counts.
 */
export function leaksTempDirs(text, file = "") {
  // Production code may name `temp_dir()` and create files without leaking anything.
  if (!INTEGRATION_TEST.test(file)) text = testSection(text);
  return (
    TEMP_OWN_PATH.test(text) ||
    (TEMP_ROOT.test(text) &&
      TEMP_CREATES.test(text) &&
      !TEMP_GUARD.test(text) &&
      removalsAfterUse(text) === 0)
  );
}

export function tempDirLeaks(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!file.endsWith(".rs")) continue;
    const text = read(root, file);
    if (isTestFile(file, text) && leaksTempDirs(text, file)) map.set(file, 1);
  }
  return map;
}

/** Repository paths named in a Markdown text: backticked tokens and link targets that start in a top-level entry. */
export function pathsIn(text, tops) {
  const found = new Set();
  const add = (raw) => {
    let p = raw.trim().replace(/^\.\//, "");
    p = p.replace(/[#:?].*$/, "").replace(/[.,;]+$/, "");
    if (p === "" || /[\s<>{}*$~|()[\]"'=\\]/.test(p) || p.includes("::")) return;
    const top = p.split("/")[0];
    if (!p.includes("/") || !tops.has(top)) return;
    found.add(p);
  };
  for (const m of text.matchAll(/`([^`\n]+)`/g)) add(m[1]);
  for (const m of text.matchAll(/\]\(([^)\s]+)\)/g)) if (!/^[a-z]+:/.test(m[1])) add(m[1]);
  return found;
}

/**
 * Whether `p` is a tracked file or a directory holding one. Only tracked files count, so an ignored local
 * directory (`.claude/worktrees`, a build output) gives the same result on a developer machine as in CI.
 */
export function isTrackedPath(p, files) {
  const clean = path.posix.normalize(p).replace(/\/$/, "");
  const dir = `${clean}/`;
  return files.some((f) => f === clean || f.startsWith(dir));
}

export function docPaths(root, files = tracked(root)) {
  const tops = new Set(files.filter((f) => f.includes("/")).map((f) => f.split("/")[0]));
  const map = new Map();
  for (const file of files) {
    if (file !== "AGENTS.md" && !/^docs\/agents\/[^/]+\.md$/.test(file)) continue;
    const text = read(root, file);
    for (const p of pathsIn(text, tops)) {
      // A link target is relative to its file (`../adr/x.md` in docs/agents/).
      const relative = path.posix.join(path.posix.dirname(file), p);
      if (!isTrackedPath(p, files) && !isTrackedPath(relative, files)) map.set(`${file} ${p}`, 1);
    }
  }
  return map;
}

export function agentsMdSize(root) {
  // Characters (code points), not bytes: an arrow or a dash counts once.
  const size = [...read(root, "AGENTS.md")].length;
  const key = `AGENTS.md characters (limit ${AGENTS_MD_LIMIT})`;
  return new Map(size > AGENTS_MD_LIMIT ? [[key, size]] : []);
}

// Every exception in src-tauri/deny.toml (an advisory `ignore` entry or a `[[licenses.exceptions]]` entry) needs a
// `reason` and an `expires YYYY-MM-DD` in it, and the date must not be past. cargo-deny rejects unknown keys, so the
// date lives in the reason text.
export function denyExceptionProblems(text, today = new Date().toISOString().slice(0, 10)) {
  const map = new Map();
  const lines = text.split("\n");
  let inList = false;
  let inException = false;
  const check = (line, n) => {
    const reason = /reason\s*=\s*"([^"]*)"/.exec(line)?.[1] ?? "";
    const date = /expires (\d{4}-\d{2}-\d{2})/.exec(reason)?.[1];
    const key = `deny.toml line ${n}`;
    if (reason.trim() === "") map.set(`${key} has no reason`, 1);
    else if (!date) map.set(`${key} has no "expires YYYY-MM-DD" in its reason`, 1);
    else if (date < today) map.set(`${key} expired ${date}`, 1);
  };
  lines.forEach((raw, i) => {
    const line = raw.replace(/#.*$/, "").trim();
    if (/^ignore\s*=\s*\[/.test(line)) inList = !line.includes("]");
    else if (inList && line.startsWith("]")) inList = false;
    else if (inList && line !== "") check(line, i + 1);
    if (/^\[\[licenses\.exceptions\]\]/.test(line)) inException = true;
    else if (line.startsWith("[")) inException = false;
    else if (inException && /^(crate|name)\s*=/.test(line))
      check(lines.slice(i, i + 6).join(" "), i + 1);
  });
  return map;
}

export function denyExceptions(root) {
  const file = "src-tauri/deny.toml";
  return fs.existsSync(path.join(root, file)) ? denyExceptionProblems(read(root, file)) : new Map();
}

// Every command the app invokes needs an answer in the demo backend, or the e2e run fails with an
// `UnansweredCommandError` (#1670). Commands that are not string literals (a variable) are not seen.
const DEMO_FILE = "src/demo/poimen/demo.ts";
const APP_SOURCE = /^src\/app\/.*\.ts$/;

/** The command names `bridge.invoke("x"` and `invoke<T>("x"` call in a source text. */
export function invokedCommands(text) {
  const found = new Set();
  for (const m of text.matchAll(/\binvoke(?:<[^(]*?>)?\(\s*["'`]([a-z][a-z0-9_]*)["'`]/g))
    found.add(m[1]);
  return found;
}

/** The commands the demo source answers: the keys of its `fixed({...})` and `answer({...})` tables (4 spaces in). */
export function answeredCommands(text) {
  const found = new Set();
  for (const m of text.matchAll(/^ {4}([a-z][a-z0-9_]*):/gm)) found.add(m[1]);
  return found;
}

export function demoAnswers(root, files = tracked(root)) {
  if (!files.includes(DEMO_FILE)) return new Map();
  const answered = answeredCommands(read(root, DEMO_FILE));
  const map = new Map();
  for (const file of files) {
    if (!APP_SOURCE.test(file) || /\.spec\.ts$/.test(file)) continue;
    for (const command of invokedCommands(read(root, file))) {
      if (!answered.has(command)) map.set(command, 1);
    }
  }
  return map;
}

export const RATCHETS = [
  {
    name: "max-lines",
    measure: maxLines,
    fix: "split the file; do not raise the baseline",
  },
  {
    name: "test-patterns",
    measure: testPatterns,
    fix: "wait on a condition, not on time; give a skipped test an issue number (#123)",
  },
  {
    name: "test-temp-dirs",
    measure: tempDirLeaks,
    fix: "create the directory with tempfile::TempDir (ServerDir when a server runs in it) and keep the guard alive; it removes the directory on drop, also when the test panics (docs/agents/tests.md)",
  },
  {
    name: "doc-paths",
    measure: docPaths,
    fix: "correct the path in AGENTS.md or docs/agents/",
  },
  {
    name: "agents-md-size",
    measure: agentsMdSize,
    fixed: true,
    fix: "move text to docs/agents/<area>.md",
  },
  {
    name: "deny-exceptions",
    measure: denyExceptions,
    fixed: true,
    fix: 'give the exception in src-tauri/deny.toml a reason with "expires YYYY-MM-DD" in the future, or remove it',
  },
  {
    name: "demo-answers",
    measure: demoAnswers,
    fix: "answer it in src/demo/poimen/demo.ts",
  },
];
