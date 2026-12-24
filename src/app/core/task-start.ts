import { Injectable, inject, signal } from "@angular/core";
import { stepsAt, type SpaceStep } from "./task-steps";
import { TaskPicker, type TaskChoice } from "../task-dialog/task-picker";
import { SpacesStore } from "./spaces-store";
import { qualifyId } from "./snapshot";
import { spaceIssue, type SpaceIssue } from "./space-issue";
import type { SpaceRepo } from "./space-repos";
import { RemoteSpaces } from "./remote-spaces";
import { SpaceActions, type SpaceOutcome } from "./space-actions";
import { TauriBridge } from "./tauri";
import { StartGate, programOf } from "./start-gate";

/** The steps of starting a task; a failure names the one that failed. */
export type TaskStep = "mode" | "clone" | "worktree" | "space" | "tab";

const STEP_NAMES: Record<TaskStep, string> = {
  mode: "task mode",
  clone: "clone",
  worktree: "git worktree",
  space: "space",
  tab: "terminal tab",
};

/** What `task_plan` returns (`Plan` of `task_start.rs`). */
export interface TaskPlan {
  worktree: boolean;
  command: string;
  /** The expanded argv of the mode; empty for a deprecated string command. */
  argv?: string[];
  label: string;
  tab: string;
}

/** What `task_worktree` returns. */
export interface TaskWorktree {
  path: string;
  branch: string;
  created: boolean;
}

/** What the multi-repo dialog asks for: one branch over the repositories, a base each, an issue. */
export interface MultiTaskInput {
  branch: string;
  /** `owner/repo` with the base to branch from; an empty base is the repository's default branch. */
  repos: { repo: string; base: string }[];
  /** The linked issue's number, none when blank. */
  issue: number | null;
}

/** What `multi_task_worktrees` returns (`Created` of `multi_task.rs`), the part the app reads. */
interface MultiTaskCreated {
  record: { name: string; folder: string; branch: string; repos: SpaceRepo[] };
}

/** An item from a link that "Open" starts (the checked parts of `Preview` in `item_preview.rs`). */
export interface ItemStart {
  /** The clone of the repository. */
  dir: string;
  /** The label of the new space. */
  label: string;
  issue: { number: number; title: string; url: string };
  pull: { number: number; branch: string } | null;
  start: {
    /** The task mode that makes the worktree of an issue; not used with a pull request. */
    mode: string | null;
    argv: string[];
    command: string;
  };
}

/**
 * The task worktree of issue `nr` among `worktrees`: the one on a branch `<type>/<nr>-…`, the
 * default branch template of a task mode.
 */
export function taskWorktreeOf<T extends { branch: string | null }>(
  worktrees: readonly T[],
  nr: number,
): T | null {
  const pattern = new RegExp(`^[^/]+/${nr}-`);
  return worktrees.find((w) => w.branch !== null && pattern.test(w.branch)) ?? null;
}

/** The environment of a task's terminals: the issue number and the branch of its worktree. */
export function taskEnv(issue: number, branch: string | undefined): Record<string, string> {
  return {
    POIMEN_ISSUE: String(issue),
    ...(branch ? { POIMEN_BRANCH: branch } : {}),
  };
}

/** The message of a failed step: names the step and gives the reason. */
export function stepFailure(step: TaskStep, reason: unknown): string {
  const text =
    reason && typeof reason === "object" && "message" in reason
      ? String((reason as { message: unknown }).message)
      : String(reason);
  return `Start task: ${STEP_NAMES[step]} failed: ${text}`;
}

/** The message of a failed step of a task on `machine`: names the machine and the step. */
export function remoteStepFailure(machine: string, step: TaskStep, reason: unknown): string {
  return stepFailure(step, reason).replace("Start task:", `Start task on ${machine}:`);
}

/**
 * Starts a task end to end: the picker, then for a mode with a worktree the worktree and a space
 * on it that runs the mode's command in its root pane (an existing space is only focused), else a
 * tab with the command in the space of the repository. A failed step shows a notice naming it and
 * stops: a failed worktree creates no space.
 */
@Injectable({ providedIn: "root" })
export class TaskStarter {
  private readonly bridge = inject(TauriBridge);
  private readonly picker = inject(TaskPicker);
  private readonly spaces = inject(SpaceActions);
  private readonly store = inject(SpacesStore);
  private readonly remote = inject(RemoteSpaces);
  private readonly gate = inject(StartGate);
  private readonly _steps = signal<SpaceStep[] | null>(null);
  /** The steps of the space with a worktree being created (current one marked), else null. */
  readonly steps = this._steps.asReadonly();

  private readonly _multi = signal<string[] | null>(null);
  /** The repositories (`owner/repo`) preselected in the open multi-repo dialog, else null. */
  readonly multi = this._multi.asReadonly();

  /** Opens "Start multi-repo task…" with `repos` (`owner/repo`) already listed. */
  openMulti(repos: readonly string[] = []): void {
    this._multi.set([...repos]);
  }

  closeMulti(): void {
    this._multi.set(null);
  }

  /**
   * Starts a multi-repo task (ADR 0029): the core command makes the task folder with one worktree
   * per repository (it rolls everything back when one fails), then one space opens on the folder.
   * Resolves to `null` on success, else to the message naming the failed repository.
   */
  async startMulti(input: MultiTaskInput): Promise<string | null> {
    const branch = input.branch.trim();
    let created: MultiTaskCreated;
    try {
      created = await this.bridge.invoke<MultiTaskCreated>("multi_task_worktrees", {
        name: branch,
        branch,
        repos: input.repos.map(({ repo, base }) => {
          const [owner, name] = repo.split("/");
          return { owner, repo: name, base: base.trim() || null };
        }),
      });
    } catch (err) {
      return stepFailure("worktree", err).replace("Start task:", "Start multi-repo task:");
    }
    const { record } = created;
    const issue =
      input.issue === null
        ? undefined
        : await spaceIssue(this.bridge, record.repos[0]?.path ?? record.folder, {
            nr: input.issue,
            url: "",
          });
    const outcome = await this.spaces.create(
      record.folder,
      record.name,
      null,
      null,
      undefined,
      input.issue === null ? undefined : taskEnv(input.issue, record.branch),
      issue,
      true,
      record.repos,
    );
    // Held for the trust question: the answer creates the space.
    if (outcome || this.spaces.trust()) return null;
    return stepFailure("space", this.spaces.error() ?? "the space was not created").replace(
      "Start task:",
      "Start multi-repo task:",
    );
  }

  /** Opens the picker for the repository at `dir` (issue `preselect` highlighted); resolves to whether a task was started. */
  async start(dir: string, preselect?: number): Promise<boolean> {
    const choice = await this.picker.open(dir, preselect);
    return choice ? this.run(dir, choice) : false;
  }

  /**
   * A space on the worktree of `branch` without an issue ("New worktree space…"): the worktree
   * (new from `base`, empty for the default base), then the space as for a task. Resolves to
   * `null`, or to the message naming the failed step; nothing is created after it.
   */
  async fromBranch(dir: string, branch: string, base: string): Promise<string | null> {
    const failure = (step: TaskStep, reason: unknown) =>
      stepFailure(step, reason).replace("Start task:", "New worktree space:");
    this._steps.set(stepsAt("worktree"));
    try {
      let worktree: TaskWorktree;
      try {
        worktree = await this.bridge.invoke<TaskWorktree>("branch_worktree", {
          repoDir: dir,
          branch,
          base: base || null,
        });
      } catch (err) {
        return failure("worktree", err);
      }
      this._steps.set(stepsAt("setup"));
      const outcome = await this.spaces.create(worktree.path, "", null, null, undefined, {
        POIMEN_BRANCH: worktree.branch,
      });
      // Held for the trust question: the answer creates the space.
      if (outcome || this.spaces.trust()) return null;
      return failure("space", this.spaces.error() ?? "the space was not created");
    } finally {
      this._steps.set(null);
    }
  }

  /**
   * Opens an item from a link after the user's click: the worktree of its pull request, else the
   * task worktree of its issue, then a space on it with the agent in its root pane. An existing
   * space is only focused. A failed step names itself and nothing is created after it.
   */
  async openItem(item: ItemStart): Promise<boolean> {
    const { start, issue } = item;
    // Before the worktree or space: a cancel leaves nothing behind (#1804).
    if (!(await this.gate.confirm([{ program: start.argv[0], args: start.argv.slice(1) }])))
      return false;
    const fail = (step: TaskStep, reason: unknown): false => {
      this.spaces.fail(stepFailure(step, reason).replace("Start task:", "Open item:"));
      return false;
    };
    this._steps.set(stepsAt("worktree"));
    try {
      let worktree: { path: string; branch: string | null };
      try {
        worktree = await this.itemWorktree(item);
      } catch (err) {
        return fail("worktree", err);
      }
      this._steps.set(stepsAt("setup"));
      const outcome = await this.spaces.create(
        worktree.path,
        item.label,
        null,
        start.command,
        undefined,
        taskEnv(issue.number, worktree.branch ?? undefined),
        { number: issue.number, url: issue.url },
        true,
      );
      // Held for the trust question: the answer creates the space with the same command.
      if (outcome || this.spaces.trust()) return true;
      return fail("space", this.spaces.error() ?? "the space was not created");
    } finally {
      this._steps.set(null);
    }
  }

  private async itemWorktree(item: ItemStart): Promise<{ path: string; branch: string | null }> {
    const { dir: repoDir, issue, pull } = item;
    if (pull) {
      return this.bridge.invoke<TaskWorktree>("pr_worktree", {
        repoDir,
        nr: pull.number,
        headRef: pull.branch,
      });
    }
    const worktrees = await this.bridge.invoke<{ path: string; branch: string | null }[]>(
      "worktree_branches",
      { dir: repoDir },
    );
    return (
      taskWorktreeOf(worktrees, issue.number) ??
      (await this.bridge.invoke<TaskWorktree>("task_worktree", {
        repoDir,
        issue: { nr: issue.number, title: issue.title, url: issue.url },
        mode: item.start.mode,
      }))
    );
  }

  /** Runs the steps for a choice already made. */
  async run(dir: string, choice: TaskChoice): Promise<boolean> {
    const issue = {
      nr: choice.number,
      title: choice.title ?? "",
      url: choice.url ?? "",
    };
    let plan: TaskPlan;
    try {
      plan = await this.bridge.invoke<TaskPlan>("task_plan", {
        repoDir: dir,
        issue,
        mode: choice.mode,
        // Its shell reads the command.
        ...(choice.machine ? { machine: choice.machine } : {}),
      });
    } catch (err) {
      return this.fail("mode", err);
    }
    // Before the clone, worktree or space: a cancel leaves nothing behind (#1804).
    const program = plan.argv?.[0] ?? programOf(plan.command);
    const args = plan.argv?.slice(1);
    const command = plan.argv?.length ? undefined : plan.command;
    const start = { program, args, command, machine: choice.machine };
    if (!(await this.gate.confirm([start]))) return false;
    const linked = await spaceIssue(this.bridge, dir, issue);
    if (choice.machine) {
      return this.onMachine(choice.machine, dir, issue, choice.mode, plan, linked);
    }
    if (plan.worktree) return this.inWorktree(dir, issue, choice.mode, plan, linked);
    return this.inTab(dir, plan, linked);
  }

  /**
   * The task on a machine: its clone (`repo.ensure`), then the worktree of a mode with one (else
   * the clone root), then the space (an existing one is only focused) and, without a worktree, the
   * tab with the command. Every step runs on the machine's server; a failed step names the
   * machine and creates nothing after it. The issue list stays local (`dir` is the local clone).
   */
  private async onMachine(
    machine: string,
    dir: string,
    issue: { nr: number; title: string; url: string },
    mode: string,
    plan: TaskPlan,
    linked: SpaceIssue | undefined,
  ): Promise<boolean> {
    const fail = (step: TaskStep, reason: unknown): false => {
      this.spaces.fail(remoteStepFailure(machine, step, reason));
      return false;
    };
    let cwd: string;
    try {
      const repo = await this.bridge.invoke<{
        owner: string;
        name: string;
      } | null>("github_repo", {
        dir,
      });
      if (!repo) throw new Error("the repository has no GitHub origin to clone from");
      const ensured = await this.bridge.invoke<{ path: string }>("machine_repo_ensure", {
        name: machine,
        owner: repo.owner,
        repo: repo.name,
      });
      cwd = ensured.path;
    } catch (err) {
      return fail("clone", err);
    }
    let branch: string | undefined;
    if (plan.worktree) {
      try {
        const worktree = await this.bridge.invoke<TaskWorktree>("machine_worktree_create", {
          name: machine,
          repoDir: cwd,
          issue,
          mode,
        });
        cwd = worktree.path;
        branch = worktree.branch;
      } catch (err) {
        return fail("worktree", err);
      }
    }
    let outcome: SpaceOutcome;
    try {
      outcome = await this.bridge.invoke<SpaceOutcome>("machine_create_space", {
        name: machine,
        cwd,
        label: plan.worktree ? plan.label : null,
        command: plan.worktree ? plan.command : null,
        ...(plan.worktree ? { env: taskEnv(issue.nr, branch) } : {}),
        ...(linked ? { issue: linked } : {}),
        // The space of a started task begins in the start lane of the board (#1605).
        start: true,
      });
    } catch (err) {
      return fail("space", err);
    }
    if (!plan.worktree) {
      try {
        await this.bridge.invoke("machine_task_tab", {
          name: machine,
          spaceId: outcome.space_id,
          dir: cwd,
          tab: plan.tab,
          command: plan.command,
        });
      } catch (err) {
        await this.remote.refresh(machine);
        return fail("tab", err);
      }
    }
    await this.remote.refresh(machine);
    if (!outcome.created) {
      const label = this.remote
        .snapshot()
        .spaces.find((s) => s.space_id === qualifyId(machine, outcome.space_id))?.label;
      this.spaces.notify(`Opened the existing space "${label ?? outcome.space_id}" on ${machine}.`);
    }
    return true;
  }

  private async inWorktree(
    dir: string,
    issue: { nr: number; title: string; url: string },
    mode: string,
    plan: TaskPlan,
    linked: SpaceIssue | undefined,
  ): Promise<boolean> {
    this._steps.set(stepsAt("worktree"));
    try {
      return await this.createInWorktree(dir, issue, mode, plan, linked);
    } finally {
      this._steps.set(null);
    }
  }

  private async createInWorktree(
    dir: string,
    issue: { nr: number; title: string; url: string },
    mode: string,
    plan: TaskPlan,
    linked: SpaceIssue | undefined,
  ): Promise<boolean> {
    let worktree: TaskWorktree;
    try {
      worktree = await this.bridge.invoke<TaskWorktree>("task_worktree", {
        repoDir: dir,
        issue,
        mode,
      });
    } catch (err) {
      return this.fail("worktree", err);
    }
    // One call creates the space, runs the project's setup and starts the agent's command.
    this._steps.set(stepsAt("setup"));
    const outcome = await this.spaces.create(
      worktree.path,
      plan.label,
      null,
      plan.command,
      undefined,
      taskEnv(issue.nr, worktree.branch),
      linked,
      true,
    );
    if (outcome) return true;
    // Held for the trust question: the answer creates the space with the same command.
    if (this.spaces.trust()) return true;
    return this.fail("space", this.spaces.error() ?? "the space was not created");
  }

  private async inTab(
    dir: string,
    plan: TaskPlan,
    linked: SpaceIssue | undefined,
  ): Promise<boolean> {
    // The tab is created by `after`, also when the trust answer creates the space later.
    let tabFailed = false;
    const after = async (outcome: SpaceOutcome): Promise<void> => {
      try {
        await this.bridge.invoke("task_tab", {
          spaceId: outcome.space_id,
          dir,
          name: plan.tab,
          command: plan.command,
        });
      } catch (err) {
        tabFailed = true;
        this.fail("tab", err);
        return;
      }
      await this.store.refresh();
    };
    const outcome = await this.spaces.create(dir, "", null, null, after, undefined, linked, true);
    if (outcome) return !tabFailed;
    // Held for the trust question: the answer creates the space, then the tab.
    if (this.spaces.trust()) return true;
    return this.fail("space", this.spaces.error() ?? "the space was not created");
  }

  private fail(step: TaskStep, reason: unknown): false {
    this.spaces.fail(stepFailure(step, reason));
    return false;
  }
}
