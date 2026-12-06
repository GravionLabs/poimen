import { Injectable, inject, signal } from "@angular/core";
import { TauriBridge } from "./tauri";

/** `agents.worktreeStarts` and `agents.worktreeStartLimit` of this computer (ADR 0026). */
export interface WorktreeRule {
  /** `unset`: the first worktree start of an agent asks. */
  mode: "unset" | "allow" | "ask";
  limit: number;
  /** `agents.crossSpaceStarts` is `allow` (ADR 0034). */
  crossSpace: boolean;
}

export const DEFAULT_WORKTREE_RULE: WorktreeRule = {
  mode: "unset",
  limit: 4,
  crossSpace: false,
};

/** The command's answer; anything else is the unchosen default. */
export function parseWorktreeRule(raw: unknown): WorktreeRule {
  const r = raw as (Partial<WorktreeRule> & { cross_space?: unknown }) | null | undefined;
  const mode = r?.mode === "allow" || r?.mode === "ask" ? r.mode : "unset";
  const limit = Number.isInteger(r?.limit) && r!.limit! >= 1 ? r!.limit! : 4;
  return { mode, limit, crossSpace: r?.cross_space === true };
}

/** Reads and writes the setting of the worktree start rule; config.json holds it. */
@Injectable({ providedIn: "root" })
export class WorktreeRuleSetting {
  private readonly bridge = inject(TauriBridge);

  private readonly _rule = signal<WorktreeRule>(DEFAULT_WORKTREE_RULE);
  readonly rule = this._rule.asReadonly();
  /** Why the last write failed. */
  readonly error = signal<string | null>(null);

  async load(): Promise<void> {
    try {
      this._rule.set(parseWorktreeRule(await this.bridge.invoke("get_worktree_rule")));
    } catch {
      this._rule.set(DEFAULT_WORKTREE_RULE);
    }
  }

  setAllowed(allow: boolean): Promise<boolean> {
    return this.write({ allow });
  }

  setCrossSpace(on: boolean): Promise<boolean> {
    return this.write({ crossSpace: on });
  }

  /** A whole number of at least 1; anything else is refused and not written. */
  async setLimit(limit: number): Promise<boolean> {
    if (!Number.isInteger(limit) || limit < 1) {
      this.error.set("The limit must be a whole number of at least 1.");
      return false;
    }
    return this.write({ limit });
  }

  private async write(change: {
    allow?: boolean;
    limit?: number;
    crossSpace?: boolean;
  }): Promise<boolean> {
    this.error.set(null);
    try {
      this._rule.set(parseWorktreeRule(await this.bridge.invoke("set_worktree_rule", change)));
      return true;
    } catch (e) {
      this.error.set(typeof e === "string" ? e : String(e));
      return false;
    }
  }
}
