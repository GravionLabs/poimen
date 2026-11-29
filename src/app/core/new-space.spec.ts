import { Injector } from "@angular/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { lastToast, testMessages } from "../../testing/toasts";
import { NEW_SPACE_REMOTE_REASON, NewSpaces, newSpaceUnavailable, spaceRepo } from "./new-space";
import type { SpaceNode } from "./snapshot";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { TaskStarter } from "./task-start";
import { TauriBridge } from "./tauri";
import { UI_STORAGE, UiState } from "./ui-state";

const node = (id: string, over: Partial<SpaceNode> = {}, cwd?: string): SpaceNode => ({
  workspace: { space_id: id, label: id, number: 1, agent_status: "idle", cwd },
  rows: [],
  ...over,
});

const row = (dir: string, branch?: string) =>
  ({ dir, branch, pane: {} }) as unknown as SpaceNode["rows"][number];

describe("newSpaceUnavailable", () => {
  it("refuses a space of a machine with a reason", () => {
    expect(newSpaceUnavailable("w1")).toBeNull();
    expect(newSpaceUnavailable("box::w1")).toBe(NEW_SPACE_REMOTE_REASON);
  });
});

describe("spaceRepo", () => {
  it("prefers the space's own directory and its branch", () => {
    const nodes = [
      node("w1", { repo: { branch: "main", worktree: false }, rows: [row("/o", "x")] }, "/a"),
    ];
    expect(spaceRepo(nodes, "w1")).toEqual({ dir: "/a", branch: "main" });
  });

  it("falls back to the first pane directory on a branch", () => {
    const nodes = [node("w1", { rows: [row("/tmp"), row("/b", "dev")] })];
    expect(spaceRepo(nodes, "w1")).toEqual({ dir: "/b", branch: "dev" });
  });

  it("is undefined outside a repository and for an unknown space", () => {
    expect(spaceRepo([node("w1", {}, "/a")], "w1")).toBeUndefined();
    expect(spaceRepo([], "w1")).toBeUndefined();
  });
});

describe("NewSpaces", () => {
  const nodes = [
    node("w1", { repo: { branch: "main", worktree: false } }, "/work/app"),
    node("w2", { rows: [row("/tmp/x")] }),
  ];
  const fromBranch = vi.fn<TaskStarter["fromBranch"]>();
  let injector: Injector;
  let create: NewSpaces;
  let spaces: SpaceActions;

  beforeEach(() => {
    fromBranch.mockReset().mockResolvedValue(null);
    injector = Injector.create({
      providers: [
        testMessages(),
        { provide: TauriBridge, useValue: { invoke: vi.fn(async () => null) } },
        { provide: SpacesStore, useValue: { spaces: () => nodes } },
        { provide: TaskStarter, useValue: { fromBranch } },
        { provide: UI_STORAGE, useValue: null },
        UiState,
        SpaceActions,
        NewSpaces,
      ],
    });
    create = injector.get(NewSpaces);
    spaces = injector.get(SpaceActions);
  });

  it("opens the space dialog on the directory of the space", () => {
    create.askSpace("w1");
    expect(spaces.open()).toBe(true);
    expect(spaces.request().dir).toBe("/work/app");
  });

  it("uses a pane directory for a space without one, and none without a space", () => {
    create.askSpace("w2");
    expect(spaces.request().dir).toBe("/tmp/x");
    create.askSpace(null);
    expect(spaces.request().dir).toBe("");
    expect(spaces.open()).toBe(true);
  });

  it("opens nothing for a space of a machine and says why", () => {
    create.askSpace("box::w1");
    expect(spaces.open()).toBe(false);
    expect(lastToast(injector)).toBe(`New space: ${NEW_SPACE_REMOTE_REASON}`);
    create.askWorktree("box::w1");
    expect(create.worktree()).toBeNull();
    expect(lastToast(injector)).toBe(`New worktree space: ${NEW_SPACE_REMOTE_REASON}`);
  });

  it("asks for a worktree with the branch of the space as base", () => {
    create.askWorktree("w1");
    expect(create.worktree()).toEqual({ dir: "/work/app", branch: "main" });
  });

  it("says so for a space outside a repository or without a space", () => {
    for (const id of ["w2", null]) {
      create.askWorktree(id);
      expect(create.worktree()).toBeNull();
      expect(lastToast(injector)).toBe(
        "New worktree space: the active space is not in a repository",
      );
    }
  });

  it("creates the worktree space in the repository and closes the dialog", async () => {
    create.askWorktree("w1");
    await create.createWorktree(" feat/x ", " dev ");
    expect(fromBranch).toHaveBeenCalledWith("/work/app", "feat/x", "dev");
    expect(create.worktree()).toBeNull();
    expect(create.busy()).toBe(false);
  });

  it("keeps the dialog with the error of a failed attempt", async () => {
    fromBranch.mockResolvedValue("nope");
    create.askWorktree("w1");
    await create.createWorktree("feat/x", "main");
    expect(create.worktree()).not.toBeNull();
    expect(create.error()).toBe("nope");
    create.cancel();
    expect(create.error()).toBeNull();
  });

  it("ignores a blank branch and a second submit while busy", async () => {
    let finish: (v: string | null) => void = () => undefined;
    fromBranch.mockReturnValue(new Promise((r) => (finish = r)));
    create.askWorktree("w1");
    await create.createWorktree("  ", "main");
    const first = create.createWorktree("a", "main");
    await create.createWorktree("b", "main");
    expect(fromBranch).toHaveBeenCalledTimes(1);
    finish(null);
    await first;
  });

  it("shows the failure as a toast when the dialog was cancelled meanwhile", async () => {
    let finish: (v: string | null) => void = () => undefined;
    fromBranch.mockReturnValue(new Promise((r) => (finish = r)));
    create.askWorktree("w1");
    const running = create.createWorktree("a", "main");
    create.cancel();
    finish("late failure");
    await running;
    expect(create.error()).toBeNull();
    expect(lastToast(injector)).toBe("late failure");
  });
});
