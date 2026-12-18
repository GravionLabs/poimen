import { paneDir, type Space, type Terminal } from "./snapshot";
import { spaceOfTab, tabPaneId } from "./editor-tabs";

/** The answer of the `scripts_list` command (`src-tauri/src/scripts.rs`). */
export interface ScriptList {
  /** `.agents/scripts` of the space's repository; `null` without a directory. */
  projectDir: string | null;
  projectDirExists: boolean;
  userDir: string | null;
  project: readonly ScriptRow[];
  user: readonly ScriptRow[];
  /** Directories that could not be read. */
  errors: readonly string[];
}

/** One script file of the list (ADR 0019). */
export interface ScriptRow {
  path: string;
  fileName: string;
  name: string;
  description: string | null;
  harness: string | null;
  /** One text per trigger: `schedule <cron> (<time zone>)`, or `github <words>` (#1842). */
  triggers: readonly string[];
  /** The runner library's reasons (`key: reason`); empty for a valid script. */
  errors: readonly string[];
  /** Why a user script does not count. */
  hidden: string | null;
  /** Project scripts only. */
  trust: "trusted" | "untrusted" | "changed" | null;
  /**
   * Trusted with `triggers`, but without the schedule consent (#1357): it runs by hand, its
   * schedule waits for the consent.
   */
  needsScheduleConsent: boolean;
  /** A script of a machine with a GitHub trigger: why that trigger is not registered (#1842). */
  githubReason?: string;
  /** The tools of the script a triggered run does not get (#1358). */
  droppedTools: readonly string[];
  /** The declared inputs; a run asks for them first. */
  inputs: readonly ScriptInput[];
  /** The prompt uses `{file}`. */
  usesFile: boolean;
  /** The prompt uses `{selection}`. */
  usesSelection: boolean;
  /** A gh-aw workflow of `.github/workflows/` (ADR 0038): runs with the place `workflows`, not edited here. */
  ghAw?: boolean;
  /** A gh-aw workflow with its compiled lock file, which GitHub Actions runs. */
  compiled?: boolean;
  /** A gh-aw workflow with a schedule: the sandbox profile recorded for its triggered runs. */
  sandbox?: string;
  /** What a local run of the workflow does not do: the library's warnings, then poimen's own. */
  notices?: readonly string[];
  /** The prompt reads `${{ github.* }}`: a run needs an issue or pull request. */
  needsEvent?: boolean;
  /** Why the workflow does not run on an issue; absent when it can. */
  issueRefusal?: string;
  /** Why the workflow does not run on a pull request; absent when it can. */
  pullRefusal?: string;
}

/** The issue or pull request a gh-aw workflow runs on; `scripts_run` reads its text itself. */
export interface ScriptItem {
  kind: "issue" | "pr";
  /** `owner/name`. */
  repo: string;
  number: number;
}

/** One declared input of a script (#1094). */
export interface ScriptInput {
  name: string;
  description: string | null;
  default: string | null;
  required: boolean;
}

/** What the active file preview gives a run: `{file}` and `{selection}` (#1094). */
export interface RunContext {
  file: string | null;
  selection: string | null;
}

/** One trigger of a script as the trust dialog shows it (`src-tauri/src/scripts_schedule.rs`). */
export interface TriggerAsk {
  cron: string;
  timezone: string;
  /** A GitHub trigger in words (#1842); `cron` and `timezone` are then empty. */
  github: string | null;
  /** The next due time; `null` when the trigger cannot be read or never matches. */
  nextMs: number | null;
  /** Why the trigger cannot be read, or why a GitHub trigger never starts a run. */
  error: string | null;
}

/** The schedule of a script with `triggers`, for the schedule consent (#1357, ADR 0020). */
export interface ScheduleAsk {
  triggers: readonly TriggerAsk[];
  /** The tool entries a triggered run keeps. */
  tools: readonly string[];
  /** The tool entries a triggered run drops. */
  dropped: readonly string[];
  /** Why the runner refuses a triggered run of the script's harness. */
  refused: string | null;
  /** A gh-aw workflow with `safe-outputs`: a scheduled run collects them for review. */
  safeOutputs: boolean;
}

/** What the trust dialog of a script shows: one read of the file, whose hash a yes stores. */
export interface ScriptAsk {
  name: string;
  path: string;
  text: string;
  hash: string;
  /** Trusted before, and the file changed. */
  changed: boolean;
  /** This content is trusted for manual runs; only the schedule consent is asked. */
  trusted: boolean;
  /** `null` for a script without `triggers`. */
  schedule: ScheduleAsk | null;
}

/** The answer of `scripts_run` (`src-tauri/src/scripts_run.rs`). */
export type ScriptRunOutcome =
  | { status: "started"; terminalId: string; name: string; scheduleError?: string; run?: string }
  | ({ status: "ask" } & ScriptAsk);

/** The answer of `scripts_trust` (`src-tauri/src/scripts_schedule.rs`). */
export type ScriptTrustOutcome =
  | { status: "trusted"; scheduleError?: string }
  | ({ status: "ask" } & ScriptAsk);

/** The answer of the trust dialog of a script. */
export type TrustAnswer = "cancel" | "manual" | "schedule";

/** Why a gh-aw workflow that reads `${{ github.* }}` does not run from the Scripts tab (ADR 0038). */
export const NEEDS_EVENT = "runs only on an issue or pull request";

/** Why a script that uses `{selection}` does not run in a space of a machine (#1097). */
export const REMOTE_SELECTION = "a selection cannot be passed to a remote run yet";

/**
 * Why `row` cannot run with `context` (shown as the tooltip of its disabled entry); `null` when it
 * can. A script that does not use `{file}` or `{selection}` needs neither. In a space of a machine
 * (`remote`) a script that uses `{selection}` does not run.
 */
export function runBlock(row: ScriptRow, context: RunContext, remote = false): string | null {
  if (row.errors.length > 0) return "the script is invalid";
  if (row.needsEvent) return NEEDS_EVENT;
  if (remote && row.usesSelection) return REMOTE_SELECTION;
  if (row.usesFile && !context.file) return "needs an open file";
  if (row.usesSelection && !context.selection) return "needs a selection";
  return null;
}

/** How a run ended, from the exit code of its pane (ADR 0019 exit codes); `null`: a signal. */
export function runEnd(code: number | null | undefined): { ok: boolean; text: string } {
  switch (code) {
    case 0:
      return { ok: true, text: "finished" };
    case 2:
      return { ok: false, text: "was refused: invalid script or arguments" };
    case 3:
      return { ok: false, text: "failed: the agent could not be started" };
    case 4:
      return { ok: false, text: "failed" };
    case 5:
      return { ok: false, text: "timed out" };
    case 6:
      return { ok: false, text: "was refused" };
    case 130:
    case 143:
      return { ok: true, text: "was cancelled" };
    case null:
    case undefined:
      return { ok: true, text: "ended by a signal" };
    default:
      return { ok: false, text: `ended with exit code ${code}` };
  }
}

/** The value a field starts with: the default of the input, else empty. */
export function inputStart(input: ScriptInput): string {
  return input.default ?? "";
}

/** The inputs that need a value: required, without a default and still empty. */
export function missingInputs(
  inputs: readonly ScriptInput[],
  values: Readonly<Record<string, string>>,
): string[] {
  return inputs
    .filter((i) => i.required && i.default === null && !(values[i.name] ?? "").trim())
    .map((i) => i.name);
}

/** The directory a script lives in; `workflows` is `.github/workflows/` (gh-aw, ADR 0038). */
export type ScriptPlace = "project" | "user" | "workflows";

/** The answer of `scripts_read` (`src-tauri/src/scripts_edit.rs`); no text: no such file. */
export interface ScriptFile {
  path: string;
  text: string | null;
}

/** One problem of a script file, `key` as the runner library names it (`output.path`, `body`). */
export interface FieldError {
  key: string;
  reason: string;
}

/** The answer of `scripts_save`; only `saved` wrote the file. */
export type ScriptSaved =
  | { status: "saved" }
  | { status: "invalid"; errors: readonly FieldError[] }
  | { status: "changed"; disk: string | null };

/** The answer of `scripts_create` and `scripts_duplicate`. */
export type ScriptCreated =
  | { status: "created"; file: string; path: string }
  | { status: "refused"; reason: string };

/** Payload of the `scripts` event: the watch of this space directory saw a change. */
export interface ScriptsChanged {
  dir: string | null;
}

/** The space whose scripts are listed, with its directory (`undefined` when unknown). */
export interface ScriptSpace {
  spaceId: string;
  label: string;
  dir: string | undefined;
  /** The space lives on another machine (#280). */
  remote: boolean;
  /** The name of that machine; `null` for a space on this one. */
  machine: string | null;
}

/** The Tauri command and arguments that list the scripts of `space` (#1097 for a machine's). */
export function scriptsListCall(space: ScriptSpace | null): {
  command: string;
  args: Record<string, unknown>;
} {
  const dir = space?.dir ?? null;
  return space?.machine && dir
    ? { command: "scripts_remote_list", args: { machine: space.machine, dir } }
    : { command: "scripts_list", args: { dir: space?.remote ? null : dir } };
}

/** The root of a `scripts.changed` event of a machine (`machine:event`), else `null`. */
export function scriptsChangedRoot(event: { kind: string; data: unknown }): string | null {
  if (event.kind !== "scripts.changed") return null;
  const root = (event.data as { root?: unknown } | null)?.root;
  return typeof root === "string" ? root : null;
}

/**
 * The focused space: that of the first of `tabs` (editor tab ids, the most relevant first) that
 * belongs to a space which is still there. Its directory is the space's own, else that of one of
 * its terminals.
 */
export function focusedScriptSpace(
  tabs: readonly (string | null)[],
  spaces: readonly Space[],
  terminals: ReadonlyMap<string, Terminal>,
): ScriptSpace | null {
  for (const tab of tabs) {
    if (tab === null) continue;
    const paneId = tabPaneId(tab);
    const spaceId = paneId === null ? spaceOfTab(tab) : terminals.get(paneId)?.space_id;
    const space = spaces.find((s) => s.space_id === spaceId);
    if (!space) continue;
    const pane =
      (paneId === null ? undefined : terminals.get(paneId)) ??
      [...terminals.values()].find((t) => t.space_id === space.space_id);
    return {
      spaceId: space.space_id,
      label: space.label,
      dir: space.cwd || (pane && paneDir(pane)),
      remote: space.machine !== undefined,
      machine: space.machine ?? null,
    };
  }
  return null;
}
