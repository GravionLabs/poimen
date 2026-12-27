// The state behind the Changes tab of the demo (#2682): what is staged, committed and pushed, per
// directory. It starts from `CHANGES` and `REPOS`; the base scope keeps listing every file, as a
// commit stays part of the diff against the base.
import { CHANGES, REPOS } from "./data";

interface Directory {
  uncommitted: (typeof CHANGES.files)[number][];
  /** The commits since the last push. */
  unpushed: number;
  committedFiles: number;
  /** `origin/<branch>` exists, as the app's `PullState.pushed`: a later commit keeps it. */
  pushed: boolean;
}

export class DemoChanges {
  private readonly dirs = new Map<string, Directory>();

  private directory(dir: string): Directory {
    let found = this.dirs.get(dir);
    if (!found) {
      found = {
        uncommitted: structuredClone(CHANGES.files),
        unpushed: 0,
        committedFiles: 0,
        pushed: false,
      };
      this.dirs.set(dir, found);
    }
    return found;
  }

  list(dir: string, scope: string) {
    const files = scope === "uncommitted" ? this.directory(dir).uncommitted : CHANGES.files;
    return structuredClone({ ...CHANGES, scope, files });
  }

  stage(dir: string, paths: readonly string[], staged: boolean): null {
    for (const file of this.directory(dir).uncommitted) {
      if (paths.includes(String(file.path))) file.staged = staged;
    }
    return null;
  }

  /** Removes the staged files; refused as git does without a message or a staged file. */
  commit(dir: string, message: string): string {
    const state = this.directory(dir);
    const staged = state.uncommitted.filter((f) => f.staged);
    if (!message.trim()) throw "Aborting commit due to empty commit message.";
    if (staged.length === 0) throw "no changes added to commit";
    state.uncommitted = state.uncommitted.filter((f) => !f.staged);
    state.unpushed++;
    state.committedFiles += staged.length;
    const subject = message.split("\n")[0];
    const files = `${staged.length} file${staged.length === 1 ? "" : "s"} changed`;
    return `[${REPOS[dir]?.branch ?? "HEAD"} 5d6e7f8] ${subject}\n ${files}`;
  }

  push(dir: string): string {
    const state = this.directory(dir);
    state.pushed = true;
    state.unpushed = 0;
    const branch = REPOS[dir]?.branch ?? "HEAD";
    return `To github.com:acme/${dir.split("/").pop()}.git\n   ${branch} -> ${branch}`;
  }

  pushed(dir: string): boolean {
    return this.dirs.get(dir)?.pushed ?? false;
  }

  /** The `repo_info` numbers of `dir` after the commits and pushes. */
  counts(dir: string): { dirty?: number; ahead?: number } {
    const repo = REPOS[dir];
    const state = this.dirs.get(dir);
    if (!repo || !state) return { dirty: repo?.dirty, ahead: repo?.ahead };
    return {
      dirty: Math.max(0, (repo.dirty ?? 0) - state.committedFiles),
      ahead: (state.pushed ? 0 : (repo.ahead ?? 0)) + state.unpushed,
    };
  }
}
