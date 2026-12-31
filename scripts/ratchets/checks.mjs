// The rules of the ratchets: each measures the repository and returns a Map of key to count. A
// check-<name>-ratchet.mts script runs one.
import { execFileSync } from "node:child_process";
import fs from "node:fs";
import path from "node:path";

export const MAX_LINES = 800;
export const AGENTS_MD_LIMIT = 8000;
export const NESTED_AGENTS_MD_LIMIT = 2000;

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
    if (file !== "AGENTS.md") continue;
    const text = read(root, file);
    for (const p of pathsIn(text, tops)) {
      // A link target is relative to its file.
      const relative = path.posix.join(path.posix.dirname(file), p);
      if (!isTrackedPath(p, files) && !isTrackedPath(relative, files)) map.set(`${file} ${p}`, 1);
    }
  }
  return map;
}

// An AGENTS.md of a fixture, a template or a skill is data, not an instruction for this repository.
const AGENTS_MD = /(^|\/)AGENTS\.md$/;
const NOT_AN_INSTRUCTION = /(^|\/)(fixtures|templates|skills)\//;
// Folders of reference files for agents: sessions wrote them and seldom read them, so there are none.
const REFERENCE_DIRS = ["docs/agents", "docs/agents-md-refs"];

/** Every tracked AGENTS.md over its limit (the one at the root 8000 characters, a nested one 2000), and a folder of reference files. */
export function agentsMdSize(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!AGENTS_MD.test(file) || NOT_AN_INSTRUCTION.test(file)) continue;
    const limit = file === "AGENTS.md" ? AGENTS_MD_LIMIT : NESTED_AGENTS_MD_LIMIT;
    // Characters (code points), not bytes: an arrow or a dash counts once.
    const size = [...read(root, file)].length;
    if (size > limit) map.set(`${file} characters (limit ${limit})`, size);
  }
  for (const dir of REFERENCE_DIRS) {
    if (fs.existsSync(path.join(root, dir))) map.set(`${dir} exists`, 1);
  }
  return map;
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

// Only the TUI tests: a TUI that does not end must fail with its screen text instead of hanging CI. Joining a
// writer or server thread elsewhere is fine.
const CONSOLE_TEST = /^src-tauri\/crates\/poimen-console\/tests\/(?:it\/)?[^/]+\.rs$/;
const BARE_JOIN = /\.join\(\)/g;

export function tuiJoins(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!CONSOLE_TEST.test(file)) continue;
    const text = read(root, file);
    if (!text.includes("TestBackend")) continue;
    const n = [...text.matchAll(BARE_JOIN)].length;
    if (n > 0) map.set(file, n);
  }
  return map;
}

// A repository names programs in its configuration, and a sandboxed agent can write one: every git call of
// production code goes through `poimen_core::git_command`, which decides what git may read there.
const GIT_HOME = "src-tauri/crates/poimen-core/src/git_command.rs";
const GIT_CALL = /\bcommand\(\s*(?:OsStr::new\(\s*)?"git(?:\.exe)?"/g;
const RUST_TEST = /(?:^|\/)tests?\/|(?:_|\/)tests?(?:_[a-z_]+)?\.rs$/;

export function gitCalls(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!/^src-tauri\/(?:crates|src)\/.*\.rs$/.test(file) || file === GIT_HOME) continue;
    if (RUST_TEST.test(file)) continue;
    const text = read(root, file);
    const tests = text.search(TEST_SECTION);
    const n = [...(tests === -1 ? text : text.slice(0, tests)).matchAll(GIT_CALL)].length;
    if (n > 0) map.set(file, n);
  }
  return map;
}

// A test run inside a poimen terminal inherits `POIMEN_*` variables that point at the running server: every
// process a test starts gets its environment from `test_env::command`.
const TEST_ENV_HOME = "src-tauri/test-support/test_env.rs";
const DIRECT_SPAWN = /\b(?:Command::new|gui_path::command|CommandBuilder::new)\(/g;
const TEST_MODULE =
  /#\[cfg\((?:all\()?test\b[^\]]*\]\s*(?:#\[[^\]]*\]\s*)*(?:pub(?:\([^)]*\))?\s+)?mod\s+\w+\s*\{/;

export function testCommands(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!/^(?:mobile\/)?src-tauri\/.*\.rs$/.test(file) || file === TEST_ENV_HOME) continue;
    if (file.startsWith("src-tauri/vendor/")) continue;
    let text = read(root, file);
    if (!RUST_TEST.test(file) && !file.startsWith("src-tauri/test-support/")) {
      // An inline test module only: production code may follow a `#[cfg(test)]` helper.
      const tests = text.search(TEST_MODULE);
      if (tests === -1) continue;
      text = text.slice(tests);
    }
    const n = [...text.matchAll(DIRECT_SPAWN)].length;
    if (n > 0) map.set(file, n);
  }
  return map;
}

// What starts or stops the server of the machine: the app's real runner, the console's and the stdio bridge's
// start. A server of the test's own (`ServerDir`, `serve()`) is not one of them.
const SERVER_START = /\b(SystemRunner::new|spawn_server|ensure_for_console)\(/g;

/** Calls in test code that start or stop the real server; a `fn` of that name is not a call. */
export function countServerStarts(text, file = "") {
  if (!INTEGRATION_TEST.test(file)) text = testSection(text);
  return [...text.matchAll(SERVER_START)].filter((m) => !/\bfn\s+$/.test(text.slice(0, m.index)))
    .length;
}

export function testServerStarts(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!file.endsWith(".rs")) continue;
    const text = read(root, file);
    if (!isTestFile(file, text)) continue;
    const n = countServerStarts(text, file);
    if (n > 0) map.set(file, n);
  }
  return map;
}

// The server's `Config` in a test: `server_dir.rs` builds the usual one, so that a new field is added
// there and not in each test. A literal with a `..base` names only what differs.
const SERVER_CONFIG = /(?<!(?:->|\b(?:struct|impl|for))\s*)\b(?:Server)?Config\s*\{/g;
// What may hold a brace or `..` that is not code.
const RUST_LITERAL =
  /\/\/.*|\/\*[\s\S]*?\*\/|\br(#*)"[\s\S]*?"\1|"(?:\\[\s\S]|[^"\\])*"|'(?:\\.|[^'\\\n])'/g;

/**
 * The server `Config` literals of a test that name every field themselves: those with a `state_file` field and
 * without a `..base`, both at the top level of the literal.
 */
export function countHandWrittenConfigs(text) {
  const code = text.replace(RUST_LITERAL, '""');
  let n = 0;
  for (const m of code.matchAll(SERVER_CONFIG)) {
    let depth = 1;
    let fields = "";
    for (let i = m.index + m[0].length; i < code.length && depth > 0; i += 1) {
      if ("([{".includes(code[i])) depth += 1;
      else if (")]}".includes(code[i])) depth -= 1;
      else if (depth === 1) fields += code[i];
    }
    if (/\bstate_file\b/.test(fields) && !/(^|,)\s*\.\./.test(fields)) n += 1;
  }
  return n;
}

export function testServerConfigs(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    // The builder itself is in test-support.
    if (!file.endsWith(".rs") || file.startsWith("src-tauri/test-support/")) continue;
    let text = read(root, file);
    if (!INTEGRATION_TEST.test(file)) {
      // A `_tests.rs` module may hold only `#[tokio::test]`, which `isTestFile` does not see.
      if (!isTestFile(file, text) && !RUST_TEST.test(file)) continue;
      text = testSection(text);
    }
    const n = countHandWrittenConfigs(text);
    if (n > 0) map.set(file, n);
  }
  return map;
}

/** The index after the `)` that closes the `(` at `open`, skipping strings and comments; -1 without one. */
function closingParen(text, open) {
  let depth = 0;
  for (let i = open; i < text.length; i += 1) {
    const c = text[i];
    if (c === '"' || c === "'" || c === "`") {
      for (i += 1; i < text.length && text[i] !== c; i += 1) if (text[i] === "\\") i += 1;
    } else if (text.startsWith("//", i)) {
      const end = text.indexOf("\n", i);
      i = end < 0 ? text.length : end;
    } else if (c === "(") depth += 1;
    else if (c === ")") {
      depth -= 1;
      if (depth === 0) return i + 1;
    }
  }
  return -1;
}

/** Every `expect(value).matcher(...)` of a spec: the value and the matcher chain. */
function expectations(text) {
  const found = [];
  for (const m of text.matchAll(/\bexpect(?:\.soft)?\(/g)) {
    const open = m.index + m[0].length - 1;
    const end = closingParen(text, open);
    if (end < 0) continue;
    let at = end;
    for (;;) {
      const next = /^\s*\.\s*\w+/.exec(text.slice(at));
      if (!next) break;
      at += next[0].length;
      if (text[at] === "(") at = closingParen(text, at);
      if (at < 0) break;
    }
    found.push({
      value: text
        .slice(open + 1, end - 1)
        .replace(/,\s*$/, "")
        .trim(),
      chain: text.slice(end, at < 0 ? undefined : at),
    });
  }
  return found;
}

const CLASS_VALUE = /\bclassList\b|\.className\b|getAttribute\(\s*["'`]class["'`]\s*\)/;
const PRESENCE = /\.\s*(toBeNull|toBeTruthy|toBeFalsy|toBeDefined|toBeUndefined|toHaveLength)\s*\(/;
const QUERY =
  /(?:querySelector(?:All)?(?:<[^>()]*>)?|By\.css)\(\s*(["'`])((?:(?!\1)[^\\]|\\.)*)\1\s*\)/g;

/** True when `value` ends in a query by class selector (or its `.length`), not in something read from the element. */
function isClassQuery(value) {
  const rest = value
    .replace(/(\s*!==?\s*null|\s*\?\?\s*null|\??\.length|!)+$/, "")
    .replace(/\)+$/, ")");
  return [...rest.matchAll(QUERY)].some((m) => {
    const after = rest.slice(m.index + m[0].length);
    // A dot inside `[href="a.ts"]` is not a class.
    return /^\)?$/.test(after) && /\.[A-Za-z_-]/.test(m[2].replace(/\[[^\]]*\]/g, ""));
  });
}

/** Assertions on a CSS class: the class list itself, or the presence or number of elements with a class. */
export function countClassAssertions(text) {
  return expectations(text).filter(({ value, chain }) => {
    if (/\.\s*toHaveClass\s*\(/.test(chain) || CLASS_VALUE.test(value)) return true;
    const counted = /\.length$|!==?\s*null$/.test(value) || PRESENCE.test(chain);
    return counted && isClassQuery(value);
  }).length;
}

const SPEC = /^(src|e2e)\/.*\.spec\.ts$/;

export function cssClassAssertions(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!SPEC.test(file)) continue;
    const n = countClassAssertions(read(root, file));
    if (n > 0) map.set(file, n);
  }
  return map;
}

// README.md and AGENTS.md keep one sentence per line, so two changes to one paragraph do not conflict.
const NOTES = /^(README|AGENTS)\.md$/;
const ABBREVIATION = /\b(e\.g|i\.e|etc|vs|cf|incl|approx|resp|St|No)\./g;
// A sentence end followed by the start of the next one: a capital, a code span, a link, emphasis or `poimen`.
// An ellipsis ends a menu label, not a sentence.
const SENTENCE_BREAK = /(?<!\.\.)[.!?]["')*_]*\s+(?=["'*_]*([A-Z[]|poimen\b))/;

/** The line numbers (from 1) of lines with more than one sentence, outside code fences, tables and comments. */
export function multiSentenceLines(text) {
  const found = [];
  let fence = "";
  let comment = false;
  text.split("\n").forEach((raw, i) => {
    const mark = /^\s*(```+|~~~+)/.exec(raw)?.[1];
    if (fence) {
      if (mark?.startsWith(fence)) fence = "";
      return;
    }
    if (mark) {
      fence = mark;
      return;
    }
    let line = raw.replace(/`[^`]*`/g, "X").replace(/<!--.*?-->/g, "");
    if (comment) {
      if (!line.includes("-->")) return;
      line = line.slice(line.indexOf("-->") + 3);
      comment = false;
    }
    if (line.includes("<!--")) {
      comment = true;
      line = line.slice(0, line.indexOf("<!--"));
    }
    if (/^\s*\|/.test(line)) return;
    line = line
      .replace(/^[\s>]*(#+\s+)?([-*+]\s+|\d+\.\s+)?/, "")
      .replace(/\]\([^)]*\)/g, "]")
      .replace(ABBREVIATION, "$1");
    if (SENTENCE_BREAK.test(line)) found.push(i + 1);
  });
  return found;
}

export function sentenceLines(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!NOTES.test(file)) continue;
    const n = multiSentenceLines(read(root, file)).length;
    if (n > 0) map.set(file, n);
  }
  return map;
}

const APP_FILE = /^src\/app\/.*(?<!\.spec)\.(html|ts)$/;
const APP_TS = /^src\/app\/.*(?<!\.spec)\.ts$/;
const SIDEBAR_TEMPLATE = /^src\/app\/sidebar\/.*\.html$/;

/** A Map of the files that match `pattern` and have a count above zero. */
function countFiles(root, files, pattern, count) {
  const map = new Map();
  for (const file of files) {
    if (!pattern.test(file)) continue;
    const n = count(read(root, file));
    if (n > 0) map.set(file, n);
  }
  return map;
}

const matches = (text, pattern) => (text.match(pattern) ?? []).length;

/** `<button>` without hx-button or hx-list-row, also one built with createElement. */
export const countRawButtons = (text) =>
  (text.match(/<button\b[^>]*>/g) ?? []).filter((tag) => !/\bhx-(button|list-row)\b/.test(tag))
    .length + matches(text, /createElement\(["']button["']\)/g);

export function rawButtons(root, files = tracked(root)) {
  return countFiles(root, files, APP_TS, countRawButtons);
}

export function nativeSelects(root, files = tracked(root)) {
  return countFiles(root, files, APP_TS, (text) =>
    matches(text, /<select[\s>]|createElement\(["']select["']\)/g),
  );
}

/** `title=` as an attribute, not as an object key or a property (`title: "x"`, `.title`). */
export const countTitles = (text) =>
  matches(text, /(?<![\w.-])(?:\[title\]|\[attr\.title\]|title)=["{]/g);

export function titleAttributes(root, files = tracked(root)) {
  return countFiles(root, files, APP_FILE, countTitles);
}

export function handBuiltRows(root, files = tracked(root)) {
  return countFiles(root, files, SIDEBAR_TEMPLATE, (text) =>
    matches(text, /role="(treeitem|option)"/g),
  );
}

// A spec that mocks a Tauri module tests `TauriBridge` again; it provides `FakeTauriBridge` instead. Only the spec of
// the bridge itself has to mock them.
const BRIDGE_SPEC = "src/app/core/tauri.spec.ts";
const TAURI_MOCK = /\bvi\.(mock|doMock)\(\s*(import\(\s*)?["'`]@tauri-apps\//;

export function tauriModuleMocks(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!file.endsWith(".spec.ts") || file === BRIDGE_SPEC) continue;
    if (TAURI_MOCK.test(read(root, file))) map.set(file, 1);
  }
  return map;
}

const VENDORED = ["run-ratchets.mts", "baseline.mts"];
const VENDOR_END = "// end of vendor header\n";

/**
 * What differs between the vendored files in `dir` and those of the first directory of `installed` that exists,
 * one line per file. Empty when none exists.
 */
export function vendorDifferences(dir, installed) {
  const skill = installed.find((d) => fs.existsSync(d));
  if (!skill) return [];
  const found = [];
  for (const name of VENDORED) {
    const source = path.join(skill, name);
    if (!fs.existsSync(source)) {
      found.push(`${name}: not in the skill (${source})`);
      continue;
    }
    const text = read(dir, name);
    const at = text.indexOf(VENDOR_END);
    if (at < 0) {
      found.push(`${name}: no vendor header`);
      continue;
    }
    const ours = text.slice(at + VENDOR_END.length).split("\n");
    const theirs = fs.readFileSync(source, "utf8").split("\n");
    const length = Math.max(ours.length, theirs.length);
    for (let i = 0; i < length; i += 1) {
      if (ours[i] === theirs[i]) continue;
      found.push(
        `${name} differs from ${source} at its line ${i + 1}: vendored ${JSON.stringify(ours[i] ?? "")}, skill ${JSON.stringify(theirs[i] ?? "")}`,
      );
      break;
    }
  }
  return found;
}

// A script test that no workflow runs is never run: each one is run by a workflow, matched by the `include` of
// vitest.config.mts (`pnpm test`), or named here with the reason why neither shows it.
export const SCRIPT_TEST_EXCEPTIONS = {
  "scripts/srt/entry.test.mjs":
    "the rust-server job of ci.yml runs it from a copy ($entry/entry.test.mjs) beside the sandbox package",
};

const SCRIPT_TEST = /^scripts\/.*\.test\.(mjs|mts|sh)$/;
const WORKFLOW = /^\.github\/workflows\/[^/]+\.ya?ml$/;

/** The shell lines of every `run:` of a workflow, without comments, with continued lines joined. */
function runLines(text) {
  const found = [];
  const lines = text.split("\n");
  for (let i = 0; i < lines.length; i += 1) {
    const m = /^(\s*(?:-\s+)?)run:\s*(.*)$/.exec(lines[i]);
    if (!m) continue;
    const block = /^([|>])[-+0-9]*\s*(#.*)?$/.exec(m[2]);
    if (!block) {
      found.push(m[2]);
      continue;
    }
    const body = [];
    while (i + 1 < lines.length) {
      const next = lines[i + 1];
      if (next.trim() !== "" && next.search(/\S/) <= m[1].length) break;
      body.push(next.trim());
      i += 1;
    }
    // A folded block (`>`) is one command line.
    found.push(...(block[1] === ">" ? [body.join(" ")] : body));
  }
  return found
    .map((line) => line.replace(/(^|\s)#.*$/, ""))
    .join("\n")
    .replace(/\\\n/g, " ")
    .split("\n");
}

/** The script tests the commands of a workflow run: the arguments of `node`, `bash` or `sh`. */
export function testsRunBy(text) {
  const found = new Set();
  for (const command of runLines(text).flatMap((line) => line.split(/&&|\|\||[;()]/))) {
    // The alternatives of a value share no first character: overlapping ones backtrack exponentially.
    const m = /^\s*(?:\w+=(?:"[^"]*"|'[^']*'|[^\s"'])*\s+)*(?:node|bash|sh)\s+(.*)$/.exec(command);
    if (!m) continue;
    for (const word of m[1].split(/\s+/)) {
      const file = word.replace(/^["']|["']$/g, "").replace(/^\.\//, "");
      if (SCRIPT_TEST.test(file)) found.add(file);
    }
  }
  return found;
}

/** The patterns of the first `include` list of a Vitest config, read as text: this check runs without packages. */
export function vitestIncludes(text) {
  const list = /\binclude:\s*\[([^\]]*)\]/.exec(text.replace(/^\s*\/\/.*$/gm, ""))?.[1] ?? "";
  return [...list.matchAll(/(["'])(.*?)\1/g)].map((m) => m[2]);
}

/** A glob with `*` and `**` as a regular expression; any other glob syntax matches only itself. */
function globPattern(glob) {
  const source = glob.replace(/\*\*\/|\*\*|\*|[.+?^${}()|[\]\\]/g, (part) => {
    if (part === "**/") return "(?:.*/)?";
    if (part === "**") return ".*";
    return part === "*" ? "[^/]*" : `\\${part}`;
  });
  return new RegExp(`^${source}$`);
}

export function scriptTests(root, files = tracked(root), exceptions = SCRIPT_TEST_EXCEPTIONS) {
  const run = new Set(
    files.filter((f) => WORKFLOW.test(f)).flatMap((f) => [...testsRunBy(read(root, f))]),
  );
  const config = "vitest.config.mts";
  const included = files.includes(config)
    ? vitestIncludes(read(root, config)).map(globPattern)
    : [];
  const map = new Map();
  for (const file of files) {
    if (!SCRIPT_TEST.test(file) || run.has(file) || Object.hasOwn(exceptions, file)) continue;
    if (!included.some((re) => re.test(file))) map.set(`${file} is run by no workflow`, 1);
  }
  for (const [file, reason] of Object.entries(exceptions)) {
    if (!files.includes(file)) map.set(`exception ${file} names no file`, 1);
    else if (reason.trim() === "") map.set(`exception ${file} has no reason`, 1);
  }
  return map;
}

// The imports of the Angular app are read as text: the checks run without packages.
const APP_IMPORTER = /^src\/app\/.*\.ts$/;
const TEST_SUPPORT = /\.(spec|mock|fixtures)\.ts$/;
const STRING_OR_COMMENT =
  /("(?:\\.|[^"\\\n])*"|'(?:\\.|[^'\\\n])*')|(`(?:\\.|[^`\\])*`)|\/\/[^\n]*|\/\*[\s\S]*?\*\//g;
const STATIC_IMPORT =
  /^[ \t]*(?:import(?:\s*(?!\()([\w$*{}\s,]*?)\s*\bfrom)?|export\s*((?:type\s+)?(?:\*(?:\s*as\s+[\w$]+)?|\{[^}]*\}))\s*from)\s*["']([^"'\n]+)["']/gm;
const LAZY_IMPORT = /\bimport\(\s*["']([^"'\n]+)["']/g;

/** Whether an import or export clause brings in types only, so that nothing of it is left at run time. */
function isTypeOnly(clause) {
  if (/^type\b(?!\s*(,|$))/.test(clause)) return true;
  const named = /^\{([^}]*)\}$/.exec(clause)?.[1];
  const names = named?.split(",").flatMap((n) => n.trim() || []);
  return names !== undefined && names.length > 0 && names.every((n) => /^type\s+(?!as\b)/.test(n));
}

/**
 * The imports and re-exports of a TypeScript source: `from` as written, `typeOnly` for one that is
 * gone at run time, `lazy` for `import()`.
 */
export function importsOf(text) {
  // Comments and the content of template literals are no code.
  const code = text.replace(STRING_OR_COMMENT, (_, quoted, template) =>
    quoted !== undefined ? quoted : template !== undefined ? "``" : " ",
  );
  const found = [];
  for (const m of code.matchAll(STATIC_IMPORT))
    found.push({ from: m[3], typeOnly: isTypeOnly((m[1] ?? m[2] ?? "").trim()), lazy: false });
  for (const m of code.matchAll(LAZY_IMPORT))
    found.push({ from: m[1], typeOnly: false, lazy: true });
  return found;
}

/** The files of `src/app` with their imports of other files of `src/app`. */
function appImports(root, files) {
  const sources = new Set(files.filter((f) => APP_IMPORTER.test(f)));
  const graph = new Map();
  for (const file of sources) {
    const imports = importsOf(read(root, file)).flatMap((i) => {
      if (!i.from.startsWith(".")) return [];
      const base = path.posix.join(path.posix.dirname(file), i.from);
      const to = [`${base}.ts`, `${base}/index.ts`, base].find((f) => sources.has(f));
      return to ? [{ ...i, to }] : [];
    });
    graph.set(file, imports);
  }
  return graph;
}

/** The strongly connected components of more than one file, and files that import themselves (Tarjan). */
function circles(edges) {
  const index = new Map();
  const low = new Map();
  const stack = [];
  const onStack = new Set();
  const found = [];
  const visit = (v) => {
    index.set(v, index.size);
    low.set(v, index.get(v));
    stack.push(v);
    onStack.add(v);
    for (const w of edges.get(v)) {
      if (!index.has(w)) {
        visit(w);
        low.set(v, Math.min(low.get(v), low.get(w)));
      } else if (onStack.has(w)) low.set(v, Math.min(low.get(v), index.get(w)));
    }
    if (low.get(v) !== index.get(v)) return;
    const component = stack.splice(stack.indexOf(v));
    for (const f of component) onStack.delete(f);
    if (component.length > 1 || edges.get(v).includes(v)) found.push(component);
  };
  for (const v of edges.keys()) if (!index.has(v)) visit(v);
  return found;
}

/** The shortest way from `start` back to itself. */
function circleThrough(start, edges) {
  const queue = [[start]];
  const seen = new Set();
  for (const way of queue) {
    for (const next of edges.get(way.at(-1))) {
      if (next === start) return [...way, start];
      if (seen.has(next)) continue;
      seen.add(next);
      queue.push([...way, next]);
    }
  }
  return [start];
}

/**
 * Files of `src/app` that import values from each other in a circle: one entry per group of files that
 * reach each other, with a shortest circle of it. `import type` and `import()` load nothing at once.
 */
export function importCircles(root, files = tracked(root)) {
  const edges = new Map(
    [...appImports(root, files)].map(([file, imports]) => [
      file,
      imports.filter((i) => !i.typeOnly && !i.lazy).map((i) => i.to),
    ]),
  );
  return new Map(
    circles(edges).map((group) => {
      const first = [...group].sort()[0];
      return [circleThrough(first, edges).join(" -> "), group.length];
    }),
  );
}

const CORE = /^src\/app\/core\//;
// What `core` may import: itself and the two folders that hold no feature.
const BELOW_FEATURES = /^src\/app\/(core|ui|themes)\//;

/** Imports, types too, from `src/app/core` into a feature; specs, mocks and fixtures are not counted. */
export function coreImports(root, files = tracked(root)) {
  const map = new Map();
  for (const [file, imports] of appImports(root, files)) {
    if (!CORE.test(file) || TEST_SUPPORT.test(file)) continue;
    for (const { to } of imports) {
      if (BELOW_FEATURES.test(to)) continue;
      const key = `${file} ${to}`;
      map.set(key, (map.get(key) ?? 0) + 1);
    }
  }
  return map;
}

// The home directory is read once at the start and passed on: a function that asks the system for it
// itself can only be tested with the real home directory of the user.
const HOME_DIR_CALL = /(?<!\bfn\s+)\bhome_dir\(\)/g;

export function homeDirCalls(root, files = tracked(root)) {
  const map = new Map();
  for (const file of files) {
    if (!/^src-tauri\/src\/.*\.rs$/.test(file)) continue;
    const code = read(root, file).replace(/^\s*\/\/.*$/gm, "");
    const n = [...code.matchAll(HOME_DIR_CALL)].length;
    if (n > 0) map.set(file, n);
  }
  return map;
}
