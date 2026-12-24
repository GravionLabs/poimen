import { DestroyRef, Injectable, effect, inject, untracked } from "@angular/core";
import { AgentActions, type ActionTarget } from "../github/agent-actions";
import type { Checks } from "../github/pulls";
import { NotificationCenter, type CheckResult, type PullRef } from "./notification-center";
import { SpaceActions } from "./space-actions";
import { Sounds } from "./sounds";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";
import type { BranchPull, SpaceNode } from "./snapshot";

/** Pending checks are read again this often; the `gh` client caches an answer for 30 s anyway. */
export const WATCH_MS = 30_000;
/** Watched pull requests are read again this often: a move of the base brings a conflict. */
export const CONFLICT_WATCH_MS = 5 * 60_000;

/** What was seen of one pull request at the last look. */
export interface Seen {
  sha: string;
  pending: boolean;
}

/** An open pull request whose branch is checked out in a space. */
export interface WatchedPull {
  /** Names the pull request (its URL). */
  key: string;
  sha: string;
  checks: Checks;
}

/** The checks are over: nothing pending and an outcome. */
export function isFinal(checks: Checks): boolean {
  return checks.pending === 0 && (checks.state === "passing" || checks.state === "failing");
}

/**
 * The pull requests whose checks finished since `previous`: they were pending on the same head
 * commit then, are final now, and `reported` (`<key>@<sha>`) does not name them yet. A result seen
 * for the first time (at start, a new commit) is not news. `next` is what to remember.
 */
export function finishedChecks(
  previous: ReadonlyMap<string, Seen>,
  reported: ReadonlySet<string>,
  pulls: readonly WatchedPull[],
): { next: Map<string, Seen>; finished: WatchedPull[] } {
  // A failed or partial read leaves a pull request out; what was seen of it stays.
  const next = new Map<string, Seen>(previous);
  const finished: WatchedPull[] = [];
  for (const pull of pulls) {
    if (!pull.sha) continue;
    const before = previous.get(pull.key);
    if (
      before?.pending &&
      before.sha === pull.sha &&
      isFinal(pull.checks) &&
      !reported.has(`${pull.key}@${pull.sha}`)
    ) {
      finished.push(pull);
    }
    next.set(pull.key, { sha: pull.sha, pending: pull.checks.pending > 0 });
  }
  return { next, finished };
}

/**
 * The pull requests that started to conflict since `previous` (`<key>` to whether it conflicted),
 * and whose head commit `reported` (`<key>@<sha>`) does not name yet. Only `MERGEABLE` and
 * `CONFLICTING` tell anything: `UNKNOWN` or no value keeps what was seen. A conflict at the first
 * look is not news. `next` is what to remember.
 */
export function startedConflicts(
  previous: ReadonlyMap<string, boolean>,
  reported: ReadonlySet<string>,
  pulls: readonly { key: string; sha: string; mergeable?: BranchPull["mergeable"] }[],
): { next: Map<string, boolean>; started: { key: string; sha: string }[] } {
  const next = new Map<string, boolean>(previous);
  const started: { key: string; sha: string }[] = [];
  for (const { key, sha, mergeable } of pulls) {
    if (!sha || (mergeable !== "MERGEABLE" && mergeable !== "CONFLICTING")) continue;
    const conflicting = mergeable === "CONFLICTING";
    if (conflicting && previous.get(key) === false && !reported.has(`${key}@${sha}`)) {
      started.push({ key, sha });
    }
    next.set(key, conflicting);
  }
  return { next, started };
}

/** What an entry keeps of a watched pull request. */
function pullRef(w: { space: SpaceNode; dir: string; pull: BranchPull }, sha: string): PullRef {
  return {
    number: w.pull.number,
    title: w.pull.title,
    url: w.pull.url,
    sha,
    label: w.space.workspace.label,
    paneId: w.space.rows[0]?.pane.terminal_id ?? "",
    dir: w.dir,
    branch: w.space.repo?.branch ?? "",
    base: w.pull.baseRef ?? "",
    crossRepo: w.pull.isCrossRepository === true,
  };
}

/** The open pull requests of the local spaces: one per pull request, the first space wins. */
export function watchedPulls(
  spaces: readonly SpaceNode[],
  pulls: ReadonlyMap<string, BranchPull>,
): { space: SpaceNode; dir: string; pull: BranchPull }[] {
  const seen = new Set<string>();
  const out: { space: SpaceNode; dir: string; pull: BranchPull }[] = [];
  for (const space of spaces) {
    const dir = space.workspace.cwd;
    const pull = dir ? pulls.get(dir) : undefined;
    if (!dir || !pull || pull.state !== "open" || seen.has(pull.url)) continue;
    seen.add(pull.url);
    out.push({ space, dir, pull });
  }
  return out;
}

/** Whether a read is worth it: some watched pull request still has pending checks. */
export function anyPending(pulls: readonly { pull: BranchPull }[]): boolean {
  return pulls.some((p) => p.pull.checks.pending > 0);
}

/**
 * Tells the user about the pull request of a space: when its checks finish (#995: one notification
 * center entry and the sound per result and head commit) and when it starts to conflict with its
 * base (one entry per head commit). It reads nothing itself except the pull requests the store
 * already holds, and asks the store for them again every 30 s while a check is pending and every
 * 5 minutes while one is watched (so never without `gh` or without a pull request).
 */
@Injectable({ providedIn: "root" })
export class PrWatch {
  private readonly store = inject(SpacesStore);
  private readonly center = inject(NotificationCenter);
  private readonly sounds = inject(Sounds);
  private readonly actions = inject(AgentActions);
  private readonly spaces = inject(SpaceActions);
  private readonly bridge = inject(TauriBridge);
  private seen: ReadonlyMap<string, Seen> = new Map();
  private readonly reported = new Set<string>();
  private conflicting: ReadonlyMap<string, boolean> = new Map();
  private readonly reportedConflicts = new Set<string>();

  constructor() {
    effect(() => {
      const watched = watchedPulls(this.store.spaces(), this.store.pulls());
      untracked(() => this.observe(watched));
    });
    const timer = setInterval(() => {
      if (anyPending(watchedPulls(this.store.spaces(), this.store.pulls()))) {
        void this.store.refreshPulls();
      }
    }, WATCH_MS);
    const conflictTimer = setInterval(() => {
      if (watchedPulls(this.store.spaces(), this.store.pulls()).length > 0) {
        void this.store.refreshPulls();
      }
    }, CONFLICT_WATCH_MS);
    inject(DestroyRef).onDestroy(() => {
      clearInterval(timer);
      clearInterval(conflictTimer);
    });
  }

  /** Compares the pull requests with the last look and records what finished or conflicts. */
  observe(
    watched: readonly { space: SpaceNode; dir: string; pull: BranchPull }[],
    now: number = Date.now(),
  ): void {
    this.observeConflicts(watched, now);
    const { next, finished } = finishedChecks(
      this.seen,
      this.reported,
      watched.map((w) => ({ key: w.pull.url, sha: w.pull.headSha ?? "", checks: w.pull.checks })),
    );
    this.seen = next;
    const results: CheckResult[] = [];
    for (const done of finished) {
      const w = watched.find((x) => x.pull.url === done.key);
      if (!w) continue;
      this.reported.add(`${done.key}@${done.sha}`);
      results.push({ ...pullRef(w, done.sha), passed: done.checks.state === "passing" });
    }
    if (results.length === 0) return;
    this.center.recordChecks(results, now);
    // A failure asks for the user like a block: it plays the blocked sound.
    this.sounds.notifyResult(results.every((r) => r.passed) ? "done" : "blocked", now);
  }

  private observeConflicts(
    watched: readonly { space: SpaceNode; dir: string; pull: BranchPull }[],
    now: number,
  ): void {
    const { next, started } = startedConflicts(
      this.conflicting,
      this.reportedConflicts,
      watched.map((w) => ({
        key: w.pull.url,
        sha: w.pull.headSha ?? "",
        mergeable: w.pull.mergeable,
      })),
    );
    this.conflicting = next;
    const pulls: PullRef[] = [];
    for (const { key, sha } of started) {
      const w = watched.find((x) => x.pull.url === key);
      if (!w) continue;
      this.reportedConflicts.add(`${key}@${sha}`);
      pulls.push(pullRef(w, sha));
    }
    this.center.recordConflicts(pulls, now);
  }

  /** Starts the `fix-checks` action on the pull request of a failed entry. */
  async fixChecks(result: CheckResult): Promise<void> {
    await this.startAction("Fix checks", "fix-checks", result, {
      checks: "failed",
      conflicting: false,
    });
  }

  /** Starts the `resolve-conflicts` action on the pull request of a conflict entry. */
  async resolveConflicts(pull: PullRef): Promise<void> {
    await this.startAction("Resolve conflicts", "resolve-conflicts", pull, {
      checks: null,
      conflicting: true,
    });
  }

  private async startAction(
    label: string,
    id: string,
    pull: PullRef,
    state: Pick<ActionTarget, "checks" | "conflicting">,
  ): Promise<void> {
    const repo = await this.bridge
      .invoke<{ owner: string; name: string } | null>("github_repo", { dir: pull.dir })
      .catch(() => null);
    if (!repo) {
      this.spaces.notify(`${label}: the repository has no GitHub origin`, "error");
      return;
    }
    const target: ActionTarget = {
      ...state,
      kind: "pr",
      repo: `${repo.owner}/${repo.name}`,
      root: pull.dir,
      number: pull.number,
      title: pull.title,
      url: pull.url,
      branch: pull.branch,
      base: pull.base,
      level: null,
      labels: [],
      hasChildren: false,
      crossRepo: pull.crossRepo,
      state: "open",
      review: null,
    };
    await this.actions.load(pull.dir);
    const offered = this.actions.offered([target]).find((o) => o.action.id === id);
    if (!offered) {
      this.spaces.notify(`${label}: the action is not available here`, "error");
    } else if (!offered.enabled) {
      this.spaces.notify(`${label}: ${offered.reason}`, "error");
    } else {
      await this.actions.run(offered.action, [target]);
    }
  }
}
