import { Injectable, inject } from "@angular/core";
import { splitId } from "./snapshot";
import { SpacesStore } from "./spaces-store";
import { Machines } from "./machines";
import { RemoteSpaces } from "./remote-spaces";
import { ResultDialog } from "./result-dialog";
import { SpaceActions } from "./space-actions";
import { TaskLog } from "./task-log";
import { TauriBridge } from "./tauri";
import { UiState } from "./ui-state";
import { multiRepos, type SpaceRepo } from "./space-repos";

/** A worktree the cleanup removed (`Removed` of `worktree_cleanup.rs`). */
export interface CleanupRemoved {
  path: string;
  branch: string;
  pr: number;
  branchDeleted: boolean;
  note: string | null;
}

/**
 * A worktree the cleanup left (`Left` of `worktree_cleanup.rs`). A detached one has an empty
 * `branch` and `command` and `pr` 0.
 */
export interface CleanupLeft {
  path: string;
  branch: string;
  pr: number;
  reason: string;
  command: string;
}

/** What `task_cleanup` returns. */
export interface CleanupReport {
  removed: CleanupRemoved[];
  left: CleanupLeft[];
  /** The project has a teardown but is not trusted: nothing was removed. */
  teardownUntrusted?: boolean;
}

/** Where a cleanup runs: this Mac (`null`) or a connected machine by name (#284). */
export type CleanupTarget = string | null;

/** The name of a target in the messages. */
export const targetName = (target: CleanupTarget): string => target ?? "This Mac";

/** ` on <machine>` after the action's name, nothing for this Mac. */
const onText = (target: CleanupTarget): string => (target === null ? "" : ` on ${target}`);

/** `<n> removed, <m> left` of one report. */
const counts = (report: CleanupReport): string =>
  `${report.removed.length} removed, ${report.left.length} left`;

/** The result notification: `<n> removed, <m> left`, `on <machine>` for a machine's report. */
export function cleanupSummary(report: CleanupReport, target: CleanupTarget = null): string {
  return `Clean up merged tasks${onText(target)}: ${counts(report)}`;
}

/**
 * The lines for the Log tab: the summary, kept branches, and each left worktree with its reason and,
 * when it has one, its command.
 */
export function cleanupLog(
  report: CleanupReport,
  target: CleanupTarget = null,
): { text: string; detail?: boolean }[] {
  const on = onText(target);
  const lines: { text: string; detail?: boolean }[] = [{ text: cleanupSummary(report, target) }];
  for (const r of report.removed) {
    if (r.note) lines.push({ text: `Removed ${r.path}${on} (PR #${r.pr}); ${r.note}` });
  }
  for (const l of report.left) {
    const what = l.branch ? ` (${l.branch}, PR #${l.pr})` : "";
    lines.push({ text: `Left ${l.path}${on}${what}: ${l.reason}` });
    if (l.command) lines.push({ text: `Remove it by hand${on}: ${l.command}`, detail: true });
  }
  return lines;
}

/** The outcome of one target: its report, or why it failed. */
export type TargetOutcome =
  | { target: CleanupTarget; report: CleanupReport }
  | { target: CleanupTarget; error: string };

/**
 * The one notification of a run: one `<machine> <n> removed, <m> left` (or `<machine> failed:
 * <reason>`) per target when the run had a machine (`named`), else the text of this Mac alone.
 */
export function runSummary(outcomes: readonly TargetOutcome[], named: boolean): string {
  if (!named && outcomes.length === 1) {
    const only = outcomes[0];
    return "report" in only
      ? cleanupSummary(only.report)
      : `Clean up merged tasks failed: ${only.error}`;
  }
  const parts = outcomes.map((o) =>
    "report" in o
      ? `${targetName(o.target)} ${counts(o.report)}`
      : `${targetName(o.target)} failed: ${o.error}`,
  );
  return `Clean up merged tasks: ${parts.join("; ")}`;
}

/** The id of `focusedSpace` on `target`: a qualified id belongs to its machine only. */
function focusedOn(focusedSpace: string | null, target: CleanupTarget): string | null {
  if (focusedSpace === null) return null;
  const { machine, id } = splitId(focusedSpace);
  return (machine ?? null) === target ? id : null;
}

const reasonOf = (err: unknown): string =>
  String(err && typeof err === "object" && "message" in err ? err.message : err);

/**
 * "Clean up merged tasks": removes the worktrees, spaces and local branches of the repository
 * whose pull request is merged (`task_cleanup`, see `worktree_cleanup.rs` for what is never touched), on
 * this Mac and on every connected machine (`machine_task_cleanup`, #284: the merged pull requests
 * come from the local `gh`, the git work runs on the machine's server in its clone). A user
 * action only; the result is one notice with a part per machine, the details are in the Log tab
 * of the bottom panel.
 */
@Injectable({ providedIn: "root" })
export class TaskCleanup {
  private readonly bridge = inject(TauriBridge);
  private readonly spaces = inject(SpaceActions);
  private readonly store = inject(SpacesStore);
  private readonly log = inject(TaskLog);
  private readonly ui = inject(UiState);
  private readonly dialog = inject(ResultDialog);
  private readonly machines = inject(Machines);
  private readonly remote = inject(RemoteSpaces);
  private readonly folder = inject(TaskFolderCleanup);

  /**
   * Cleans up the repository at `dir` (a local clone) on this Mac and the connected machines, or
   * only on `only`; `focusedSpace` (an id of the merged snapshot) is never touched. Resolves to
   * the outcome per target.
   */
  async run(
    dir: string,
    focusedSpace: string | null,
    skipTeardown = false,
    only?: readonly CleanupTarget[],
  ): Promise<TargetOutcome[]> {
    const connected = this.machines
      .machines()
      .filter((m) => m.state === "connected")
      .map((m) => m.name);
    const targets = only ?? [null, ...connected];
    const outcomes = await Promise.all(
      targets.map((target) => this.runOn(target, dir, focusedSpace, skipTeardown)),
    );
    const untrusted = outcomes.filter((o) => "report" in o && o.report.teardownUntrusted);
    const done = outcomes.filter((o) => !("report" in o && o.report.teardownUntrusted));
    if (done.length > 0) {
      for (const o of done) {
        if ("report" in o) this.log.add(cleanupLog(o.report, o.target));
        else
          this.log.add([{ text: `Clean up merged tasks${onText(o.target)} failed: ${o.error}` }]);
      }
      if (done.some((o) => "report" in o && o.report.left.length > 0))
        this.ui.selectPanelTab("log");
      this.spaces.notify(
        runSummary(
          done,
          targets.some((t) => t !== null),
        ),
      );
    }
    if (untrusted.length > 0) {
      const names = untrusted.map((o) => targetName(o.target)).join(", ");
      this.dialog.show({
        title: "Clean up merged tasks",
        summary: `The project file has a teardown command but is not trusted (${names}), so it cannot run. Nothing was removed there. Remove the merged worktrees without running the teardown?`,
        text: "",
        action: {
          label: "Remove without teardown",
          run: () =>
            void this.run(
              dir,
              focusedSpace,
              true,
              untrusted.map((o) => o.target),
            ),
        },
      });
    }
    return outcomes;
  }

  /**
   * The menu entry and the palette for the space `spaceId` (`null`: none focused): a local
   * multi-repo space asks to clean up its task (#1440), any other cleans up the repository `dir`.
   */
  forSpace(spaceId: string | null, dir: string | undefined, focused = spaceId): void {
    if (this.folder.task(spaceId)) void this.folder.ask(spaceId as string);
    else if (dir) void this.run(dir, focused);
    else this.spaces.notify("Clean up merged tasks: the active pane is not in a repository");
  }

  /** One target: its report, after which its spaces are read again; a failure is its reason. */
  private async runOn(
    target: CleanupTarget,
    dir: string,
    focusedSpace: string | null,
    skipTeardown: boolean,
  ): Promise<TargetOutcome> {
    const focused = focusedOn(focusedSpace, target);
    try {
      const report =
        target === null
          ? await this.bridge.invoke<CleanupReport>("task_cleanup", {
              dir,
              focusedSpace: focused,
              skipTeardown,
            })
          : await this.bridge.invoke<CleanupReport>("machine_task_cleanup", {
              name: target,
              dir,
              focusedSpace: focused,
              skipTeardown,
            });
      if (!report.teardownUntrusted) {
        if (target === null) await this.store.refresh();
        else await this.remote.refresh(target);
      }
      return { target, report };
    } catch (err) {
      return { target, error: reasonOf(err) };
    }
  }
}

// ---------------------------------------------------------------------------------------------
// A multi-repo task (#1440, ADR 0029): cleaned up as a whole, after a dialog that lists each
// repository's state. `multi_task_cleanup.rs` checks every repository before it removes anything.
// ---------------------------------------------------------------------------------------------

/** One repository of `multi_task_cleanup_plan` (`RepoState` of `multi_task_cleanup.rs`). */
export interface TaskRepoState {
  owner: string;
  repo: string;
  path: string;
  branch: string;
  merged: number | null;
  mergeError: string | null;
  unpushed: number;
  teardown: "none" | "run" | "untrusted" | "sandboxed";
  gone: boolean;
  blocked: string | null;
}

/** What `multi_task_cleanup_plan` returns. */
export interface TaskCleanupPlan {
  folder: string;
  repos: TaskRepoState[];
  blocked: string | null;
  spaces: string[];
}

/** The confirmations the dialog gives (`Confirmed` of `multi_task_cleanup.rs`). */
export interface TaskConfirmed {
  unmerged: boolean;
  unpushed: boolean;
  skipTeardown: boolean;
}

/** What `multi_task_cleanup` returns. */
export interface TaskCleanupReport {
  removed: boolean;
  reason: string | null;
  repos: { owner: string; repo: string; path: string; removed: boolean; note: string | null }[];
  plan: TaskCleanupPlan;
}

/** The task's name in the messages: the last segment of its folder. */
const taskName = (folder: string): string =>
  folder
    .replace(/[/\\]+$/, "")
    .split(/[/\\]/)
    .pop() ?? folder;

/** The state of one repository as the dialog lists it. */
export function repoStateText(r: TaskRepoState): string {
  if (r.blocked) return `stays: ${r.blocked}`;
  if (r.gone) return "worktree already gone";
  const parts = [
    r.merged !== null
      ? `merged (PR #${r.merged})`
      : r.mergeError
        ? `merge state unknown: ${r.mergeError}`
        : "not merged",
  ];
  if (r.unpushed > 0) parts.push(`${r.unpushed} commit(s) on no remote branch; the branch stays`);
  if (r.teardown === "run") parts.push("teardown runs first");
  if (r.teardown === "untrusted") parts.push("teardown not trusted, skipped");
  if (r.teardown === "sandboxed")
    parts.push("teardown skipped, a sandboxed agent could change its files");
  return parts.join("; ");
}

/** Why nothing can be removed, or `null`. */
function planBlocked(plan: TaskCleanupPlan): string | null {
  if (plan.blocked) return plan.blocked;
  const repo = plan.repos.find((r) => r.blocked);
  return repo ? `${repo.owner}/${repo.repo}: ${repo.blocked}` : null;
}

/** The confirmations the plan needs: what removing it would accept. */
export function neededConfirmations(plan: TaskCleanupPlan): TaskConfirmed {
  const live = plan.repos.filter((r) => !r.gone);
  return {
    unmerged: live.some((r) => r.merged === null),
    unpushed: live.some((r) => r.unpushed > 0),
    skipTeardown: live.some((r) => r.teardown === "untrusted" || r.teardown === "sandboxed"),
  };
}

/** The sentence above the list of repositories. */
export function taskCleanupQuestion(plan: TaskCleanupPlan): string {
  const blocked = planBlocked(plan);
  if (blocked) return `Nothing is removed: ${blocked}.`;
  const need = neededConfirmations(plan);
  const accepts = [
    need.unmerged ? "the branch is not merged in every repository" : "",
    need.unpushed ? "commits on no remote branch stay only on their kept branch" : "",
    need.skipTeardown ? "a teardown marked as skipped does not run" : "",
  ].filter(Boolean);
  const what = `Removes the worktree of each repository and the task folder ${plan.folder}, and closes the task's space.`;
  return accepts.length > 0 ? `${what} Note: ${accepts.join("; ")}.` : what;
}

/** The notice after a cleanup of the task. */
export function taskCleanupSummary(report: TaskCleanupReport): string {
  const name = taskName(report.plan.folder);
  return report.removed
    ? `Clean up task ${name}: removed`
    : `Clean up task ${name}: kept, ${report.reason ?? "unknown reason"}`;
}

/** The lines for the Log tab: the summary and each repository with its note. */
export function taskCleanupLog(report: TaskCleanupReport): { text: string; detail?: boolean }[] {
  return [
    { text: taskCleanupSummary(report) },
    ...report.repos.map((r) => ({
      text: `${r.removed ? "Removed" : "Kept"} ${r.path} (${r.owner}/${r.repo})${r.note ? `: ${r.note}` : ""}`,
      detail: true,
    })),
  ];
}

/**
 * "Clean up task…" of a multi-repo space on this Mac: reads the state of each repository, shows
 * it in the dialog and, on the user's choice, removes the task as a whole with the confirmations
 * the dialog showed. The backend reads every rule again and removes nothing when one fails.
 */
@Injectable({ providedIn: "root" })
export class TaskFolderCleanup {
  private readonly bridge = inject(TauriBridge);
  private readonly spaces = inject(SpaceActions);
  private readonly store = inject(SpacesStore);
  private readonly log = inject(TaskLog);
  private readonly ui = inject(UiState);
  private readonly dialog = inject(ResultDialog);

  /** The local multi-repo space `spaceId` with its folder and repositories, else `undefined`. */
  task(spaceId: string | null): { folder: string; repos: readonly SpaceRepo[] } | undefined {
    const space = this.store.snapshot().spaces.find((s) => s.space_id === spaceId);
    const repos = multiRepos(space);
    return space?.cwd && repos ? { folder: space.cwd, repos } : undefined;
  }

  /** Opens the dialog for the task of `spaceId`; resolves once it is shown (or failed). */
  async ask(spaceId: string): Promise<void> {
    const task = this.task(spaceId);
    if (!task) {
      this.spaces.notify("Clean up task: the space is not a multi-repo task on this Mac", "error");
      return;
    }
    let plan: TaskCleanupPlan;
    try {
      plan = await this.bridge.invoke<TaskCleanupPlan>("multi_task_cleanup_plan", {
        folder: task.folder,
        repos: task.repos,
      });
    } catch (err) {
      this.spaces.notify(`Clean up task failed: ${reasonOf(err)}`, "error");
      return;
    }
    const blocked = planBlocked(plan) !== null;
    const need = neededConfirmations(plan);
    const confirm = need.unmerged || need.unpushed || need.skipTeardown;
    this.dialog.show({
      title: `Clean up task ${taskName(plan.folder)}`,
      summary: taskCleanupQuestion(plan),
      text: "",
      rows: plan.repos.map((r) => ({
        label: `${r.owner}/${r.repo} (${r.branch})`,
        detail: repoStateText(r),
      })),
      ...(blocked
        ? {}
        : {
            cancelDefault: true,
            action: {
              label: confirm ? "Remove anyway" : "Remove task",
              run: () => void this.remove(task.folder, task.repos, need),
            },
          }),
    });
  }

  /** Removes the task with `confirmed`; notifies, logs and reads the spaces again. */
  async remove(
    folder: string,
    repos: readonly SpaceRepo[],
    confirmed: TaskConfirmed,
  ): Promise<TaskCleanupReport | null> {
    try {
      const report = await this.bridge.invoke<TaskCleanupReport>("multi_task_cleanup", {
        folder,
        repos,
        confirmed,
      });
      this.log.add(taskCleanupLog(report));
      if (!report.removed) this.ui.selectPanelTab("log");
      this.spaces.notify(taskCleanupSummary(report), report.removed ? "success" : "error");
      await this.store.refresh();
      return report;
    } catch (err) {
      const text = `Clean up task ${taskName(folder)} failed: ${reasonOf(err)}`;
      this.log.add([{ text }]);
      this.spaces.notify(text, "error");
      return null;
    }
  }
}
