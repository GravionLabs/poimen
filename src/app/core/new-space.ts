import { Injectable, inject, signal } from "@angular/core";
import { spaceDirOf } from "../sidebar/card-menu";
import { splitId, type SpaceNode } from "./snapshot";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { TaskStarter } from "./task-start";

/** Why a space of a machine offers no new space: both entries show it as their tooltip. */
export const NEW_SPACE_REMOTE_REASON =
  "New spaces can only be created from a space on this computer.";

/** Why "New space…" and "New worktree space…" are disabled for the space `id`; `null`: offered. */
export function newSpaceUnavailable(id: string): string | null {
  return splitId(id).machine !== undefined ? NEW_SPACE_REMOTE_REASON : null;
}

/** The repository of a space and the branch checked out there. */
export interface SpaceRepo {
  dir: string;
  branch: string;
}

/**
 * The repository of the space `id`: its own directory when that is on a branch, else the first
 * pane directory that is; `undefined` for a space outside a repository.
 */
export function spaceRepo(spaces: readonly SpaceNode[], id: string): SpaceRepo | undefined {
  const node = spaces.find((n) => n.workspace.space_id === id);
  const own = node?.repo?.branch;
  if (own && node.workspace.cwd) return { dir: node.workspace.cwd, branch: own };
  const row = node?.rows.find((r) => r.dir !== undefined && r.branch !== undefined);
  return row ? { dir: row.dir!, branch: row.branch! } : undefined;
}

/**
 * "New space…" and "New worktree space…" of the space menu and the palette: the first opens the
 * space dialog on the space's directory, the second asks for a branch and a base and creates the
 * worktree and its space through {@link TaskStarter}.
 */
@Injectable({ providedIn: "root" })
export class NewSpaces {
  private readonly spaces = inject(SpaceActions);
  private readonly store = inject(SpacesStore);
  private readonly tasks = inject(TaskStarter);

  private readonly _worktree = signal<SpaceRepo | null>(null);
  /** The repository and default base of the open "New worktree space" dialog; `null`: closed. */
  readonly worktree = this._worktree.asReadonly();
  private readonly _error = signal<string | null>(null);
  /** Why the last attempt of the dialog failed. */
  readonly error = this._error.asReadonly();
  private readonly _busy = signal(false);
  readonly busy = this._busy.asReadonly();

  /** Opens the space dialog, prefilled with the directory of `spaceId` (empty without one). */
  askSpace(spaceId: string | null): void {
    if (spaceId && this.refused("New space", spaceId)) return;
    const nodes = this.store.spaces();
    const own = nodes.find((n) => n.workspace.space_id === spaceId)?.workspace.cwd;
    this.spaces.ask(own || (spaceId ? spaceDirOf(nodes, spaceId) : undefined));
  }

  /** Asks for the branch of a new worktree space of the repository of `spaceId`. */
  askWorktree(spaceId: string | null): void {
    if (spaceId && this.refused("New worktree space", spaceId)) return;
    const repo = spaceId ? spaceRepo(this.store.spaces(), spaceId) : undefined;
    if (!repo) {
      this.spaces.fail("New worktree space: the active space is not in a repository");
      return;
    }
    this._error.set(null);
    this._worktree.set(repo);
  }

  /** Creates the worktree of `branch` from `base` and its space; a failure keeps the dialog. */
  async createWorktree(branch: string, base: string): Promise<void> {
    const open = this._worktree();
    if (!open || this._busy() || !branch.trim()) return;
    this._busy.set(true);
    this._error.set(null);
    try {
      const failure = await this.tasks.fromBranch(open.dir, branch.trim(), base.trim());
      // A dialog cancelled or reopened meanwhile is not the one this answer belongs to.
      if (this._worktree() !== open) {
        if (failure) this.spaces.fail(failure);
      } else if (failure) this._error.set(failure);
      else this._worktree.set(null);
    } finally {
      this._busy.set(false);
    }
  }

  cancel(): void {
    this._worktree.set(null);
    this._error.set(null);
  }

  private refused(what: string, spaceId: string): boolean {
    const reason = newSpaceUnavailable(spaceId);
    if (reason) this.spaces.fail(`${what}: ${reason}`);
    return reason !== null;
  }
}
