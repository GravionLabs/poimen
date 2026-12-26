import { Injectable, computed, inject, signal } from "@angular/core";
import { SpaceActions } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import { GithubFilter } from "./github-filter";
import { pullGroups } from "./pull-groups";
import {
  GithubPulls,
  REFRESH_MIN_MS,
  filterPulls,
  isPullUrl,
  type Pull,
  type WorktreeInfo,
} from "./pulls";
import { queuedRead } from "./queued-read";

/** A failed `az` read (`AzError` of `azure_devops.rs`). */
export interface AzError {
  kind: "az-missing" | "extension-missing" | "not-logged-in" | "offline" | "not-found" | "other";
}

/** The neutral row (`AzurePull` of `azure_pull_list.rs`): no change counts. */
export type AzurePull = Pick<
  Pull,
  | "number"
  | "title"
  | "url"
  | "author"
  | "isDraft"
  | "createdAt"
  | "headRef"
  | "baseRef"
  | "reviewDecision"
  | "reviewRequests"
  | "checks"
  | "isCrossRepository"
> & { authorLogin: string | null; conflicting: boolean };

/** One repository (`organization/project/name`): its pull requests, or why they are missing. */
export type AzureRepoPulls = { root: string; repo: string } & (
  | { status: "ok"; pulls: AzurePull[] }
  | { status: "error"; error: AzError; message: string }
);

export interface AzurePullsResult {
  /** The user of `az account show`. */
  viewer: string | null;
  repos: AzureRepoPulls[];
}

export interface AzurePullRow extends AzurePull {
  repo: string;
  root: string;
  key: string;
}

/** These come from the setup of `az`, not from one repository. */
const SETUP_ERRORS: ReadonlySet<AzError["kind"]> = new Set([
  "az-missing",
  "extension-missing",
  "not-logged-in",
]);

/** The error messages to show: a setup problem once, any other one per repository. */
export function azureErrors(
  repos: readonly ({ repo: string } & (
    | { status: "ok" | "no-iteration" }
    | { status: "error"; error: AzError; message: string }
  ))[],
): string[] {
  const messages = repos.flatMap((r) =>
    r.status !== "error"
      ? []
      : [SETUP_ERRORS.has(r.error.kind) ? r.message : `${r.repo}: ${r.message}`],
  );
  return [...new Set(messages)];
}

/**
 * The active pull requests of the known Azure DevOps repositories (`azure_pulls`, #1718), read
 * beside the GitHub ones so neither waits for the other. Nothing is changed on Azure DevOps (a
 * check out is local); the filters are those of the GitHub list.
 */
@Injectable({ providedIn: "root" })
export class AzurePulls {
  private readonly bridge = inject(TauriBridge);
  private readonly github = inject(GithubPulls);
  private readonly filter = inject(GithubFilter);
  private readonly ui = inject(UiState);
  private readonly spaces = inject(SpaceActions);

  private readonly _result = signal<AzurePullsResult | null>(null);
  private readonly _loading = signal(false);
  private readonly _failed = signal(false);
  private readonly _worktrees = signal<ReadonlyMap<string, readonly WorktreeInfo[]>>(new Map());
  private last = 0;

  readonly loading = this._loading.asReadonly();
  /** The first read runs: there is nothing to show yet. */
  readonly pending = computed(() => this._loading() && this._result() === null);
  /** The command itself failed; per-repository errors are in `errors`. */
  readonly failed = this._failed.asReadonly();

  readonly repos = computed(() => this._result()?.repos ?? []);
  readonly repoNames = computed(() => this.repos().map((r) => r.repo));
  readonly errors = computed(() => azureErrors(this.repos()));

  private readonly rows = computed<AzurePullRow[]>(() =>
    this.repos().flatMap((r) =>
      r.status === "ok"
        ? r.pulls.map((p) => ({ ...p, repo: r.repo, root: r.root, key: `${r.repo}#${p.number}` }))
        : [],
    ),
  );
  readonly visible = computed(() =>
    filterPulls(this.rows(), {
      scope: this.github.scope(),
      viewer: this._result()?.viewer ?? null,
      repo: this.filter.repo(),
      text: this.github.text(),
    }),
  );
  readonly groups = computed(() =>
    pullGroups(
      this.visible(),
      this.repos(),
      this.ui.githubShowEmpty(),
      this.filter.repo(),
      this.ui.collapsedRepos(),
    ),
  );
  /** The known repositories are Azure DevOps only: the tab is named after them. */
  readonly only = computed(() => {
    const github = this.github.result();
    return github !== null && !github.repos?.length && this.repos().length > 0;
  });

  /** As `GithubPulls.load`: one read at a time, and unless `force` not within 30 s. */
  async load(force = true): Promise<void> {
    if (!force && Date.now() - this.last < REFRESH_MIN_MS) return;
    await this.queued();
  }

  private readonly queued = queuedRead(this._loading, () => this.read());

  private async read(): Promise<void> {
    this.last = Date.now();
    try {
      this._result.set(
        await this.bridge.invoke<AzurePullsResult>("azure_pulls", { dirs: this.github.dirs() }),
      );
      this._failed.set(false);
      await this.loadWorktrees();
    } catch (err) {
      console.error("azure_pulls failed", err);
      this._failed.set(true);
    }
  }

  /** The worktree that has the source branch of `row` checked out; none for a fork. */
  worktreeFor(row: AzurePullRow): WorktreeInfo | null {
    if (row.isCrossRepository) return null;
    const worktrees = this._worktrees().get(row.root) ?? [];
    return worktrees.find((w) => w.branch === row.headRef) ?? null;
  }

  /** Reads the worktrees of the readable repositories; a failure only leaves them blank. */
  private async loadWorktrees(): Promise<void> {
    const found = new Map<string, readonly WorktreeInfo[]>();
    await Promise.all(
      this.repos().map(async (r) => {
        if (r.status !== "ok") return;
        try {
          found.set(
            r.root,
            await this.bridge.invoke<WorktreeInfo[]>("worktree_branches", { dir: r.root }),
          );
        } catch {
          // No worktree marks for this repository.
        }
      }),
    );
    this._worktrees.set(found);
  }

  /** Focuses or creates the space of the worktree that has the source branch of `row`. */
  async openSpace(row: AzurePullRow): Promise<void> {
    const wt = this.worktreeFor(row);
    if (wt) await this.spaces.create(wt.path, `#${row.number}`);
  }

  /** Creates or reuses the worktree of the source branch of `row`, then its space. */
  async checkout(row: AzurePullRow): Promise<void> {
    try {
      const wt = await this.bridge.invoke<{ path: string }>("pr_worktree", {
        repoDir: row.root,
        nr: row.number,
        headRef: row.headRef,
      });
      await this.spaces.create(wt.path, `#${row.number}`);
    } catch (err) {
      this.spaces.fail(`Pull request #${row.number}: ${String(err)}`);
    }
    await this.loadWorktrees();
  }

  toggleRepo(repo: string, collapsed: boolean): void {
    if (this.filter.repo() === null) this.ui.setRepoCollapsed(repo, collapsed);
  }

  /** Opens a pull request in the browser; other links are ignored. */
  async openUrl(url: string): Promise<void> {
    if (isPullUrl(url)) await this.bridge.openUrl(url);
  }
}
