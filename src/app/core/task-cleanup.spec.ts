import { Injector } from "@angular/core";
import { lastToast, testMessages } from "../../testing/toasts";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SpacesStore } from "./spaces-store";
import { SpaceActions } from "./space-actions";
import { Machines } from "./machines";
import { RemoteSpaces } from "./remote-spaces";
import {
  TaskCleanup,
  TaskFolderCleanup,
  cleanupLog,
  cleanupSummary,
  neededConfirmations,
  repoStateText,
  runSummary,
  taskCleanupLog,
  taskCleanupQuestion,
  taskCleanupSummary,
  type CleanupReport,
  type TaskCleanupPlan,
  type TaskCleanupReport,
  type TaskRepoState,
} from "./task-cleanup";
import { ResultDialog } from "./result-dialog";
import { TaskLog } from "./task-log";
import { TauriBridge } from "./tauri";
import { tauri } from "./tauri.mock";
import { UI_STORAGE, UiState } from "./ui-state";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

const REPORT: CleanupReport = {
  removed: [
    { path: "/work/app-1", branch: "feat/1-a", pr: 11, branchDeleted: true, note: null },
    {
      path: "/work/app-2",
      branch: "feat/2-b",
      pr: 12,
      branchDeleted: false,
      note: "branch kept: 1 commit(s) on no remote branch",
    },
  ],
  left: [
    {
      path: "/work/app-3",
      branch: "feat/3-c",
      pr: 13,
      reason: "it has uncommitted or untracked changes",
      command: "git worktree remove '/work/app-3' && git branch -d 'feat/3-c'",
    },
  ],
};

describe("cleanup report text", () => {
  it("summarizes as '<n> removed, <m> left'", () => {
    expect(cleanupSummary(REPORT)).toBe("Clean up merged tasks: 2 removed, 1 left");
    expect(cleanupSummary({ removed: [], left: [] })).toBe(
      "Clean up merged tasks: 0 removed, 0 left",
    );
  });

  it("logs kept branches and every left worktree with reason and the command by hand", () => {
    expect(cleanupLog(REPORT)).toEqual([
      { text: "Clean up merged tasks: 2 removed, 1 left" },
      {
        text: "Removed /work/app-2 (PR #12); branch kept: 1 commit(s) on no remote branch",
      },
      {
        text: "Left /work/app-3 (feat/3-c, PR #13): it has uncommitted or untracked changes",
      },
      {
        text: "Remove it by hand: git worktree remove '/work/app-3' && git branch -d 'feat/3-c'",
        detail: true,
      },
    ]);
  });

  it("logs a detached worktree with its reason only", () => {
    const detached = {
      path: "/work/review",
      branch: "",
      pr: 0,
      reason: "kept: no branch, so no merged pull request can be matched",
      command: "",
    };
    expect(cleanupLog({ removed: [], left: [detached] }, "dev")).toEqual([
      { text: "Clean up merged tasks on dev: 0 removed, 1 left" },
      {
        text: "Left /work/review on dev: kept: no branch, so no merged pull request can be matched",
      },
    ]);
  });
});

/** A stand-in for `RemoteSpaces`, which needs a live app: records the machines read again. */
const remote = {
  refreshed: [] as string[],
  refresh: async (name: string): Promise<void> => {
    remote.refreshed.push(name);
  },
};

describe("cleanup text per machine", () => {
  it("names the machine in the summary and on every log line", () => {
    expect(cleanupSummary(REPORT, "dev")).toBe("Clean up merged tasks on dev: 2 removed, 1 left");
    expect(cleanupLog(REPORT, "dev").map((l) => l.text)).toEqual([
      "Clean up merged tasks on dev: 2 removed, 1 left",
      "Removed /work/app-2 on dev (PR #12); branch kept: 1 commit(s) on no remote branch",
      "Left /work/app-3 on dev (feat/3-c, PR #13): it has uncommitted or untracked changes",
      "Remove it by hand on dev: git worktree remove '/work/app-3' && git branch -d 'feat/3-c'",
    ]);
  });

  it("joins one '<machine> <n> removed, <m> left' per target, failures with their reason", () => {
    expect(
      runSummary(
        [
          { target: null, report: REPORT },
          { target: "dev", report: { removed: [], left: [] } },
          { target: "box", error: "box is not connected" },
        ],
        true,
      ),
    ).toBe(
      "Clean up merged tasks: This Mac 2 removed, 1 left; dev 0 removed, 0 left; box failed: box is not connected",
    );
    expect(runSummary([{ target: null, report: REPORT }], false)).toBe(
      "Clean up merged tasks: 2 removed, 1 left",
    );
  });
});

describe("TaskCleanup", () => {
  let cleanup: TaskCleanup;
  let log: TaskLog;
  let ui: UiState;
  let injector: Injector;

  beforeEach(() => {
    tauri.reset();
    remote.refreshed = [];
    tauri.answer("snapshot", () => ({ spaces: [], tabs: [], terminals: [] }));
    injector = Injector.create({
      providers: [
        testMessages(),
        { provide: UI_STORAGE, useValue: null },
        TauriBridge,
        SpacesStore,
        UiState,
        SpaceActions,
        TaskLog,
        ResultDialog,
        Machines,
        { provide: RemoteSpaces, useValue: remote },
        TaskCleanup,
        TaskFolderCleanup,
      ],
    });
    cleanup = injector.get(TaskCleanup);
    log = injector.get(TaskLog);
    ui = injector.get(UiState);
  });

  it("passes the repository and the focused space, then notifies and logs", async () => {
    tauri.answer("task_cleanup", () => REPORT);
    expect(await cleanup.run("/work/app", "w1")).toEqual([{ target: null, report: REPORT }]);
    expect(tauri.calls("task_cleanup")).toEqual([
      { dir: "/work/app", focusedSpace: "w1", skipTeardown: false },
    ]);
    expect(lastToast(injector)).toBe("Clean up merged tasks: 2 removed, 1 left");
    expect(log.lines().map((l) => l.text)).toHaveLength(4);
    expect(ui.panelTab()).toBe("log");
    expect(ui.panelOpen()).toBe(true);
  });

  it("asks before removing without teardown when the project is untrusted", async () => {
    const dialog = injector.get(ResultDialog);
    tauri.answer("task_cleanup", (args) =>
      (args as { skipTeardown: boolean }).skipTeardown
        ? REPORT
        : { removed: [], left: [], teardownUntrusted: true },
    );
    await cleanup.run("/work/app", "w1");
    expect(log.lines()).toHaveLength(0);
    expect(dialog.content()?.action?.label).toBe("Remove without teardown");
    dialog.runAction();
    await vi.waitFor(() => expect(tauri.calls("task_cleanup")).toHaveLength(2));
    expect(tauri.calls("task_cleanup")[1]).toMatchObject({ skipTeardown: true });
  });

  it("does not open the log when nothing was left", async () => {
    tauri.answer("task_cleanup", () => ({ removed: REPORT.removed, left: [] }));
    await cleanup.run("/work/app", null);
    expect(ui.panelOpen()).toBe(false);
    expect(lastToast(injector)).toBe("Clean up merged tasks: 2 removed, 0 left");
  });

  it("shows and logs a failure and resolves to null", async () => {
    tauri.answer("task_cleanup", () => {
      throw "gh is not installed";
    });
    expect(await cleanup.run("/work/app", null)).toEqual([
      { target: null, error: "gh is not installed" },
    ]);
    expect(lastToast(injector)).toBe("Clean up merged tasks failed: gh is not installed");
    expect(log.lines()[0].text).toBe("Clean up merged tasks failed: gh is not installed");
  });

  describe("with machines (#284)", () => {
    const DEV_REPORT: CleanupReport = {
      removed: [
        { path: "/srv/o/app-4", branch: "feat/4-d", pr: 14, branchDeleted: true, note: null },
      ],
      left: [],
    };

    beforeEach(async () => {
      tauri.answer("list_machines", () => [
        { name: "dev", ssh: "me@dev", state: "connected", serverVersion: "1" },
        { name: "off", ssh: "me@off", state: "offline", error: "x" },
      ]);
      tauri.answer("machine_check", () => ({ version: "1", protocol: 6, checks: [] }));
      await injector.get(Machines).refresh();
    });

    it("runs on this Mac and every connected machine, never on one that is not connected", async () => {
      tauri.answer("task_cleanup", () => REPORT);
      tauri.answer("machine_task_cleanup", () => DEV_REPORT);
      await cleanup.run("/work/app", "dev::s3");
      expect(tauri.calls("task_cleanup")).toEqual([
        { dir: "/work/app", focusedSpace: null, skipTeardown: false },
      ]);
      // The focused space is the machine's own id there; the offline machine gets nothing.
      expect(tauri.calls("machine_task_cleanup")).toEqual([
        { name: "dev", dir: "/work/app", focusedSpace: "s3", skipTeardown: false },
      ]);
      expect(lastToast(injector)).toBe(
        "Clean up merged tasks: This Mac 2 removed, 1 left; dev 1 removed, 0 left",
      );
      const texts = log.lines().map((l) => l.text);
      expect(texts).toContain("Clean up merged tasks: 2 removed, 1 left");
      expect(texts).toContain("Clean up merged tasks on dev: 1 removed, 0 left");
      expect(remote.refreshed).toEqual(["dev"]);
      expect(ui.panelTab()).toBe("log");
    });

    it("keeps the other results when one machine fails", async () => {
      tauri.answer("task_cleanup", () => ({ removed: [], left: [] }));
      tauri.answer("machine_task_cleanup", () => {
        throw "worktree.cleanup: conflict";
      });
      const outcomes = await cleanup.run("/work/app", null);
      expect(outcomes).toEqual([
        { target: null, report: { removed: [], left: [] } },
        { target: "dev", error: "worktree.cleanup: conflict" },
      ]);
      expect(lastToast(injector)).toBe(
        "Clean up merged tasks: This Mac 0 removed, 0 left; dev failed: worktree.cleanup: conflict",
      );
      expect(log.lines().map((l) => l.text)).toContain(
        "Clean up merged tasks on dev failed: worktree.cleanup: conflict",
      );
    });

    it("asks once for the machines with an untrusted teardown and runs again only there", async () => {
      const dialog = injector.get(ResultDialog);
      tauri.answer("task_cleanup", () => REPORT);
      tauri.answer("machine_task_cleanup", (args) =>
        (args as { skipTeardown: boolean }).skipTeardown
          ? DEV_REPORT
          : { removed: [], left: [], teardownUntrusted: true },
      );
      await cleanup.run("/work/app", null);
      expect(lastToast(injector)).toBe("Clean up merged tasks: This Mac 2 removed, 1 left");
      expect(dialog.content()?.summary).toContain("(dev)");
      dialog.runAction();
      await vi.waitFor(() => expect(tauri.calls("machine_task_cleanup")).toHaveLength(2));
      expect(tauri.calls("machine_task_cleanup")[1]).toMatchObject({
        name: "dev",
        skipTeardown: true,
      });
      expect(tauri.calls("task_cleanup")).toHaveLength(1);
      await vi.waitFor(() =>
        expect(lastToast(injector)).toBe("Clean up merged tasks: dev 1 removed, 0 left"),
      );
    });
  });
});

describe("multi-repo task cleanup (#1440)", () => {
  const REPOS = [
    { owner: "o", repo: "api", path: "/t/x/api", branch: "feat/1-x", base: "main" },
    { owner: "o", repo: "web", path: "/t/x/web", branch: "feat/1-x", base: "main" },
  ];
  const state = (over: Partial<TaskRepoState> = {}): TaskRepoState => ({
    owner: "o",
    repo: "api",
    path: "/t/x/api",
    branch: "feat/1-x",
    merged: 11,
    mergeError: null,
    unpushed: 0,
    teardown: "none",
    gone: false,
    blocked: null,
    ...over,
  });
  const plan = (repos: TaskRepoState[], blocked: string | null = null): TaskCleanupPlan => ({
    folder: "/t/x",
    repos,
    blocked,
    spaces: ["w1"],
  });

  it("describes each repository's state", () => {
    expect(repoStateText(state())).toBe("merged (PR #11)");
    expect(repoStateText(state({ merged: null }))).toBe("not merged");
    expect(repoStateText(state({ merged: null, mergeError: "gh is not installed" }))).toBe(
      "merge state unknown: gh is not installed",
    );
    expect(repoStateText(state({ unpushed: 2, teardown: "run" }))).toBe(
      "merged (PR #11); 2 commit(s) on no remote branch; the branch stays; teardown runs first",
    );
    expect(repoStateText(state({ teardown: "untrusted" }))).toBe(
      "merged (PR #11); teardown not trusted, skipped",
    );
    expect(repoStateText(state({ teardown: "sandboxed" }))).toBe(
      "merged (PR #11); teardown skipped, a sandboxed agent could change its files",
    );
    expect(repoStateText(state({ blocked: "it is locked" }))).toBe("stays: it is locked");
    expect(repoStateText(state({ gone: true }))).toBe("worktree already gone");
  });

  it("asks only for the confirmations the state needs", () => {
    expect(neededConfirmations(plan([state({ teardown: "sandboxed" })])).skipTeardown).toBe(true);
    expect(neededConfirmations(plan([state(), state({ repo: "web" })]))).toEqual({
      unmerged: false,
      unpushed: false,
      skipTeardown: false,
    });
    expect(
      neededConfirmations(
        plan([state({ merged: null }), state({ unpushed: 1, teardown: "untrusted" })]),
      ),
    ).toEqual({ unmerged: true, unpushed: true, skipTeardown: true });
    // A worktree that is gone needs nothing.
    expect(neededConfirmations(plan([state({ merged: null, gone: true })])).unmerged).toBe(false);
    expect(taskCleanupQuestion(plan([state({ merged: null })]))).toContain(
      "Note: the branch is not merged in every repository.",
    );
    expect(taskCleanupQuestion(plan([state({ blocked: "it is locked" })]))).toBe(
      "Nothing is removed: o/api: it is locked.",
    );
    expect(taskCleanupQuestion(plan([state()], "the task folder has another entry: a"))).toBe(
      "Nothing is removed: the task folder has another entry: a.",
    );
  });

  it("summarizes and logs the report", () => {
    const report: TaskCleanupReport = {
      removed: false,
      reason: "o/web: it has uncommitted or untracked changes",
      repos: [
        { owner: "o", repo: "api", path: "/t/x/api", removed: false, note: null },
        {
          owner: "o",
          repo: "web",
          path: "/t/x/web",
          removed: false,
          note: "it has uncommitted or untracked changes",
        },
      ],
      plan: plan([state()]),
    };
    expect(taskCleanupSummary(report)).toBe(
      "Clean up task x: kept, o/web: it has uncommitted or untracked changes",
    );
    expect(taskCleanupLog(report).map((l) => l.text)).toEqual([
      "Clean up task x: kept, o/web: it has uncommitted or untracked changes",
      "Kept /t/x/api (o/api)",
      "Kept /t/x/web (o/web): it has uncommitted or untracked changes",
    ]);
    expect(taskCleanupSummary({ ...report, removed: true, reason: null })).toBe(
      "Clean up task x: removed",
    );
  });

  describe("TaskFolderCleanup", () => {
    let injector: Injector;
    let folder: TaskFolderCleanup;
    let dialog: ResultDialog;

    beforeEach(async () => {
      tauri.reset();
      tauri.answer("snapshot", () => ({
        spaces: [
          {
            space_id: "w1",
            label: "x",
            number: 1,
            agent_status: "idle",
            cwd: "/t/x",
            repos: REPOS,
          },
          { space_id: "w2", label: "app", number: 2, agent_status: "idle", cwd: "/work/app" },
        ],
        tabs: [],
        terminals: [],
      }));
      injector = Injector.create({
        providers: [
          testMessages(),
          { provide: UI_STORAGE, useValue: null },
          TauriBridge,
          SpacesStore,
          UiState,
          SpaceActions,
          TaskLog,
          ResultDialog,
          Machines,
          { provide: RemoteSpaces, useValue: remote },
          TaskCleanup,
          TaskFolderCleanup,
        ],
      });
      await injector.get(SpacesStore).refresh();
      folder = injector.get(TaskFolderCleanup);
      dialog = injector.get(ResultDialog);
    });

    it("lists each repository in the dialog and removes the task with no confirmation", async () => {
      tauri.answer("multi_task_cleanup_plan", () =>
        plan([state(), state({ repo: "web", path: "/t/x/web", teardown: "run" })]),
      );
      tauri.answer("multi_task_cleanup", () => ({
        removed: true,
        reason: null,
        repos: [],
        plan: plan([]),
      }));
      await folder.ask("w1");
      expect(tauri.calls("multi_task_cleanup_plan")).toEqual([{ folder: "/t/x", repos: REPOS }]);
      expect(dialog.content()?.title).toBe("Clean up task x");
      expect(dialog.content()?.rows).toEqual([
        { label: "o/api (feat/1-x)", detail: "merged (PR #11)" },
        { label: "o/web (feat/1-x)", detail: "merged (PR #11); teardown runs first" },
      ]);
      expect(dialog.content()?.action?.label).toBe("Remove task");
      expect(dialog.content()?.cancelDefault).toBe(true);
      dialog.runAction();
      await vi.waitFor(() => expect(lastToast(injector)).toBe("Clean up task x: removed"));
      expect(tauri.calls("multi_task_cleanup")).toEqual([
        {
          folder: "/t/x",
          repos: REPOS,
          confirmed: { unmerged: false, unpushed: false, skipTeardown: false },
        },
      ]);
    });

    it("passes only the confirmations the dialog showed", async () => {
      tauri.answer("multi_task_cleanup_plan", () =>
        plan([state({ merged: null }), state({ repo: "web", unpushed: 1 })]),
      );
      tauri.answer("multi_task_cleanup", () => ({
        removed: false,
        reason: "a repository has commits on no remote branch",
        repos: [],
        plan: plan([]),
      }));
      await folder.ask("w1");
      expect(dialog.content()?.action?.label).toBe("Remove anyway");
      dialog.runAction();
      await vi.waitFor(() => expect(tauri.calls("multi_task_cleanup")).toHaveLength(1));
      expect(tauri.calls("multi_task_cleanup")[0]).toMatchObject({
        confirmed: { unmerged: true, unpushed: true, skipTeardown: false },
      });
      await vi.waitFor(() =>
        expect(lastToast(injector)).toBe(
          "Clean up task x: kept, a repository has commits on no remote branch",
        ),
      );
      expect(injector.get(UiState).panelTab()).toBe("log");
    });

    it("offers no removal when a repository fails a rule", async () => {
      tauri.answer("multi_task_cleanup_plan", () =>
        plan([state(), state({ repo: "web", blocked: "it has uncommitted or untracked changes" })]),
      );
      await folder.ask("w1");
      expect(dialog.content()?.summary).toBe(
        "Nothing is removed: o/web: it has uncommitted or untracked changes.",
      );
      expect(dialog.content()?.action).toBeUndefined();
      expect(tauri.calls("multi_task_cleanup")).toHaveLength(0);
    });

    it("routes the cleanup entry of a multi-repo space to the task, any other to the repository", async () => {
      tauri.answer("multi_task_cleanup_plan", () => plan([state()]));
      tauri.answer("task_cleanup", () => ({ removed: [], left: [] }));
      const cleanup = injector.get(TaskCleanup);
      cleanup.forSpace("w1", "/t/x/api", "w1");
      await vi.waitFor(() => expect(dialog.content()?.title).toBe("Clean up task x"));
      expect(tauri.calls("task_cleanup")).toHaveLength(0);
      cleanup.forSpace("w2", "/work/app", "w1");
      await vi.waitFor(() => expect(tauri.calls("task_cleanup")).toHaveLength(1));
      expect(tauri.calls("task_cleanup")[0]).toMatchObject({
        dir: "/work/app",
        focusedSpace: "w1",
      });
      cleanup.forSpace(null, undefined);
      expect(lastToast(injector)).toBe(
        "Clean up merged tasks: the active pane is not in a repository",
      );
    });
  });
});
