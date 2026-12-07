import { Injectable, computed, inject, signal } from "@angular/core";
import { SpacesStore } from "../core/spaces-store";
import { paneDir } from "../core/snapshot";
import { SettingsStore } from "../core/settings";
import { SpaceActions } from "../core/space-actions";
import { UiState } from "../core/ui-state";
import { TauriBridge } from "../core/tauri";
import { GithubFilter } from "./github-filter";
import { groupPulls, keyRange, type PullGroup } from "./pull-groups";

export { groupPulls, keyRange, type PullGroup } from "./pull-groups";
import { keysOfRepo, repoCollapsed, withoutRepo } from "./repo-collapse";
import {
  canAutoMerge,
  canCancelAutoMerge,
  canMerge,
  defaultMergeMethod,
  type Actionable,
  type MergeDraft,
  type MergeMethod,
} from "./pull-merge";
import { CHECK_LOG_LINES, checkLogKey, stripAnsi, tailLines, type CheckLog } from "./check-log";

/** What a failed `gh` call came to (`GhError` of `github.rs`). */
export type GhError =
  | { kind: "gh-missing" | "not-logged-in" | "offline" | "not-found" }
  | { kind: "rate-limited"; reset: number | null }
  | { kind: "other"; message: string };

export interface Checks {
  state: "none" | "passing" | "failing" | "pending";
  passed: number;
  failed: number;
  pending: number;
}

/** A pull request as `github_pulls` returns it (`Pull` of `github_pulls.rs`). */
export interface Pull {
  number: number;
  title: string;
  url: string;
  author: string | null;
  isDraft: boolean;
  additions: number;
  deletions: number;
  createdAt: string;
  headRef: string;
  isCrossRepository: boolean;
  baseRef: string;
  /** `MERGEABLE`, `CONFLICTING` or `UNKNOWN`; missing in an old answer. */
  mergeable?: string;
  /** The method of the pending auto-merge; null or missing when it is off. */
  autoMerge?: MergeMethod | null;
  reviewDecision: "APPROVED" | "CHANGES_REQUESTED" | "REVIEW_REQUIRED" | null;
  reviewRequests: string[];
  checks: Checks;
}

/** One repository: its pull requests, or why they could not be read. */
export type RepoPulls = { root: string; repo: string } & (
  | { status: "ok"; pulls: Pull[] }
  | { status: "error"; error: GhError }
);

export interface PullsResult {
  viewer: string | null;
  repos: RepoPulls[];
}

/** One check context of the last commit (`CheckContext` of `github_pulls.rs`). */
export interface DetailCheck {
  name: string;
  state: "passing" | "failing" | "pending" | "skipped";
  url: string | null;
}

export interface DetailReview {
  author: string | null;
  state: string;
  submittedAt: string | null;
}

export interface LinkedIssue {
  number: number;
  title: string;
  url: string;
  state: string;
  /** `owner/name`. */
  repo: string;
}

/** A pull request in detail (`PullDetail` of `github_pulls.rs`). */
export interface PullDetail {
  number: number;
  title: string;
  url: string;
  body: string;
  state: string;
  isDraft: boolean;
  author: string | null;
  headRef: string;
  baseRef: string;
  mergeable: string;
  mergeStateStatus: string;
  /** The repository allows auto-merge. */
  autoMergeAllowed: boolean;
  /** The method of the pending auto-merge; null when it is off. */
  autoMerge: MergeMethod | null;
  checks: DetailCheck[];
  reviews: DetailReview[];
  linkedIssues: LinkedIssue[];
  viewerCanUpdate: boolean;
  viewerDidAuthor: boolean;
  viewerCanMergeAsAdmin: boolean;
  headSha: string;
  /** The merge methods the repository allows. */
  mergeMethods: MergeMethod[];
  /** Why it cannot be merged now; null when it can. */
  mergeBlock: string | null;
  reviewers: string[];
  labels: string[];
  assignees: string[];
  assignableUsers: string[];
}

export * from "./pull-merge";

/** What `github_pr_edit` changes (`PrEdit` of `github_pulls.rs`). */
export interface PrEdit {
  addReviewers?: string[];
  removeReviewers?: string[];
  addLabels?: string[];
  removeLabels?: string[];
  addAssignees?: string[];
  removeAssignees?: string[];
}

/** "Re-run failed checks" is offered on an open pull request with a failing check. */
export function canRerun(detail: Actionable & Pick<PullDetail, "checks">): boolean {
  return (
    detail.viewerCanUpdate &&
    detail.state === "OPEN" &&
    detail.checks.some((c) => c.state === "failing")
  );
}

/** Reviewers, labels and assignees can be edited on an open pull request the viewer may update. */
export function canEditPeople(detail: Actionable): boolean {
  return detail.viewerCanUpdate && detail.state === "OPEN";
}

/** A write on a pull request (`PrAction` of `github_pulls.rs`). */
export type PrAction =
  | "approve"
  | "request_changes"
  | "comment"
  | "ready"
  | "draft"
  | "close"
  | "reopen";

export const PR_ACTION_LABELS: Record<PrAction, string> = {
  approve: "Approve",
  request_changes: "Request changes",
  comment: "Comment",
  ready: "Ready for review",
  draft: "Convert to draft",
  close: "Close",
  reopen: "Reopen",
};

/** The actions that need text (`request_changes`, `comment`) or a confirmation (`close`). */
export type PrCompose = "request_changes" | "comment" | "close";

/**
 * The write actions the viewer may use on `detail`: none without `viewerCanUpdate`, none on a
 * merged pull request; approve and request changes never on one's own pull request.
 */
export function availableActions(
  detail: Pick<PullDetail, "state" | "isDraft" | "viewerCanUpdate" | "viewerDidAuthor">,
): PrAction[] {
  if (!detail.viewerCanUpdate) return [];
  if (detail.state === "CLOSED") return ["reopen"];
  if (detail.state !== "OPEN") return [];
  return [
    ...(detail.viewerDidAuthor ? [] : (["approve", "request_changes"] as const)),
    "comment",
    detail.isDraft ? "ready" : "draft",
    "close",
  ];
}

/** A pull request in the table, with the repository it belongs to. */
export interface PullRow extends Pull {
  repo: string;
  root: string;
  /** Unique over all repositories: `owner/name#number`. */
  key: string;
}

/** A worktree and its branch (`Checkout` of `worktree.rs`). */
export interface WorktreeInfo {
  path: string;
  branch: string | null;
}

/** The worktree whose branch is the head of `pull`: `pr/<number>`, or the head branch unless the head is in a fork. */
export function worktreeOf(pull: Pull, worktrees: readonly WorktreeInfo[]): WorktreeInfo | null {
  return (
    worktrees.find((w) => w.branch === `pr/${pull.number}`) ??
    worktrees.find(
      (w) => !pull.isCrossRepository && w.branch !== null && w.branch === pull.headRef,
    ) ??
    null
  );
}

export type Scope = "review" | "mine" | "all";

export const SCOPES: readonly { id: Scope; label: string }[] = [
  { id: "review", label: "Review requested" },
  { id: "mine", label: "Mine" },
  { id: "all", label: "All" },
];

/** Never ask GitHub more often than this; the backend caches its answers for as long. */
export const REFRESH_MIN_MS = 30_000;

/** Only GitHub web links are opened in the browser. */
export function isGithubUrl(url: string): boolean {
  return /^https:\/\/github\.com\//.test(url);
}

/** A pull request URL the app opens: GitHub or Azure DevOps (`https://dev.azure.com/`, #1001). */
export function isPullUrl(url: string): boolean {
  return isGithubUrl(url) || /^https:\/\/dev\.azure\.com\//.test(url);
}

/** Text for an error of one repository. */
export function errorText(error: GhError): string {
  switch (error.kind) {
    case "gh-missing":
      return "The GitHub CLI (gh) is not installed. Install it from https://cli.github.com.";
    case "not-logged-in":
      return "Not signed in to GitHub. Run `gh auth login` in a terminal.";
    case "offline":
      return "GitHub is not reachable. Check the network connection.";
    case "rate-limited":
      return error.reset
        ? `GitHub rate limit reached; resets at ${new Date(error.reset * 1000).toLocaleTimeString()}.`
        : "GitHub rate limit reached. Try again later.";
    case "not-found":
      return "The repository was not found, or the signed-in account cannot see it.";
    case "other":
      return error.message;
  }
}

/** All pull requests of the repositories that could be read, newest repository order kept. */
export function flattenPulls(repos: readonly RepoPulls[]): PullRow[] {
  return repos.flatMap((r) =>
    r.status === "ok"
      ? r.pulls.map((p) => ({ ...p, repo: r.repo, root: r.root, key: `${r.repo}#${p.number}` }))
      : [],
  );
}

export interface PullFilter {
  scope: Scope;
  viewer: string | null;
  /** `owner/name`, or `null` for all repositories. */
  repo: string | null;
  text: string;
}

/**
 * Applies the filters. The text matches the title (case-insensitive) or the number (`12` and `#12`
 * both match #12 and #123).
 */
export function filterPulls(rows: readonly PullRow[], f: PullFilter): PullRow[] {
  const text = f.text.trim().toLowerCase().replace(/^#/, "");
  const me = f.viewer?.toLowerCase();
  return rows.filter((r) => {
    if (f.repo && r.repo !== f.repo) return false;
    if (f.scope === "mine" && (!me || r.author?.toLowerCase() !== me)) return false;
    if (f.scope === "review" && (!me || !r.reviewRequests.some((l) => l.toLowerCase() === me)))
      return false;
    return !text || r.title.toLowerCase().includes(text) || String(r.number).includes(text);
  });
}

/** A small colored label; the tone picks a helix-ui color token in the stylesheet. */
export interface Badge {
  label: string;
  tone: "success" | "danger" | "warning" | "primary" | "neutral";
}

/** Review decision as a badge; none for a draft (it has its own badge) or without a decision. */
export function reviewBadge(pull: Pick<Pull, "isDraft" | "reviewDecision">): Badge | null {
  if (pull.isDraft) return null;
  switch (pull.reviewDecision) {
    case "APPROVED":
      return { label: "Approved", tone: "success" };
    case "CHANGES_REQUESTED":
      return { label: "Changes requested", tone: "danger" };
    case "REVIEW_REQUIRED":
      return { label: "Review required", tone: "warning" };
    default:
      return null;
  }
}

/** One check state with its count, shown as an icon and a number. */
export interface CheckBadge {
  kind: "passed" | "failed" | "pending";
  count: number;
  icon: string;
  label: string;
}

/** The non-empty check counts as icons; nothing without checks. */
export function checkBadges(checks: Checks): CheckBadge[] {
  if (checks.state === "none") return [];
  const all: CheckBadge[] = [
    { kind: "passed", count: checks.passed, icon: "✓", label: "passed" },
    { kind: "failed", count: checks.failed, icon: "✗", label: "failed" },
    { kind: "pending", count: checks.pending, icon: "●", label: "pending" },
  ];
  return all.filter((c) => c.count > 0);
}

/** Short text for the check counts, empty without checks. */
export function checksText(checks: Checks): string {
  if (checks.state === "none") return "";
  const parts = [`${checks.passed} passed`];
  if (checks.failed) parts.push(`${checks.failed} failed`);
  if (checks.pending) parts.push(`${checks.pending} pending`);
  return parts.join(", ");
}

/** Age as `5m`, `3h`, `2d`, `6w`, `4mo` or `2y`; empty for an unreadable date. */
export function ageText(createdAt: string, now: number): string {
  const then = Date.parse(createdAt);
  if (Number.isNaN(then)) return "";
  const minutes = Math.max(0, Math.floor((now - then) / 60_000));
  if (minutes < 60) return `${minutes}m`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `${hours}h`;
  const days = Math.floor(hours / 24);
  if (days < 14) return `${days}d`;
  if (days < 60) return `${Math.floor(days / 7)}w`;
  if (days < 730) return `${Math.floor(days / 30)}mo`;
  return `${Math.floor(days / 365)}y`;
}

/**
 * The open pull requests of the repositories behind the spaces and the explorer roots. The backend
 * (`github_pulls`) does the reading and caches for 30 s; this holds the last answer, the filters
 * and the selection. The selection is a signal for later actions on several pull requests.
 */
@Injectable({ providedIn: "root" })
export class GithubPulls {
  private readonly bridge = inject(TauriBridge);
  private readonly store = inject(SpacesStore);
  private readonly settings = inject(SettingsStore);
  private readonly spaces = inject(SpaceActions);
  private readonly ui = inject(UiState);

  private readonly _result = signal<PullsResult | null>(null);
  private readonly _loading = signal(false);
  private readonly _error = signal<string | null>(null);
  private readonly _selected = signal<ReadonlySet<string>>(new Set());
  private readonly _cursor = signal<string | null>(null);
  private readonly _detailKey = signal<string | null>(null);
  private readonly _detail = signal<PullDetail | null>(null);
  private readonly _detailError = signal<GhError | string | null>(null);
  private readonly _detailLoading = signal(false);
  private last = 0;
  private anchor: string | null = null;
  private readonly _checkLogs = signal<ReadonlyMap<string, CheckLog>>(new Map());
  /** Failed check logs of the open pull request, by `checkLogKey` (head commit and check URL). */
  readonly checkLogs = this._checkLogs.asReadonly();

  readonly result = this._result.asReadonly();
  readonly loading = this._loading.asReadonly();
  /** Why nothing could be read at all (the command itself failed); per-repository errors are in `result`. */
  readonly error = this._error.asReadonly();

  private readonly _worktrees = signal<ReadonlyMap<string, readonly WorktreeInfo[]>>(new Map());

  readonly scope = signal<Scope>("review");
  private readonly filter = inject(GithubFilter);
  readonly text = signal("");

  /** Keys (`owner/name#number`) of the selected pull requests. */
  readonly selected = this._selected.asReadonly();
  /** Key of the pull request whose detail pane is open. */
  readonly detailKey = this._detailKey.asReadonly();
  readonly detail = this._detail.asReadonly();
  readonly detailError = this._detailError.asReadonly();
  readonly detailLoading = this._detailLoading.asReadonly();
  /** The row of the open detail pane (still known from the list), if any. */
  readonly detailRow = computed(() => this.rows().find((r) => r.key === this._detailKey()) ?? null);
  /** The row the keyboard works on. */
  readonly cursor = this._cursor.asReadonly();

  readonly rows = computed(() => flattenPulls(this._result()?.repos ?? []));
  readonly repoNames = computed(() => (this._result()?.repos ?? []).map((r) => r.repo));
  readonly visible = computed(() =>
    filterPulls(this.rows(), {
      scope: this.scope(),
      viewer: this._result()?.viewer ?? null,
      repo: this.filter.repo(),
      text: this.text(),
    }),
  );
  /**
   * Visible rows grouped by repository, in repository order; a readable repository without
   * matches only shows up as an empty group when "Show empty repositories" is on.
   */
  readonly groups = computed<PullGroup[]>(() => {
    const byRoot = new Map(groupPulls(this.visible()).map((g) => [g.root, g]));
    const wanted = this.filter.repo();
    const groups = this.ui.githubShowEmpty()
      ? (this._result()?.repos ?? []).flatMap((r) =>
          r.status === "ok" && (!wanted || r.repo === wanted)
            ? [byRoot.get(r.root) ?? { repo: r.repo, root: r.root, rows: [], collapsed: false }]
            : [],
        )
      : [...byRoot.values()];
    return groups.map((g) => ({
      ...g,
      collapsed: repoCollapsed(this.ui.collapsedRepos(), wanted, g.repo),
    }));
  });
  /** The rows of the expanded groups, in table order: what the keyboard and ranges reach (#1829). */
  readonly navigable = computed(() => this.groups().flatMap((g) => (g.collapsed ? [] : g.rows)));
  /** The selected pull requests that pass the filters, in table order. */
  readonly selectedPulls = computed(() => {
    const keys = this._selected();
    return this.visible().filter((r) => keys.has(r.key));
  });

  /** Space and explorer directories; the backend resolves them to repositories. */
  private dirs(): string[] {
    const found = new Set<string>();
    for (const pane of this.store.snapshot().terminals) {
      const dir = paneDir(pane);
      if (dir) found.add(dir);
    }
    for (const root of this.settings.settings().explorerRoots) found.add(root);
    return [...found];
  }

  /**
   * Reads the pull requests. A read already running is not repeated; unless `force`, a read within
   * the last 30 s is not repeated either (the backend would only answer from its cache).
   */
  async load(force = true): Promise<void> {
    if (this._loading() || (!force && Date.now() - this.last < REFRESH_MIN_MS)) return;
    this._loading.set(true);
    this.last = Date.now();
    try {
      const result = await this.bridge.invoke<PullsResult>("github_pulls", { dirs: this.dirs() });
      this._result.set(result);
      this._error.set(null);
      await this.loadWorktrees(result);
      const known = new Set(this.rows().map((r) => r.key));
      this._selected.update((s) => new Set([...s].filter((k) => known.has(k))));
    } catch (err) {
      this._error.set(String(err));
    } finally {
      this._loading.set(false);
    }
  }

  /** The worktree that has the head of `row` checked out, if any. */
  worktreeFor(row: PullRow): WorktreeInfo | null {
    return worktreeOf(row, this._worktrees().get(row.root) ?? []);
  }

  /** Reads the worktrees of the readable repositories; a failure only leaves them blank. */
  private async loadWorktrees(result: PullsResult): Promise<void> {
    const found = new Map<string, readonly WorktreeInfo[]>();
    await Promise.all(
      result.repos.map(async (r) => {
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

  /** Focuses or creates the space of the worktree that has the head of `row` checked out. */
  async openSpace(row: PullRow): Promise<void> {
    const wt = this.worktreeFor(row);
    if (wt) await this.spaces.create(wt.path, `#${row.number}`);
  }

  /** Creates or reuses the worktree of `row` (also for forks), then focuses or creates its space. */
  async checkout(row: PullRow): Promise<void> {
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
    const result = this._result();
    if (result) await this.loadWorktrees(result);
  }

  /** Opens a pull request in the browser; other links are ignored. */
  async openUrl(url: string): Promise<void> {
    if (isGithubUrl(url)) await this.bridge.openUrl(url);
  }

  /** Adds or removes one row from the selection; with `range` selects everything since the anchor. */
  select(key: string, mode: "toggle" | "range" = "toggle"): void {
    this._cursor.set(key);
    if (mode === "range") {
      const keys = keyRange(
        this.navigable().map((r) => r.key),
        this.anchor,
        key,
      );
      this._selected.update((s) => new Set([...s, ...keys]));
      return;
    }
    this._selected.update((s) => {
      const next = new Set(s);
      if (!next.delete(key)) next.add(key);
      return next;
    });
    this.anchor = key;
  }

  /** Moves the keyboard cursor by `delta` rows within the visible rows (clamped). */
  moveCursor(delta: number): void {
    const keys = this.navigable().map((r) => r.key);
    if (!keys.length) return;
    const at = this._cursor() === null ? -1 : keys.indexOf(this._cursor()!);
    const next = Math.min(
      keys.length - 1,
      Math.max(0, at < 0 ? (delta > 0 ? 0 : keys.length - 1) : at + delta),
    );
    this._cursor.set(keys[next]);
  }

  /**
   * Collapses or expands a repository's rows (#1829). Collapsing deselects its pull requests and
   * moves the cursor off them, so no action runs on hidden rows.
   */
  toggleRepo(repo: string, collapsed: boolean): void {
    this.ui.setRepoCollapsed(repo, collapsed);
    if (!collapsed) return;
    this._selected.update((s) => withoutRepo(s, repo));
    const cursor = this._cursor();
    if (cursor !== null && keysOfRepo([cursor], repo).length) this._cursor.set(null);
  }

  /** Opens the detail pane of `row` and reads its detail (the backend caches for 30 s). */
  async openDetail(row: PullRow): Promise<void> {
    this.ui.setRepoCollapsed(row.repo, false);
    this.compose.set(null);
    this.mergeDraft.set(null);
    this._cursor.set(row.key);
    this._detailKey.set(row.key);
    this._detail.set(null);
    this._detailError.set(null);
    this._detailLoading.set(true);
    try {
      const detail = await this.bridge.invoke<PullDetail>("github_pull_detail", {
        root: row.root,
        number: row.number,
      });
      if (this._detailKey() === row.key) {
        this._detail.set(detail);
        if (detail.viewerCanUpdate) void this.loadLabels(row);
      }
    } catch (err) {
      if (this._detailKey() === row.key) this._detailError.set(ghErrorOf(err));
    } finally {
      if (this._detailKey() === row.key) this._detailLoading.set(false);
    }
  }

  private async loadLabels(row: PullRow): Promise<void> {
    try {
      const names = await this.bridge.invoke<string[]>("github_labels", { root: row.root });
      if (this._detailKey() === row.key) this.labelOptions.set(names ?? []);
    } catch {
      if (this._detailKey() === row.key) this.labelOptions.set([]);
    }
  }

  /** The pending text or confirmation step of the detail pane (also set by the palette). */
  readonly compose = signal<PrCompose | null>(null);
  private readonly _actionBusy = signal(false);
  readonly actionBusy = this._actionBusy.asReadonly();

  /** The actions of the open detail, empty while it is not loaded. */
  readonly actions = computed<PrAction[]>(() => {
    const d = this._detail();
    return d && this.detailRow() ? availableActions(d) : [];
  });

  /**
   * Runs a write on the open pull request, only on explicit user input. Afterwards the list and
   * the pane reload; a failure is a notification naming the action and the `gh` message.
   */
  async act(action: PrAction, body?: string): Promise<boolean> {
    if (!this.actions().includes(action)) return false;
    const row = this.detailRow();
    const done = await this.write(PR_ACTION_LABELS[action], () =>
      this.bridge.invoke("github_pr_action", {
        root: row!.root,
        number: row!.number,
        action,
        body: body ?? null,
      }),
    );
    if (done) this.compose.set(null);
    return done;
  }

  /** The pending merge confirmation (method, delete branch), null while none is open. */
  readonly mergeDraft = signal<MergeDraft | null>(null);
  /** Label names of the repository of the open pull request, for the label picker. */
  readonly labelOptions = signal<string[]>([]);

  /** Opens the merge confirmation; refused while the merge state blocks it. */
  startMerge(): void {
    const d = this._detail();
    if (!d || !canMerge(d) || d.mergeBlock !== null) return;
    const method = defaultMergeMethod(d.mergeMethods);
    if (method) this.mergeDraft.set({ method, deleteBranch: true, auto: false });
  }

  /** Opens the "Merge when ready" confirmation; the merge state does not block it. */
  startAutoMerge(): void {
    const d = this._detail();
    if (!d || !canAutoMerge(d)) return;
    const method = defaultMergeMethod(d.mergeMethods);
    if (method) this.mergeDraft.set({ method, deleteBranch: true, auto: true });
  }

  /** Cancels the pending auto-merge. */
  async cancelAutoMerge(): Promise<boolean> {
    const row = this.detailRow();
    const d = this._detail();
    if (!row || !d || !canCancelAutoMerge(d)) return false;
    return this.write("Cancel auto-merge", () =>
      this.bridge.invoke("github_pr_disable_auto_merge", {
        root: row.root,
        number: row.number,
      }),
    );
  }

  /** Merges with the confirmed draft. */
  async merge(): Promise<boolean> {
    const row = this.detailRow();
    const d = this._detail();
    const draft = this.mergeDraft();
    if (!row || !d || !draft || !canMerge(d)) return false;
    if (draft.auto ? !canAutoMerge(d) : d.mergeBlock !== null) return false;
    if (!d.mergeMethods.includes(draft.method)) return false;
    const args = {
      root: row.root,
      number: row.number,
      method: draft.method,
      deleteBranch: draft.deleteBranch,
    };
    const done = await this.write(draft.auto ? "Merge when ready" : "Merge", () =>
      draft.auto
        ? this.bridge.invoke("github_pr_auto_merge", args)
        : this.bridge.invoke("github_pr_merge", args),
    );
    if (done) this.mergeDraft.set(null);
    return done;
  }

  /**
   * Loads the failed log of one check when it is expanded. Cached for the head commit: a log that
   * is loaded or loading is not asked again, a failed one is tried again.
   */
  async loadCheckLog(url: string): Promise<void> {
    const row = this.detailRow();
    const d = this._detail();
    if (!row || !d) return;
    const key = checkLogKey(d.headSha, url);
    const known = this._checkLogs().get(key);
    if (known && known.status !== "error") return;
    this.setCheckLog(key, { status: "loading" });
    try {
      const raw = await this.bridge.invoke<string>("github_check_log", { root: row.root, url });
      this.setCheckLog(key, { status: "ready", text: tailLines(stripAnsi(raw), CHECK_LOG_LINES) });
    } catch (err) {
      const e = ghErrorOf(err);
      this.setCheckLog(key, {
        status: "error",
        message: typeof e === "string" ? e : errorText(e),
      });
    }
  }

  private setCheckLog(key: string, log: CheckLog): void {
    this._checkLogs.update((m) => new Map(m).set(key, log));
  }

  /** Re-runs the failed jobs of the failed runs of the head commit. */
  async rerun(): Promise<boolean> {
    const row = this.detailRow();
    const d = this._detail();
    if (!row || !d || !canRerun(d)) return false;
    const done = await this.write("Re-run failed checks", async () => {
      const n = await this.bridge.invoke<number>("github_pr_rerun", {
        root: row.root,
        number: row.number,
      });
      this.spaces.notify(`Re-running ${n} failed ${n === 1 ? "run" : "runs"} of #${row.number}`);
    });
    return done;
  }

  /** Adds and removes reviewers, labels and assignees; nothing to change is not sent. */
  async edit(change: PrEdit): Promise<boolean> {
    const row = this.detailRow();
    const d = this._detail();
    if (!row || !d || !canEditPeople(d)) return false;
    if (!Object.values(change).some((v) => v && v.length > 0)) return false;
    return this.write("Edit", () =>
      this.bridge.invoke("github_pr_edit", { root: row.root, number: row.number, edit: change }),
    );
  }

  /** Runs `fn` as one write, then reloads the list and the pane; a failure is a notification. */
  private async write(label: string, fn: () => Promise<unknown>): Promise<boolean> {
    const row = this.detailRow();
    if (!row || this._actionBusy()) return false;
    this._actionBusy.set(true);
    try {
      await fn();
    } catch (err) {
      const e = ghErrorOf(err);
      this.spaces.fail(`${label} #${row.number}: ${typeof e === "string" ? e : errorText(e)}`);
      return false;
    } finally {
      this._actionBusy.set(false);
    }
    await this.load(true);
    const again = this.rows().find((r) => r.key === row.key);
    if (again && this._detailKey() === row.key) await this.openDetail(again);
    return true;
  }

  /** An action chosen by button or palette: text and close ask first, the rest run at once. */
  choose(action: PrAction): void {
    if (!this.actions().includes(action)) return;
    if (action === "request_changes" || action === "comment" || action === "close") {
      this.compose.set(action);
    } else {
      void this.act(action);
    }
  }

  closeDetail(): void {
    this.compose.set(null);
    this.mergeDraft.set(null);
    this._detailKey.set(null);
    this._detail.set(null);
    this._detailError.set(null);
    this._detailLoading.set(false);
  }

  clearSelection(): void {
    this._selected.set(new Set());
    this._cursor.set(null);
    this.anchor = null;
  }
}

/** A failed command carries a `GhError` object; anything else is shown as text. */
export function ghErrorOf(err: unknown): GhError | string {
  return err && typeof err === "object" && "kind" in err ? (err as GhError) : String(err);
}
