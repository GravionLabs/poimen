import { Injectable, inject } from "@angular/core";
import type { RepoInfo } from "../core/snapshot";
import { TauriBridge } from "../core/tauri";
import type { PullState } from "./pull-request";

/** How long the panel and the file tree keep a branch's base: they read far more often. */
export const PR_BASE_TTL_MS = 30_000;

/** The argument of `changes_list` and `changes_file` for a pull request's base. */
export function baseArgs(prBase: string | null): { prBase?: string } {
  return prBase ? { prBase } : {};
}

/**
 * The base of the branch's open pull request, for the Changes tab, the space panel and the file
 * tree. The tab reads the state fresh (`read`); the others take what is known of the directory's
 * branch for `PR_BASE_TTL_MS` (`of`), so they do not ask GitHub at every file change.
 */
@Injectable({ providedIn: "root" })
export class PrBases {
  private readonly bridge = inject(TauriBridge);
  private readonly known = new Map<string, { at: number; base: Promise<string | null> }>();

  /** `changes_pr_state` of `dir`; its base is what `of` answers next. */
  async read(dir: string): Promise<PullState> {
    const state = await this.bridge.invoke<PullState>("changes_pr_state", {
      dir,
    });
    if (state.branch) this.keep(dir, state.branch, Promise.resolve(state.prBase ?? null));
    return state;
  }

  /** `null` without a branch, without a pull request and when the lookup fails. */
  async of(dir: string): Promise<string | null> {
    let branch: string | undefined;
    try {
      const repos = await this.bridge.invoke<Record<string, RepoInfo> | undefined>("repo_info", {
        dirs: [dir],
      });
      branch = repos?.[dir]?.branch ?? undefined;
    } catch {
      return null;
    }
    if (!branch) return null;
    const known = this.known.get(`${dir}\n${branch}`);
    if (known && Date.now() - known.at < PR_BASE_TTL_MS) return known.base;
    const base = this.bridge.invoke<PullState>("changes_pr_state", { dir }).then(
      (state) => state?.prBase ?? null,
      () => null,
    );
    this.keep(dir, branch, base);
    return base;
  }

  private keep(dir: string, branch: string, base: Promise<string | null>): void {
    this.known.set(`${dir}\n${branch}`, { at: Date.now(), base });
  }
}
