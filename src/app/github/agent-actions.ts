import { Injectable, computed, inject, signal } from "@angular/core";
import { SpacesStore } from "../core/spaces-store";
import { spaceRoot } from "../core/snapshot";
import { parseHarnesses, type HarnessInfo } from "../core/settings";
import { type TaskModes } from "../core/task-modes";
import { parseAgentActions, type AgentAction } from "../core/agent-actions-model";
import { SpaceActions, type SpaceOutcome } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import { StartGate } from "../core/start-gate";
import { AgentRuns } from "./agent-runs";
import { AZURE_LOG_REASON, azureForkRefusal, azureSuffix } from "./azure-targets";
import { GithubIssues, type Issue } from "./issues";
import { DEFAULT_LEADING_LABELS, leadingLabel, type LeadingLabel } from "./leading-labels";
import { GithubPulls, type PullRow } from "./pulls";
import { IssueTasks } from "./issue-task";

/** Where the agent of an action runs: the repository root or a worktree of the issue or PR. */
export type RunWhere = "root" | "worktree" | "diff";

/** Fixed suffix of the review mode "diff only": read the diff through `gh`, change nothing. */
export const DIFF_ONLY_SUFFIX =
  "Read the changes with `gh pr diff {nr}` and do not change any files.";
/** Fixed suffix of "Post review on GitHub". */
export const POST_REVIEW_SUFFIX =
  "When you are done, post your review on GitHub with `gh pr review {nr} --comment`.";

/** The prompt suffix the review extras of the dialog add (empty when none is chosen). */
export function reviewSuffix(diffOnly: boolean, post: boolean): string {
  return [diffOnly ? DIFF_ONLY_SUFFIX : "", post ? POST_REVIEW_SUFFIX : ""]
    .filter(Boolean)
    .join("\n\n");
}

/** Whether the dialog shows the review extras (mode and posting) for `action`. */
export function hasReviewExtras(action: AgentAction): boolean {
  return action.id === "review" && action.on === "pr";
}

const LABEL_MAX = 40;

/** Space label of a worktree run: `#<nr> <title>` (issue) or `PR #<nr> <title>`, cut to 40 characters. */
export function worktreeLabel(target: ActionTarget): string {
  if (target.milestone) return target.milestone;
  const head = `${target.kind === "pr" ? "PR " : ""}#${target.number}`;
  const title = target.title.trim();
  const full = title ? `${head} ${title}` : head;
  if ([...full].length <= LABEL_MAX) return full;
  return `${[...full]
    .slice(0, LABEL_MAX - 1)
    .join("")
    .trimEnd()}…`;
}

/** An issue or pull request an action runs on, with what `when` looks at. */
export interface ActionTarget {
  kind: "issue" | "pr";
  /** `owner/name`. */
  repo: string;
  /** Directory of the repository root. */
  root: string;
  number: number;
  title: string;
  url: string;
  branch: string;
  base: string;
  level: string | null;
  labels: string[];
  hasChildren: boolean;
  /** `failed` when the checks of the pull request failed. */
  checks: string | null;
  /** The pull request conflicts with its base. */
  conflicting: boolean;
  /** The head branch lives in a fork, where poimen cannot push. */
  crossRepo: boolean;
  state: string;
  review: string | null;
  /** A pull request or work item on Azure DevOps, which `gh` does not reach. */
  azure?: boolean;
  /**
   * Set for the milestone target of the deliver dialog (its title): there is no issue then, so
   * `number` is 0 and no row carries the run.
   */
  milestone?: string;
}

/** A milestone title as the last part of a branch name: `M016 (0.34.0)` gives `m016-0-34-0`. */
export function milestoneSlug(title: string): string {
  const words = title.toLowerCase().match(/[\p{L}\p{N}]+/gu);
  return words?.join("-") ?? "milestone";
}

/** The milestone of the deliver dialog as a target. */
export function milestoneTarget(repo: string, root: string, milestone: string): ActionTarget {
  return {
    kind: "issue",
    repo,
    root,
    number: 0,
    title: milestone,
    url: "",
    branch: "",
    base: "",
    level: null,
    labels: [],
    hasChildren: false,
    checks: null,
    conflicting: false,
    crossRepo: false,
    state: "open",
    review: null,
    milestone,
  };
}

/** An issue as an action target; its level is its leading label in `leading`. */
export function issueTarget(
  repo: string,
  root: string,
  issue: Issue,
  leading: readonly LeadingLabel[] = DEFAULT_LEADING_LABELS,
): ActionTarget {
  return {
    kind: "issue",
    repo,
    root,
    number: issue.number,
    title: issue.title,
    url: issue.url,
    branch: "",
    base: "",
    level: leadingLabel(issue.labels, leading)?.name ?? null,
    labels: issue.labels,
    hasChildren: issue.subTotal > 0,
    checks: null,
    conflicting: false,
    crossRepo: false,
    state: issue.state.toLowerCase(),
    review: null,
  };
}

export function pullTarget(row: PullRow): ActionTarget {
  return {
    kind: "pr",
    repo: row.repo,
    root: row.root,
    number: row.number,
    title: row.title,
    url: row.url,
    branch: row.headRef,
    base: row.baseRef,
    level: null,
    labels: [],
    hasChildren: false,
    checks: row.checks.state === "failing" ? "failed" : null,
    conflicting: row.mergeable === "CONFLICTING",
    crossRepo: row.isCrossRepository,
    state: "open",
    review: row.reviewDecision,
  };
}

function anyOf(wanted: readonly string[], have: readonly string[]): boolean {
  if (wanted.length === 0) return true;
  const lower = have.map((h) => h.toLowerCase());
  return wanted.some((w) => lower.includes(w.toLowerCase()));
}

/** Whether `action` applies to `target`: the kind and every condition of `when`. */
export function matches(action: AgentAction, target: ActionTarget): boolean {
  const w = action.when;
  return (
    action.on === target.kind &&
    anyOf(w.level, target.level ? [target.level] : []) &&
    anyOf(w.label, target.labels) &&
    !(w.noChildren && target.hasChildren) &&
    (w.checks === null || w.checks === target.checks) &&
    (!w.conflicting || target.conflicting) &&
    anyOf(w.state, [target.state]) &&
    (w.review === null || w.review === target.review)
  );
}

/** Why a log action is off for a pull request from a fork. */
export const FORK_REASON = "The pull request is from a fork; poimen cannot push to it.";

/** Whether the prompt takes the failed check logs (`{log}`, written before the agent starts). */
export function usesLog(action: AgentAction): boolean {
  return action.on === "pr" && action.prompt.includes("{log}");
}

/** Whether the action writes to the head branch of the pull request, which a fork does not allow. */
export function pushesToHead(action: AgentAction): boolean {
  return usesLog(action) || (action.on === "pr" && action.when.conflicting);
}

/** An action offered for the targets; a disabled one carries the reason. */
export interface OfferedAction {
  action: AgentAction;
  enabled: boolean;
  reason: string | null;
}

/** What the Shift+click dialog shows and answers. */
export interface ActionDialog {
  action: AgentAction;
  targets: ActionTarget[];
  harness: string;
  model: string;
  /** Chosen for an `ask` action; the others have it fixed by `run`. */
  where: RunWhere;
  /** Review only: post the result with `gh pr review`. */
  post: boolean;
}

/** The popup of a row: opened by the `⋯` button or the context menu. */
export interface ActionMenu {
  targets: ActionTarget[];
  x: number;
  y: number;
}

/** One entry of the command palette: "GitHub: Refine #501". */
export interface ActionEntry {
  action: AgentAction;
  title: string;
}

interface Launch {
  kind: string;
  args: string[];
}

/** How a run ended, per target. */
export interface RunSummary {
  started: number[];
  failed: { numbers: number[]; reason: string }[];
}

function text(err: unknown): string {
  return err && typeof err === "object" && "message" in err
    ? String((err as { message: unknown }).message)
    : String(err);
}

function numbers(targets: readonly ActionTarget[]): string {
  if (targets[0]?.milestone) return targets[0].milestone;
  return targets.map((t) => `#${t.number}`).join(", ");
}

/** "Agent with prompt" of the deliver dialog: one agent for the whole target. */
export interface PromptStart {
  /** The issues (with their titles, for the worktree), or one `milestoneTarget`. */
  targets: ActionTarget[];
  prompt: string;
  /** The base branch `{base}` stands for and a milestone worktree starts from; "" when unknown. */
  base: string;
  /** Empty for the default harness. */
  harness: string;
  model: string;
  where: "root" | "worktree";
}

/** The values `agent_prompt_plan` takes (`PromptStart` of `agent_actions.rs`). */
export function promptRequest(start: PromptStart): Record<string, unknown> {
  const milestone = start.targets[0]?.milestone;
  return {
    prompt: start.prompt,
    repo: start.targets[0]?.repo ?? "",
    base: start.base,
    milestone: milestone ?? null,
    numbers: milestone ? [] : start.targets.map((t) => t.number),
    harness: start.harness || null,
    model: start.model || null,
  };
}

/**
 * The notification after a run: what started and what failed. `subject` names a target that has no
 * numbers (a milestone).
 */
export function summaryText(label: string, summary: RunSummary, subject?: string): string {
  const refs = (nrs: number[]): string => subject ?? nrs.map((n) => `#${n}`).join(", ");
  const parts: string[] = [];
  if (summary.started.length) parts.push(`started ${refs(summary.started)}`);
  for (const f of summary.failed) parts.push(`failed ${refs(f.numbers)} (${f.reason})`);
  return `${label}: ${parts.join("; ")}`;
}

/**
 * The agent actions of `github.agentActions` on issues and pull requests (#346): which ones apply
 * to a row, and starting them at the repository root: a new terminal tab `<label> #<nr>` in the
 * space of the repository, where the harness of the action (or the dialog's choice) starts through
 * `agent_start`. `batch: each` starts one agent per item in parallel, `once` one for all; a failed
 * start does not stop the others. `run: worktree` (#347) first creates or reuses the task worktree
 * of an issue (`task_worktree`) or the PR worktree (`pr_worktree`), then a space on it labeled
 * `#<nr> <title>` / `PR #<nr> <title>` with the agent in its root pane; an existing space is focused
 * and the agent gets a new tab there. `run: ask` always opens the dialog, which asks root or
 * worktree. Each target gets its own worktree and space (for `batch: once` the first target's).
 */
@Injectable({ providedIn: "root" })
export class AgentActions {
  private readonly bridge = inject(TauriBridge);
  private readonly spaces = inject(SpaceActions);
  private readonly store = inject(SpacesStore);
  private readonly pulls = inject(GithubPulls);
  private readonly issues = inject(GithubIssues);
  private readonly ui = inject(UiState);
  private readonly runs = inject(AgentRuns);
  private readonly issueTasks = inject(IssueTasks);
  private readonly gate = inject(StartGate);

  private readonly byRoot = signal<ReadonlyMap<string, readonly AgentAction[]>>(new Map());
  private readonly _dialog = signal<ActionDialog | null>(null);
  private readonly _menu = signal<ActionMenu | null>(null);
  private readonly _harnesses = signal<HarnessInfo[]>([]);
  private readonly requested = new Set<string>();

  readonly dialog = this._dialog.asReadonly();
  readonly menu = this._menu.asReadonly();
  /** The harnesses the dialog can offer (found on the `PATH`). */
  readonly harnesses = computed(() => this._harnesses().filter((h) => h.available));

  /** The targets the palette and the keyboard act on: the open or selected pull requests or issue. */
  readonly current = computed<ActionTarget[]>(() => {
    if (this.ui.githubPage() === "pulls") {
      const selected = this.pulls.selectedPulls();
      if (selected.length > 0) return selected.map(pullTarget);
      const row = this.pulls.detailRow();
      return row ? [pullTarget(row)] : [];
    }
    if (this.ui.githubPage() === "issues") {
      const marked = this.issues.markedIssues();
      const leading = (root: string) => this.issues.leading.of(root);
      if (marked.length > 0) {
        return marked.map((m) => issueTarget(m.repo, m.root, m.issue, leading(m.root)));
      }
      const sel = this.issues.detailIssue();
      const root = (this.issues.result() ?? []).find((r) => r.repo === sel?.repo)?.root;
      return sel && root ? [issueTarget(sel.repo, root, sel.issue, leading(root))] : [];
    }
    return [];
  });

  /** Palette entries for `current`: only the actions that can run now. */
  readonly entries = computed<ActionEntry[]>(() => {
    const targets = this.current();
    return this.offered(targets)
      .filter((o) => o.enabled)
      .map((o) => ({ action: o.action, title: `GitHub: ${o.action.label} ${numbers(targets)}` }));
  });

  /**
   * The repositories the lists have read, once each; the GitHub view calls this when they change,
   * the Azure DevOps roots in `more` (pulls) and `tasks` (work items).
   */
  ensureLoaded(more: readonly string[] = [], tasks: readonly string[] = []): void {
    const roots = [
      ...(this.pulls.result()?.repos ?? []).map((r) => r.root),
      ...(this.issues.result() ?? []).map((r) => r.root),
    ];
    for (const root of [...roots, ...more, ...tasks]) void this.load(root);
    void this.issueTasks.load([...roots, ...tasks]);
  }

  /** Reads the actions of the repository at `root` (defaults, user and trusted project file). */
  async load(root: string, force = false): Promise<void> {
    if (!force && this.requested.has(root)) return;
    this.requested.add(root);
    try {
      const raw = await this.bridge.invoke<unknown>("get_agent_actions", { root });
      this.byRoot.update((m) => new Map(m).set(root, parseAgentActions(raw)));
    } catch {
      this.requested.delete(root);
    }
  }

  /** Reads everything again (a changed config file or project file). */
  async reload(): Promise<void> {
    const roots = [...this.requested];
    this.requested.clear();
    await Promise.all(roots.map((r) => this.load(r, true)));
  }

  /** The actions that apply to every one of `targets` (one kind, one repository). */
  offered(targets: readonly ActionTarget[]): OfferedAction[] {
    const first = targets[0];
    if (!first || targets.some((t) => t.kind !== first.kind || t.root !== first.root)) return [];
    return (this.byRoot().get(first.root) ?? [])
      .filter((a) => targets.every((t) => matches(a, t)))
      .map((action) => {
        const fork = pushesToHead(action) && targets.some((t) => t.crossRepo) ? FORK_REASON : null;
        const reason = first.azure && usesLog(action) ? AZURE_LOG_REASON : fork;
        return { action, enabled: reason === null, reason };
      });
  }

  /** A click on an action: Shift opens the harness and model dialog, else it starts at once. */
  async request(
    action: AgentAction,
    targets: readonly ActionTarget[],
    shift: boolean,
  ): Promise<RunSummary | null> {
    this._menu.set(null);
    if (targets.length === 0) return null;
    if (!shift && action.run !== "ask") return this.run(action, targets);
    await this.loadHarnesses();
    const harnesses = this._harnesses();
    const harness = action.harness ?? harnesses[0]?.id ?? "";
    this._dialog.set({
      action,
      targets: [...targets],
      harness,
      model: action.model ?? "",
      where: hasReviewExtras(action) ? "diff" : action.run === "worktree" ? "worktree" : "root",
      post: false,
    });
    return null;
  }

  /** Runs the action chosen in the palette on `current`. */
  async runCurrent(id: string): Promise<RunSummary | null> {
    const action = this.entries().find((e) => e.action.id === id)?.action;
    return action ? this.request(action, this.current(), false) : null;
  }

  setDialog(patch: Partial<Pick<ActionDialog, "harness" | "model" | "where" | "post">>): void {
    this._dialog.update((d) => (d ? { ...d, ...patch } : d));
  }

  cancelDialog(): void {
    this._dialog.set(null);
  }

  /** Starts with the harness and model of the dialog. */
  async confirmDialog(): Promise<RunSummary | null> {
    const d = this._dialog();
    if (!d) return null;
    this._dialog.set(null);
    return this.run(d.action, d.targets, {
      harness: d.harness,
      model: d.model,
      where: d.where,
      post: d.post,
    });
  }

  openMenu(targets: readonly ActionTarget[], x: number, y: number): void {
    this._menu.set({ targets: [...targets], x, y });
  }

  closeMenu(): void {
    this._menu.set(null);
  }

  /** Reads the harness registry once; `harnesses` then lists the available ones. */
  async loadHarnesses(): Promise<void> {
    if (this._harnesses().length > 0) return;
    try {
      this._harnesses.set(parseHarnesses(await this.bridge.invoke<unknown>("get_harnesses")));
    } catch {
      // The dialog then has no harness to choose from.
    }
  }

  /**
   * Starts the action on `targets` in new tabs of the space of the repository root (focused or
   * created). Resolves to what started and failed; `null` when nothing could be attempted (the
   * notification then says why) or the trust question is still open (the answer continues).
   */
  async run(
    action: AgentAction,
    targets: readonly ActionTarget[],
    choice?: { harness: string; model: string; where?: RunWhere; post?: boolean },
  ): Promise<RunSummary | null> {
    const first = targets[0];
    if (!first) return null;
    const extras = hasReviewExtras(action) && choice !== undefined;
    const diffOnly = extras && choice?.where === "diff";
    const review = extras ? reviewSuffix(diffOnly, choice?.post === true) : "";
    const suffix = first.azure ? azureSuffix(diffOnly, first.kind) : review;
    const where: RunWhere = diffOnly
      ? "diff"
      : action.run === "worktree" ||
          ((action.run === "ask" || extras) && choice?.where === "worktree")
        ? "worktree"
        : "root";
    const refused = azureForkRefusal(first, where);
    if (refused) {
      this.spaces.notify(`${action.label}: ${refused}`, "error");
      return null;
    }
    const planFor = async (items: readonly ActionTarget[], log?: string): Promise<Launch[]> =>
      this.bridge.invoke<Launch[]>("agent_action_plan", {
        root: first.root,
        id: action.id,
        repo: first.repo,
        items: items.map((t) => ({
          nr: t.number,
          title: t.title,
          url: t.url,
          branch: t.branch,
          base: t.base,
          log: log ?? "",
        })),
        harness: choice?.harness || null,
        model: choice?.model || null,
        suffix: suffix || undefined,
      });
    return this.launch(action, targets, where, planFor, diffOnly);
  }

  /**
   * The actions a prompt of the deliver dialog can start from: `batch: once` issue actions that
   * apply to all of `targets`, or the milestone actions of a milestone target.
   */
  presets(targets: readonly ActionTarget[]): AgentAction[] {
    const first = targets[0];
    if (!first) return [];
    return (this.byRoot().get(first.root) ?? []).filter((a) =>
      first.milestone
        ? a.on === "milestone"
        : a.batch === "once" && targets.every((t) => matches(a, t)),
    );
  }

  /** Starts one agent with the user's own prompt, on the path of the agent actions. */
  async startPrompt(start: PromptStart): Promise<RunSummary | null> {
    const action: AgentAction = {
      id: "deliver-prompt",
      label: "Deliver",
      on: start.targets[0]?.milestone ? "milestone" : "issue",
      prompt: start.prompt,
      run: start.where === "worktree" ? "worktree" : "repoRoot",
      harness: start.harness || null,
      model: start.model || null,
      when: {
        level: [],
        label: [],
        noChildren: false,
        checks: null,
        conflicting: false,
        state: [],
        review: null,
      },
      batch: "once",
      source: "user",
    };
    const planFor = (): Promise<Launch[]> =>
      this.bridge.invoke<Launch[]>("agent_prompt_plan", { start: promptRequest(start) });
    const where = start.where === "worktree" ? "worktree" : "root";
    return this.launch(action, start.targets, where, planFor, false, start.base);
  }

  /** The common path of every start: plan, start gate, space or worktree, agent and run badge. */
  private async launch(
    action: AgentAction,
    targets: readonly ActionTarget[],
    where: RunWhere,
    planFor: (items: readonly ActionTarget[], log?: string) => Promise<Launch[]>,
    diffOnly: boolean,
    base = "",
  ): Promise<RunSummary | null> {
    const first = targets[0];
    if (!first) return null;
    let launches: Launch[];
    try {
      launches = await planFor(targets);
    } catch (err) {
      this.spaces.notify(`${action.label}: ${text(err)}`, "error");
      return null;
    }
    // One question for all launches, before any worktree, space or terminal (#1804).
    if (!(await this.gate.confirm(launches.map((l) => ({ program: l.kind, args: l.args })))))
      return null;
    // `each` has one launch per target, `once` one for all of them.
    const groups =
      launches.length === targets.length && action.batch !== "once"
        ? launches.map((launch, i) => ({ launch, targets: [targets[i]] }))
        : launches.map((launch) => ({ launch, targets: [...targets] }));
    if (where === "worktree") return this.runInWorktrees(action, first.root, groups, planFor, base);
    let summary: RunSummary | null = null;
    const after = async (outcome: SpaceOutcome): Promise<void> => {
      summary = await this.startAll(action, first.root, outcome.space_id, groups, diffOnly);
      await this.store.refresh();
      this.spaces.notify(summaryText(action.label, summary, first.milestone));
    };
    const outcome = await this.spaces.create(first.root, "", null, null, after);
    if (outcome) return summary;
    // Held for the trust question: the answer creates the space, then `after` starts the agents.
    if (this.spaces.trust()) return null;
    this.spaces.fail(`${action.label}: ${this.spaces.error() ?? "the space was not created"}`);
    return null;
  }

  /**
   * The task worktree of an issue, the PR worktree or, for a milestone, the worktree of the branch
   * `deliver/<slug of the title>` from `base`; throws with the reason.
   */
  private async worktreePath(root: string, target: ActionTarget, base: string): Promise<string> {
    if (target.milestone) {
      const wt = await this.bridge.invoke<{ path: string }>("branch_worktree", {
        repoDir: root,
        branch: `deliver/${milestoneSlug(target.milestone)}`,
        base: base ? `origin/${base}` : null,
      });
      return wt.path;
    }
    if (target.kind === "pr") {
      const wt = await this.bridge.invoke<{ path: string }>("pr_worktree", {
        repoDir: root,
        nr: target.number,
        headRef: target.branch,
      });
      return wt.path;
    }
    const modes = await this.bridge.invoke<TaskModes>("get_task_modes", { dir: root });
    const mode = (modes?.modes ?? []).find((m) => m.worktree);
    if (!mode) throw new Error("no task mode with a worktree is configured");
    const wt = await this.bridge.invoke<{ path: string }>("task_worktree", {
      repoDir: root,
      issue: { nr: target.number, title: target.title, url: target.url },
      mode: mode.name,
    });
    return wt.path;
  }

  /**
   * Per group (one after the other): worktree, then the space on it, then the agent. A failed
   * step is named in the reason and a failed worktree creates no space.
   */
  private async runInWorktrees(
    action: AgentAction,
    root: string,
    groups: { launch: Launch; targets: ActionTarget[] }[],
    planFor: (items: readonly ActionTarget[], log?: string) => Promise<Launch[]>,
    base: string,
  ): Promise<RunSummary | null> {
    const summary: RunSummary = { started: [], failed: [] };
    let detached = false;
    for (const [i, group] of groups.entries()) {
      const nrs = group.targets.map((t) => t.number);
      const fail = (step: string, err: unknown): void => {
        summary.failed.push({ numbers: nrs, reason: `${step} failed: ${text(err)}` });
      };
      let path: string;
      try {
        path = await this.worktreePath(root, group.targets[0], base);
      } catch (err) {
        fail("worktree", err);
        continue;
      }
      if (usesLog(action)) {
        // The failed logs go into a file of the worktree; the prompt points to it.
        try {
          const target = group.targets[0];
          const log = await this.bridge.invoke<string>("github_pr_ci_log", {
            root,
            number: target.number,
            worktree: path,
          });
          const [launch] = await planFor(group.targets, log);
          group.launch = launch;
        } catch (err) {
          fail("logs", err);
          continue;
        }
      }
      const after = async (outcome: SpaceOutcome): Promise<void> => {
        try {
          await this.startIn(action, group, path, outcome);
          summary.started.push(...nrs);
        } catch (err) {
          fail("agent", err);
        }
        // After the trust answer nobody else reports: this group does.
        if (detached) {
          await this.store.refresh();
          this.spaces.notify(
            summaryText(
              action.label,
              {
                started: summary.started.filter((n) => nrs.includes(n)),
                failed: summary.failed.filter((f) => f.numbers === nrs),
              },
              group.targets[0].milestone,
            ),
          );
        }
      };
      const outcome = await this.spaces.create(
        path,
        worktreeLabel(group.targets[0]),
        null,
        null,
        after,
      );
      if (outcome) continue;
      if (this.spaces.trust()) {
        detached = true;
        for (const rest of groups.slice(i + 1)) {
          summary.failed.push({
            numbers: rest.targets.map((t) => t.number),
            reason: "not started: waiting for the trust answer",
          });
        }
        break;
      }
      fail("space", this.spaces.error() ?? "the space was not created");
    }
    if (detached) {
      this.spaces.notify(
        summary.failed.length
          ? summaryText(action.label, summary, groups[0]?.targets[0].milestone)
          : `${action.label}: waiting for the trust answer`,
      );
      return null;
    }
    await this.store.refresh();
    this.spaces.notify(summaryText(action.label, summary, groups[0]?.targets[0].milestone));
    return summary;
  }

  /** The agent in the root pane of a new space, else in a new tab of the existing one. */
  private async startIn(
    action: AgentAction,
    group: { launch: Launch; targets: ActionTarget[] },
    path: string,
    outcome: SpaceOutcome,
  ): Promise<void> {
    let paneId: string | null | undefined = outcome.created
      ? spaceRoot(this.store.snapshot(), outcome.space_id)?.terminal_id
      : null;
    paneId ??= await this.bridge.invoke<string | null>("terminal_create", {
      spaceId: outcome.space_id,
      cwd: path,
    });
    if (!paneId) throw new Error("the terminal tab was not created");
    await this.bridge.invoke("agent_start", {
      terminalId: paneId,
      kind: group.launch.kind,
      name: `${action.label} ${numbers(group.targets).replaceAll(",", "")}`,
      args: group.launch.args,
    });
    this.record(paneId, action, group.targets);
  }

  /** Remembers the pane of a started agent so the rows of its targets show the run. */
  private record(paneId: string, action: AgentAction, targets: readonly ActionTarget[]): void {
    // A milestone has no rows to badge.
    if (targets[0].milestone) return;
    this.runs.add({
      paneId,
      repo: targets[0].repo,
      numbers: targets.map((t) => t.number),
      actionId: action.id,
      label: action.label,
    });
  }

  private async startAll(
    action: AgentAction,
    root: string,
    workspaceId: string,
    groups: { launch: Launch; targets: ActionTarget[] }[],
    diffOnly = false,
  ): Promise<RunSummary> {
    const results = await Promise.allSettled(
      groups.map(async ({ launch, targets }) => {
        const paneId = await this.bridge.invoke<string | null>("terminal_create", {
          spaceId: workspaceId,
          cwd: root,
        });
        if (!paneId) throw new Error("the terminal tab was not created");
        await this.bridge.invoke("agent_start", {
          terminalId: paneId,
          kind: launch.kind,
          name: `${diffOnly ? "review" : action.label} ${numbers(targets).replaceAll(",", "")}`,
          args: launch.args,
        });
        this.record(paneId, action, targets);
      }),
    );
    const summary: RunSummary = { started: [], failed: [] };
    results.forEach((r, i) => {
      const nrs = groups[i].targets.map((t) => t.number);
      if (r.status === "fulfilled") summary.started.push(...nrs);
      else summary.failed.push({ numbers: nrs, reason: text(r.reason) });
    });
    return summary;
  }
}
