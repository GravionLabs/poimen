import { Injector } from "@angular/core";
import { lastToast, testMessages } from "../../testing/toasts";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { TaskPicker, type TaskChoice } from "../task-dialog/task-picker";
import { LeadingLabels } from "../github/leading-labels";
import { SpacesStore } from "./spaces-store";
import { Machines } from "./machines";
import { RemoteSpaces } from "./remote-spaces";
import { SpaceActions } from "./space-actions";
import { TaskStarter, remoteStepFailure, stepFailure, type TaskPlan } from "./task-start";
import { qualifyId, type Snapshot } from "./snapshot";
import { TauriBridge } from "./tauri";
import { UI_STORAGE, UiState } from "./ui-state";
import { tauri } from "./tauri.mock";
import { StartGate } from "./start-gate";

let injector: Injector;

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

/** The spaces read from machine `dev` (a stand-in for `RemoteSpaces`, which needs a live app). */
let remoteSpaces: Snapshot["spaces"] = [];
const fakeRemote = {
  refresh: async (): Promise<void> => {},
  snapshot: () => ({ spaces: remoteSpaces, tabs: [], terminals: [] }),
};

const CHOICE: TaskChoice = {
  number: 12,
  title: "Add picker",
  url: "https://github.com/o/r/issues/12",
  mode: "agent",
};
const ISSUE = {
  nr: 12,
  title: "Add picker",
  url: "https://github.com/o/r/issues/12",
};

const LINKED = { number: 12, url: ISSUE.url };

function plan(over: Partial<TaskPlan> = {}): TaskPlan {
  return {
    worktree: true,
    command: "claude 'x'",
    label: "#12 Add picker",
    tab: "#12 agent",
    ...over,
  };
}

describe("TaskStarter", () => {
  let starter: TaskStarter;
  let spaces: SpaceActions;

  beforeEach(() => {
    tauri.reset();
    remoteSpaces = [];
    tauri.answer("snapshot", () => ({ spaces: [], tabs: [], terminals: [] }));
    tauri.answer("task_plan", () => plan());
    tauri.answer("task_worktree", () => ({
      path: "/work/app-12",
      branch: "feat/12-x",
      created: true,
    }));
    tauri.answer("create_space", () => ({ space_id: "w2", created: true }));
    tauri.answer("task_tab", () => undefined);
    injector = Injector.create({
      providers: [
        testMessages(),
        TauriBridge,
        StartGate,
        SpacesStore,
        Machines,
        { provide: RemoteSpaces, useFactory: () => fakeRemote },
        { provide: UI_STORAGE, useValue: null },
        UiState,
        SpaceActions,
        LeadingLabels,
        TaskPicker,
        TaskStarter,
      ],
    });
    starter = injector.get(TaskStarter);
    spaces = injector.get(SpaceActions);
  });

  it("creates the worktree, then the space on its path with label and command", async () => {
    expect(await starter.run("/work/app", CHOICE)).toBe(true);
    expect(tauri.calls("task_plan")).toEqual([
      { repoDir: "/work/app", issue: ISSUE, mode: "agent" },
    ]);
    expect(tauri.calls("task_worktree")).toEqual([
      { repoDir: "/work/app", issue: ISSUE, mode: "agent" },
    ]);
    expect(tauri.calls("create_space")).toEqual([
      {
        cwd: "/work/app-12",
        label: "#12 Add picker",
        decision: null,
        command: "claude 'x'",
        env: { POIMEN_ISSUE: "12", POIMEN_BRANCH: "feat/12-x" },
        issue: LINKED,
        start: true,
      },
    ]);
    expect(tauri.calls("task_tab")).toEqual([]);
  });

  it("an existing space is focused by create_space and nothing else runs", async () => {
    tauri.answer("create_space", () => ({ space_id: "w1", created: false }));
    expect(await starter.run("/work/app", CHOICE)).toBe(true);
    expect(tauri.calls("create_space")).toHaveLength(1);
    expect(tauri.calls("task_tab")).toEqual([]);
    expect(spaces.warning()).toBe(`Opened the existing space "w1".`);
  });

  it("a mode without a worktree runs the command in a tab of the repository's space", async () => {
    tauri.answer("task_plan", () =>
      plan({ worktree: false, command: "sh -c 'x'", tab: "#12 plain" }),
    );
    expect(await starter.run("/work/app", { ...CHOICE, mode: "plain" })).toBe(true);
    expect(tauri.calls("task_worktree")).toEqual([]);
    expect(tauri.calls("create_space")).toEqual([
      {
        cwd: "/work/app",
        label: null,
        decision: null,
        command: null,
        issue: LINKED,
        start: true,
      },
    ]);
    expect(tauri.calls("task_tab")).toEqual([
      {
        spaceId: "w2",
        dir: "/work/app",
        name: "#12 plain",
        command: "sh -c 'x'",
      },
    ]);
  });

  it("a number typed by hand has no title or url", async () => {
    await starter.run("/work/app", {
      number: 5,
      title: null,
      url: null,
      mode: "agent",
    });
    expect(tauri.calls("task_plan")[0]?.["issue"]).toEqual({
      nr: 5,
      title: "",
      url: "",
    });
  });

  it("a number typed by hand links the issue of the directory's GitHub repository", async () => {
    tauri.answer("github_repo", () => ({ owner: "o", name: "r" }));
    await starter.run("/work/app", {
      number: 5,
      title: null,
      url: null,
      mode: "agent",
    });
    expect(tauri.calls("github_repo")).toEqual([{ dir: "/work/app" }]);
    expect(tauri.calls("create_space")[0]?.["issue"]).toEqual({
      number: 5,
      url: "https://github.com/o/r/issues/5",
    });
  });

  it("a number typed by hand without a GitHub repository links no issue", async () => {
    tauri.answer("github_repo", () => null);
    await starter.run("/work/app", {
      number: 5,
      title: null,
      url: null,
      mode: "agent",
    });
    expect(tauri.calls("create_space")[0]).not.toHaveProperty("issue");
  });

  it("a failed mode lookup names the step and starts nothing", async () => {
    tauri.answer("task_plan", () => {
      throw 'unknown task mode "x"';
    });
    expect(await starter.run("/work/app", CHOICE)).toBe(false);
    expect(lastToast(injector)).toBe('Start task: task mode failed: unknown task mode "x"');
    expect(tauri.calls("task_worktree")).toEqual([]);
  });

  it("a failed worktree names the step and creates no space", async () => {
    tauri.answer("task_worktree", () => {
      throw "git: path exists";
    });
    expect(await starter.run("/work/app", CHOICE)).toBe(false);
    expect(lastToast(injector)).toBe("Start task: git worktree failed: git: path exists");
    expect(tauri.calls("create_space")).toEqual([]);
  });

  it("a failed space names the step", async () => {
    tauri.answer("create_space", () => {
      throw "herdr: boom";
    });
    expect(await starter.run("/work/app", CHOICE)).toBe(false);
    expect(lastToast(injector)).toBe("Start task: space failed: herdr: boom");
  });

  it("a failed tab names the step", async () => {
    tauri.answer("task_plan", () => plan({ worktree: false }));
    tauri.answer("task_tab", () => {
      throw "herdr: no tab";
    });
    expect(await starter.run("/work/app", CHOICE)).toBe(false);
    expect(lastToast(injector)).toBe("Start task: terminal tab failed: herdr: no tab");
  });

  it("an untrusted project holds the task: the answer creates the space with the command", async () => {
    const request = {
      root: "/work/app-12",
      files: ["f"],
      hash: "h1",
      commands: [],
    };
    tauri.answer("create_space", (args) =>
      args?.["decision"]
        ? { space_id: "w2", created: true }
        : { space_id: "", created: false, trust: request },
    );
    expect(await starter.run("/work/app", CHOICE)).toBe(true);
    expect(lastToast(injector)).toBeNull();
    await spaces.answerTrust("trust");
    expect(tauri.calls("create_space")[1]).toEqual({
      cwd: "/work/app-12",
      label: "#12 Add picker",
      decision: { kind: "trust", hash: "h1" },
      command: "claude 'x'",
      env: { POIMEN_ISSUE: "12", POIMEN_BRANCH: "feat/12-x" },
      issue: LINKED,
      start: true,
    });
  });

  it("an untrusted project holds a tab task: the answer creates the space, then the tab", async () => {
    tauri.answer("task_plan", () => plan({ worktree: false, tab: "#12 agent" }));
    const request = {
      root: "/work/app",
      files: ["f"],
      hash: "h1",
      commands: [],
    };
    tauri.answer("create_space", (args) =>
      args?.["decision"]
        ? { space_id: "w2", created: true }
        : { space_id: "", created: false, trust: request },
    );
    expect(await starter.run("/work/app", CHOICE)).toBe(true);
    expect(tauri.calls("task_tab")).toEqual([]);
    await spaces.answerTrust("without");
    expect(tauri.calls("task_tab")).toEqual([
      {
        spaceId: "w2",
        dir: "/work/app",
        name: "#12 agent",
        command: "claude 'x'",
      },
    ]);
  });

  it("a typed work item id passes its address on and links it without github_repo", async () => {
    const url = "https://dev.azure.com/acme/Web/_workitems/edit/99";
    tauri.answer("task_issues", () => {
      throw "no GitHub repository";
    });
    tauri.answer("azure_work_items", () => ({
      projects: [
        {
          project: "acme/Web",
          repos: [],
          itemUrl: "https://dev.azure.com/acme/Web/_workitems/edit/",
          status: "ok",
          items: [],
          truncated: false,
        },
      ],
    }));
    tauri.answer("get_task_modes", () => ({
      modes: [{ name: "agent" }],
      worktreeDir: "..",
    }));
    const picker = injector.get(TaskPicker);
    const started = starter.start("/work/app");
    await vi.waitFor(() => expect(picker.loading()).toBe(false));
    picker.setQuery("99");
    picker.confirm();
    expect(await started).toBe(true);
    const issue = { nr: 99, title: "", url };
    expect(tauri.calls("task_plan")).toEqual([{ repoDir: "/work/app", issue, mode: "agent" }]);
    expect(tauri.calls("task_worktree")).toEqual([{ repoDir: "/work/app", issue, mode: "agent" }]);
    expect(tauri.calls("create_space")[0]?.["issue"]).toEqual({
      number: 99,
      url,
    });
    expect(tauri.calls("github_repo")).toEqual([]);
  });

  describe("start gate (#1804)", () => {
    const GATE = "Claude 5h at 86 %, resets 09:50";
    const CREATES = [
      "task_worktree",
      "create_space",
      "task_tab",
      "machine_repo_ensure",
      "machine_worktree_create",
      "machine_create_space",
    ];

    it.each([undefined, "dev"])("a cancel creates nothing (machine %s)", async (machine) => {
      tauri.answer("limits_start_gate", () => GATE);
      const gate = injector.get(StartGate);
      const done = starter.run("/work/app", { ...CHOICE, machine });
      await vi.waitFor(() => expect(gate.current()?.reasons).toEqual([GATE]));
      gate.current()!.answer(false);
      expect(await done).toBe(false);
      for (const command of CREATES) expect(tauri.calls(command)).toEqual([]);
      expect(tauri.calls("limits_start_gate")).toEqual([
        { program: "claude", account: null, machine: machine ?? null },
      ]);
    });

    it("starts as before after a yes", async () => {
      tauri.answer("limits_start_gate", () => GATE);
      const gate = injector.get(StartGate);
      const done = starter.run("/work/app", CHOICE);
      await vi.waitFor(() => expect(gate.current()).not.toBeNull());
      gate.current()!.answer(true);
      expect(await done).toBe(true);
      expect(tauri.calls("create_space")).toHaveLength(1);
    });
  });

  describe("on a machine", () => {
    const REMOTE: TaskChoice = { ...CHOICE, machine: "dev" };

    beforeEach(() => {
      tauri.answer("github_repo", () => ({ owner: "o", name: "r" }));
      tauri.answer("machine_repo_ensure", () => ({
        path: "/srv/o/r",
        cloned: true,
      }));
      tauri.answer("machine_worktree_create", () => ({
        path: "/srv/o/r-12",
        branch: "feat/12-x",
        created: true,
      }));
      tauri.answer("machine_create_space", () => ({
        space_id: "s3",
        created: true,
      }));
      tauri.answer("machine_task_tab", () => undefined);
    });

    it("ensures the clone, creates the worktree and the space on the machine and focuses it", async () => {
      expect(await starter.run("/work/app", REMOTE)).toBe(true);
      expect(tauri.calls("task_plan")).toEqual([
        { repoDir: "/work/app", issue: ISSUE, mode: "agent", machine: "dev" },
      ]);
      expect(tauri.calls("machine_repo_ensure")).toEqual([{ name: "dev", owner: "o", repo: "r" }]);
      expect(tauri.calls("machine_worktree_create")).toEqual([
        { name: "dev", repoDir: "/srv/o/r", issue: ISSUE, mode: "agent" },
      ]);
      expect(tauri.calls("machine_create_space")).toEqual([
        {
          name: "dev",
          cwd: "/srv/o/r-12",
          label: "#12 Add picker",
          command: "claude 'x'",
          env: { POIMEN_ISSUE: "12", POIMEN_BRANCH: "feat/12-x" },
          issue: LINKED,
          start: true,
        },
      ]);
      expect(tauri.calls("machine_task_tab")).toEqual([]);
      expect(tauri.calls("task_worktree")).toEqual([]);
      expect(tauri.calls("create_space")).toEqual([]);
    });

    it("a mode without a worktree runs in a tab at the clone root", async () => {
      tauri.answer("task_plan", () =>
        plan({ worktree: false, command: "sh -c 'x'", tab: "#12 plain" }),
      );
      expect(await starter.run("/work/app", { ...REMOTE, mode: "plain" })).toBe(true);
      expect(tauri.calls("machine_worktree_create")).toEqual([]);
      expect(tauri.calls("machine_create_space")).toEqual([
        {
          name: "dev",
          cwd: "/srv/o/r",
          label: null,
          command: null,
          issue: LINKED,
          start: true,
        },
      ]);
      expect(tauri.calls("machine_task_tab")).toEqual([
        {
          name: "dev",
          spaceId: "s3",
          dir: "/srv/o/r",
          tab: "#12 plain",
          command: "sh -c 'x'",
        },
      ]);
    });

    it("an existing space is focused and says so", async () => {
      tauri.answer("machine_create_space", () => ({
        space_id: "s7",
        created: false,
      }));
      remoteSpaces = [
        {
          space_id: qualifyId("dev", "s7"),
          label: "#12 Add picker",
        } as Snapshot["spaces"][number],
      ];
      expect(await starter.run("/work/app", REMOTE)).toBe(true);
      expect(lastToast(injector)).toBe('Opened the existing space "#12 Add picker" on dev.');
      expect(tauri.calls("machine_task_tab")).toEqual([]);
    });

    it("an offline machine fails at the clone step, naming it, and creates nothing", async () => {
      tauri.answer("machine_repo_ensure", () => {
        throw "machine dev is offline";
      });
      expect(await starter.run("/work/app", REMOTE)).toBe(false);
      expect(lastToast(injector)).toBe("Start task on dev: clone failed: machine dev is offline");
      expect(tauri.calls("machine_worktree_create")).toEqual([]);
      expect(tauri.calls("machine_create_space")).toEqual([]);
    });

    it("a failed clone names the machine and the step and creates no space", async () => {
      tauri.answer("machine_repo_ensure", () => {
        throw "git clone: permission denied";
      });
      expect(await starter.run("/work/app", REMOTE)).toBe(false);
      expect(lastToast(injector)).toBe(
        "Start task on dev: clone failed: git clone: permission denied",
      );
      expect(tauri.calls("machine_create_space")).toEqual([]);
    });

    it("a repository without a GitHub origin cannot be cloned", async () => {
      tauri.answer("github_repo", () => null);
      expect(await starter.run("/work/app", REMOTE)).toBe(false);
      expect(lastToast(injector)).toContain("Start task on dev: clone failed");
      expect(tauri.calls("machine_repo_ensure")).toEqual([]);
    });

    it("a failed worktree or space names the step and stops", async () => {
      tauri.answer("machine_worktree_create", () => {
        throw "path exists";
      });
      expect(await starter.run("/work/app", REMOTE)).toBe(false);
      expect(lastToast(injector)).toBe("Start task on dev: git worktree failed: path exists");
      expect(tauri.calls("machine_create_space")).toEqual([]);
      tauri.answer("machine_worktree_create", () => ({
        path: "/p",
        branch: "b",
        created: true,
      }));
      tauri.answer("machine_create_space", () => {
        throw "not trusted";
      });
      expect(await starter.run("/work/app", REMOTE)).toBe(false);
      expect(lastToast(injector)).toBe("Start task on dev: space failed: not trusted");
    });

    it("a failed tab names the step", async () => {
      tauri.answer("task_plan", () => plan({ worktree: false }));
      tauri.answer("machine_task_tab", () => {
        throw "no tab";
      });
      expect(await starter.run("/work/app", REMOTE)).toBe(false);
      expect(lastToast(injector)).toBe("Start task on dev: terminal tab failed: no tab");
    });
  });

  it("does nothing when the picker is cancelled", async () => {
    injector = Injector.create({
      providers: [
        testMessages(),
        TauriBridge,
        StartGate,
        SpacesStore,
        Machines,
        { provide: RemoteSpaces, useFactory: () => fakeRemote },
        { provide: UI_STORAGE, useValue: null },
        UiState,
        SpaceActions,
        LeadingLabels,
        TaskPicker,
        TaskStarter,
      ],
    });
    const picker = injector.get(TaskPicker);
    const started = injector.get(TaskStarter).start("/work/app");
    picker.cancel();
    expect(await started).toBe(false);
    expect(tauri.calls("task_plan")).toEqual([]);
  });
});

describe("TaskStarter without an issue", () => {
  let starter: TaskStarter;
  let spaces: SpaceActions;
  let injector: Injector;

  beforeEach(() => {
    tauri.reset();
    tauri.answer("snapshot", () => ({ spaces: [], tabs: [], terminals: [] }));
    tauri.answer("branch_worktree", () => ({
      path: "/work/app-feat-x",
      branch: "feat/x",
      created: true,
    }));
    tauri.answer("create_space", () => ({ space_id: "w2", created: true }));
    injector = Injector.create({
      providers: [
        testMessages(),
        TauriBridge,
        StartGate,
        SpacesStore,
        Machines,
        { provide: RemoteSpaces, useFactory: () => fakeRemote },
        { provide: UI_STORAGE, useValue: null },
        UiState,
        SpaceActions,
        LeadingLabels,
        TaskPicker,
        TaskStarter,
      ],
    });
    starter = injector.get(TaskStarter);
    spaces = injector.get(SpaceActions);
  });

  it("creates the worktree from the base, then the space on its path", async () => {
    expect(await starter.fromBranch("/work/app", "feat/x", "main")).toBeNull();
    expect(tauri.calls("branch_worktree")).toEqual([
      { repoDir: "/work/app", branch: "feat/x", base: "main" },
    ]);
    expect(tauri.calls("create_space")).toEqual([
      {
        cwd: "/work/app-feat-x",
        label: null,
        decision: null,
        command: null,
        env: { POIMEN_BRANCH: "feat/x" },
      },
    ]);
    expect(tauri.calls("task_plan")).toEqual([]);
    expect(starter.steps()).toBeNull();
  });

  it("sends no base for an empty one", async () => {
    await starter.fromBranch("/work/app", "feat/x", "");
    expect(tauri.calls("branch_worktree")[0]?.["base"]).toBeNull();
  });

  it("a failed worktree names the step and creates no space", async () => {
    tauri.answer("branch_worktree", () => {
      throw "not a valid branch name";
    });
    expect(await starter.fromBranch("/work/app", "a b", "main")).toBe(
      "New worktree space: git worktree failed: not a valid branch name",
    );
    expect(tauri.calls("create_space")).toEqual([]);
    expect(starter.steps()).toBeNull();
  });

  it("a failed space names the step", async () => {
    tauri.answer("create_space", () => {
      throw "boom";
    });
    expect(await starter.fromBranch("/work/app", "feat/x", "main")).toBe(
      "New worktree space: space failed: boom",
    );
  });

  it("an untrusted project holds the space until the trust answer", async () => {
    const request = {
      root: "/work/app-feat-x",
      files: ["f"],
      hash: "h1",
      commands: [],
    };
    tauri.answer("create_space", (args) =>
      args?.["decision"]
        ? { space_id: "w2", created: true }
        : { space_id: "", created: false, trust: request },
    );
    expect(await starter.fromBranch("/work/app", "feat/x", "main")).toBeNull();
    await spaces.answerTrust("trust");
    expect(tauri.calls("create_space")[1]).toMatchObject({
      cwd: "/work/app-feat-x",
      env: { POIMEN_BRANCH: "feat/x" },
    });
  });
});

describe("remoteStepFailure", () => {
  it("names the machine in front of the step", () => {
    expect(remoteStepFailure("dev", "clone", "no")).toBe("Start task on dev: clone failed: no");
  });
});

describe("stepFailure", () => {
  it("reads the message of an error object", () => {
    expect(stepFailure("space", { message: "no" })).toBe("Start task: space failed: no");
  });
});

describe("TaskStarter multi-repo task", () => {
  const entry = (repo: string, base: string) => ({
    owner: "acme",
    repo,
    path: `/tasks/feat-x/${repo}`,
    branch: "feat/x",
    base,
  });
  const REPOS = [entry("api", "main"), entry("web", "develop")];
  const CREATED = {
    record: {
      name: "feat/x",
      folder: "/tasks/feat-x",
      branch: "feat/x",
      repos: REPOS,
    },
    setups: [],
  };
  const INPUT = {
    branch: " feat/x ",
    repos: [
      { repo: "acme/api", base: "" },
      { repo: "acme/web", base: " develop " },
    ],
    issue: null,
  };
  let starter: TaskStarter;
  let spaces: SpaceActions;

  beforeEach(() => {
    tauri.reset();
    tauri.answer("snapshot", () => ({ spaces: [], tabs: [], terminals: [] }));
    tauri.answer("multi_task_worktrees", () => CREATED);
    tauri.answer("create_space", () => ({ space_id: "w2", created: true }));
    tauri.answer("github_repo", () => ({ owner: "acme", name: "api" }));
    injector = Injector.create({
      providers: [
        testMessages(),
        TauriBridge,
        StartGate,
        SpacesStore,
        Machines,
        { provide: RemoteSpaces, useFactory: () => fakeRemote },
        { provide: UI_STORAGE, useValue: null },
        UiState,
        SpaceActions,
        LeadingLabels,
        TaskPicker,
        TaskStarter,
      ],
    });
    starter = injector.get(TaskStarter);
    spaces = injector.get(SpaceActions);
  });

  it("opens and closes the dialog with the repositories given", () => {
    expect(starter.multi()).toBeNull();
    starter.openMulti(["acme/api", "acme/web"]);
    expect(starter.multi()).toEqual(["acme/api", "acme/web"]);
    starter.closeMulti();
    expect(starter.multi()).toBeNull();
  });

  it("creates the worktrees, then one space on the task folder", async () => {
    expect(await starter.startMulti(INPUT)).toBeNull();
    expect(tauri.calls("multi_task_worktrees")).toEqual([
      {
        name: "feat/x",
        branch: "feat/x",
        repos: [
          { owner: "acme", repo: "api", base: null },
          { owner: "acme", repo: "web", base: "develop" },
        ],
      },
    ]);
    expect(tauri.calls("create_space")).toEqual([
      {
        cwd: "/tasks/feat-x",
        label: "feat/x",
        decision: null,
        command: null,
        start: true,
        repos: REPOS,
      },
    ]);
  });

  it("keeps the repositories when the trust question holds the space", async () => {
    tauri.answer("create_space", (args) =>
      args?.["decision"]
        ? { space_id: "w2", created: true }
        : {
            space_id: "",
            created: false,
            trust: {
              root: "/tasks/feat-x",
              files: ["f"],
              hash: "h1",
              commands: [],
            },
          },
    );
    expect(await starter.startMulti(INPUT)).toBeNull();
    await spaces.answerTrust("trust");
    expect(tauri.calls("create_space")[1]).toMatchObject({
      decision: { kind: "trust", hash: "h1" },
      repos: REPOS,
    });
  });

  it("links the issue and sets the task environment", async () => {
    expect(await starter.startMulti({ ...INPUT, issue: 7 })).toBeNull();
    expect(tauri.calls("create_space")[0]).toMatchObject({
      env: { POIMEN_ISSUE: "7", POIMEN_BRANCH: "feat/x" },
      issue: { number: 7, url: "https://github.com/acme/api/issues/7" },
    });
  });

  it("names the repository that failed and opens no space", async () => {
    tauri.answer("multi_task_worktrees", () => {
      throw new Error("acme/web: branch is checked out elsewhere");
    });
    expect(await starter.startMulti(INPUT)).toBe(
      "Start multi-repo task: git worktree failed: acme/web: branch is checked out elsewhere",
    );
    expect(tauri.calls("create_space")).toEqual([]);
  });

  it("reports a space that was not created", async () => {
    tauri.answer("create_space", () => {
      throw new Error("no such directory");
    });
    const message = await starter.startMulti(INPUT);
    expect(message).toContain("Start multi-repo task: space failed");
    expect(spaces.error()).not.toBeNull();
  });
});
