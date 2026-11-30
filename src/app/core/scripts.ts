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
  /** One text per trigger, `schedule <cron> (<time zone>)`. */
  triggers: readonly string[];
  /** The runner library's reasons (`key: reason`); empty for a valid script. */
  errors: readonly string[];
  /** Why a user script does not count. */
  hidden: string | null;
  /** Project scripts only. */
  trust: "trusted" | "untrusted" | "changed" | null;
}

/** The directory a script lives in. */
export type ScriptPlace = "project" | "user";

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
  label: string;
  dir: string | undefined;
  /** The space lives on another machine (#280). */
  remote: boolean;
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
      label: space.label,
      dir: space.cwd || (pane && paneDir(pane)),
      remote: space.machine !== undefined,
    };
  }
  return null;
}
