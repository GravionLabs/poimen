import { lastToast, testMessages } from "../../testing/toasts";
import { Injector, signal } from "@angular/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { SpacesStore } from "./spaces-store";
import { MESSAGES } from "./toast";
import { SpaceActions, closeSpaceWarning, dirName, neighbourSpace } from "./space-actions";
import { RemoteSpaces } from "./remote-spaces";
import { qualifySnapshot, type Snapshot } from "./snapshot";
import { TauriBridge } from "./tauri";
import { UI_STORAGE, UiState } from "./ui-state";
import { tauri } from "./tauri.mock";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));
const pick = vi.hoisted(() => vi.fn());
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: pick }));

describe("dirName", () => {
  it("is the last path segment", () => {
    expect(dirName("/work/app")).toBe("app");
    expect(dirName("C:\\work\\app\\")).toBe("app");
    expect(dirName("/work/app/ ")).toBe("app");
    expect(dirName("")).toBe("");
  });
});

describe("SpaceActions", () => {
  let actions: SpaceActions;
  let injector: Injector;

  beforeEach(() => {
    tauri.reset();
    pick.mockReset();
    tauri.answer("snapshot", () => ({ spaces: [], tabs: [], terminals: [] }));
    injector = Injector.create({
      providers: [
        testMessages(),
        TauriBridge,
        SpacesStore,
        { provide: UI_STORAGE, useValue: null },
        UiState,
        SpaceActions,
      ],
    });
    actions = injector.get(SpaceActions);
  });

  it("notify shows a toast, not a status bar warning", () => {
    actions.notify("Copied");
    actions.notify("Fetch failed: no route", "error");
    const shown = injector.get(MESSAGES).messages();
    expect(shown.map((m) => [m.severity, m.summary])).toEqual([
      ["info", "Copied"],
      ["error", "Fetch failed: no route"],
    ]);
    expect(lastToast(injector)).toBe("Fetch failed: no route");
    expect(actions.warning()).toBeNull();
  });

  it("opens and cancels the dialog", () => {
    actions.ask();
    expect(actions.open()).toBe(true);
    actions.cancel();
    expect(actions.open()).toBe(false);
  });

  it("creates the space with the trimmed directory and label, then closes and re-reads", async () => {
    tauri.answer("create_space", () => ({ space_id: "w2", created: true }));
    actions.ask();
    const outcome = await actions.create(" /work/app ", " App ");
    expect(outcome).toEqual({ space_id: "w2", created: true });
    expect(tauri.calls("create_space")).toEqual([
      { cwd: "/work/app", label: "App", decision: null, command: null },
    ]);
    expect(tauri.calls("snapshot")).toHaveLength(1);
    expect(actions.open()).toBe(false);
  });

  it("keeps a layout warning of the created space for the status bar", async () => {
    tauri.answer("create_space", () => ({
      space_id: "w2",
      created: true,
      warnings: ["/work/app/.agents/herdr-layout.json: invalid JSON"],
    }));
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    await actions.create("/work/app", "");
    expect(actions.warning()).toBe("/work/app/.agents/herdr-layout.json: invalid JSON");
    tauri.answer("create_space", () => ({ space_id: "w3", created: true }));
    await actions.create("/work/lib", "");
    expect(actions.warning()).toBeNull();
  });

  it("selects an existing space and names it in a notice when none was created", async () => {
    tauri.answer("snapshot", () => ({
      spaces: [{ space_id: "w1", label: "app", number: 1, agent_status: "idle" }],
      tabs: [],
      terminals: [],
    }));
    tauri.answer("create_space", () => ({ space_id: "w1", created: false }));
    await actions.create("/work/app", "");
    expect(actions.warning()).toBe('Opened the existing space "app".');
  });

  it("holds an untrusted project and creates nothing until answered", async () => {
    const request = { root: "/work/app", files: ["f"], hash: "h1", commands: [] };
    tauri.answer("create_space", (args) =>
      args?.["decision"]
        ? { space_id: "w2", created: true }
        : { space_id: "", created: false, trust: request },
    );
    expect(await actions.create("/work/app", "App")).toBeUndefined();
    expect(actions.trust()?.request).toEqual(request);
    expect(tauri.calls("snapshot")).toHaveLength(0);
    const outcome = await actions.answerTrust("trust");
    expect(outcome?.space_id).toBe("w2");
    expect(tauri.calls("create_space")[1]).toEqual({
      cwd: "/work/app",
      label: "App",
      decision: { kind: "trust", hash: "h1" },
      command: null,
    });
    expect(actions.trust()).toBeNull();
  });

  it("cancelling the trust question sends nothing more", async () => {
    const request = { root: "/work/app", files: ["f"], hash: "h1", commands: [] };
    tauri.answer("create_space", () => ({ space_id: "", created: false, trust: request }));
    await actions.create("/work/app", "");
    expect(await actions.answerTrust("cancel")).toBeUndefined();
    expect(tauri.calls("create_space")).toHaveLength(1);
    expect(actions.trust()).toBeNull();
  });

  it("sends no label when it is blank", async () => {
    await actions.create("/work/app", "  ");
    expect(tauri.calls("create_space")).toEqual([
      { cwd: "/work/app", label: null, decision: null, command: null },
    ]);
  });

  it("keeps the dialog open and shows the error when herdr or the directory fails", async () => {
    tauri.answer("create_space", () => {
      throw "/nope is not a directory.";
    });
    actions.ask();
    expect(await actions.create("/nope", "")).toBeUndefined();
    expect(actions.error()).toBe("/nope is not a directory.");
    expect(actions.open()).toBe(true);
    expect(actions.busy()).toBe(false);
  });

  it("lists matching directories for the typed path, empty on failure", async () => {
    tauri.answer("list_dirs", () => ["/work/app", "/work/apps"]);
    await actions.complete("/work/ap");
    expect(tauri.calls("list_dirs")).toEqual([{ input: "/work/ap" }]);
    expect(actions.dirs()).toEqual(["/work/app", "/work/apps"]);
    tauri.answer("list_dirs", () => {
      throw "boom";
    });
    await actions.complete("/x");
    expect(actions.dirs()).toEqual([]);
  });

  it("picks a directory with the native dialog; a cancel yields null", async () => {
    pick.mockResolvedValueOnce("/picked");
    expect(await actions.pick()).toBe("/picked");
    expect(pick).toHaveBeenCalledWith({ directory: true, multiple: false });
    pick.mockResolvedValueOnce(null);
    expect(await actions.pick()).toBeNull();
  });
});

const space = (id: string, number: number) => ({
  space_id: id,
  label: `Space ${number}`,
  number,
  agent_status: "idle" as const,
});
const pane = (id: string, workspace: string, agent?: string) => ({
  terminal_id: id,
  tab_id: `${workspace}:t1`,
  space_id: workspace,
  agent_status: "idle" as const,
  agent,
});
const snap = (): Snapshot => ({
  spaces: [space("w1", 1), space("w2", 2), space("w3", 3)],
  tabs: [],
  terminals: [pane("w1:p1", "w1"), pane("w2:p1", "w2", "claude"), pane("w2:p2", "w2")],
});

describe("neighbourSpace", () => {
  it("is the next space, else the previous, else null", () => {
    expect(neighbourSpace(snap(), "w1")).toBe("w2");
    expect(neighbourSpace(snap(), "w3")).toBe("w2");
    expect(neighbourSpace({ spaces: [space("w1", 1)], tabs: [], terminals: [] }, "w1")).toBeNull();
    expect(neighbourSpace(snap(), "nope")).toBeNull();
  });
});

describe("closeSpaceWarning", () => {
  it("counts panes and agents", () => {
    expect(closeSpaceWarning(snap(), "w1")).toBe("Closing the space ends 1 pane.");
    expect(closeSpaceWarning(snap(), "w2")).toBe(
      "Closing the space ends 2 panes, 1 agent among them.",
    );
  });
});

describe("SpaceActions close", () => {
  let actions: SpaceActions;

  beforeEach(async () => {
    tauri.reset();
    tauri.answer("snapshot", snap);
    const injector = Injector.create({
      providers: [
        TauriBridge,
        SpacesStore,
        { provide: UI_STORAGE, useValue: null },
        UiState,
        SpaceActions,
      ],
    });
    await injector.get(SpacesStore).refresh();
    tauri.answer("space_close", () => undefined);
    actions = injector.get(SpaceActions);
  });

  it("asks before closing a space with panes and closes nothing yet", async () => {
    expect(await actions.requestClose("w2")).toBeUndefined();
    expect(actions.closing()).toMatchObject({ workspaceId: "w2", label: "Space 2", panes: 2 });
    expect(tauri.calls("space_close")).toEqual([]);
    actions.cancelClose();
    expect(actions.closing()).toBeNull();
    expect(tauri.calls("space_close")).toEqual([]);
  });

  it("closes the confirmed space, focuses the neighbour and re-reads the snapshot", async () => {
    await actions.requestClose("w2");
    const before = tauri.calls("snapshot").length;
    expect(await actions.confirmClose()).toEqual(["w2:p1", "w2:p2"]);
    expect(tauri.calls("space_close")).toEqual([{ spaceId: "w2", focus: "w3" }]);
    expect(tauri.calls("snapshot")).toHaveLength(before + 1);
    expect(actions.closing()).toBeNull();
  });

  it("closes an empty space without a prompt", async () => {
    expect(await actions.requestClose("w3")).toEqual([]);
    expect(actions.closing()).toBeNull();
    expect(tauri.calls("space_close")).toEqual([{ spaceId: "w3", focus: "w2" }]);
  });

  it("closing the last space sends no neighbour", async () => {
    tauri.answer("snapshot", () => ({ spaces: [space("w1", 1)], tabs: [], terminals: [] }));
    const injector = Injector.create({
      providers: [
        TauriBridge,
        SpacesStore,
        { provide: UI_STORAGE, useValue: null },
        UiState,
        SpaceActions,
      ],
    });
    await injector.get(SpacesStore).refresh();
    const last = injector.get(SpaceActions);
    await last.requestClose("w1");
    expect(tauri.calls("space_close").at(-1)).toEqual({ spaceId: "w1", focus: null });
  });

  it("shows herdr's error and reports no closed panes when the close fails", async () => {
    tauri.answer("space_close", () => {
      throw "workspace not found";
    });
    await actions.requestClose("w2");
    expect(await actions.confirmClose()).toBeUndefined();
    expect(actions.closeError()).toBe("workspace not found");
    actions.dismissCloseError();
    expect(actions.closeError()).toBeNull();
  });

  it("marks the space as closing from the confirm click until the fresh snapshot, then clears", async () => {
    let release!: () => void;
    tauri.answer("space_close", () => new Promise<void>((resolve) => (release = resolve)));
    await actions.requestClose("w2");
    const done = actions.confirmClose();
    expect(actions.closing()).toBeNull();
    expect(actions.closingIds().has("w2")).toBe(true);
    expect(await actions.confirmClose()).toBeUndefined();
    release();
    await done;
    expect(actions.closingIds().has("w2")).toBe(false);
  });

  it("resets the closing state and shows the error when the close fails", async () => {
    tauri.answer("space_close", () => {
      throw "boom";
    });
    await actions.requestClose("w2");
    await actions.confirmClose();
    expect(actions.closingIds().size).toBe(0);
    expect(actions.closeError()).toBe("boom");
  });

  it("ignores an unknown space and a confirmation nobody asked for", async () => {
    expect(await actions.requestClose("nope")).toBeUndefined();
    expect(await actions.confirmClose()).toBeUndefined();
    expect(tauri.calls("space_close")).toEqual([]);
  });

  it("closes a space of a machine and re-reads that machine's snapshot", async () => {
    const refreshRemote = vi.fn(async () => undefined);
    const injector = Injector.create({
      providers: [
        TauriBridge,
        SpacesStore,
        { provide: UI_STORAGE, useValue: null },
        UiState,
        {
          provide: RemoteSpaces,
          useValue: { snapshot: signal(qualifySnapshot("box", snap())), refresh: refreshRemote },
        },
        SpaceActions,
      ],
    });
    await injector.get(SpacesStore).refresh();
    const remote = injector.get(SpaceActions);
    const before = tauri.calls("snapshot").length;
    await remote.requestClose("box::w2");
    expect(remote.closing()).toMatchObject({ workspaceId: "box::w2", panes: 2 });
    expect(await remote.confirmClose()).toEqual(["box::w2:p1", "box::w2:p2"]);
    expect(tauri.calls("space_close")).toEqual([{ spaceId: "box::w2", focus: "box::w3" }]);
    expect(refreshRemote).toHaveBeenCalledWith("box");
    expect(tauri.calls("snapshot")).toHaveLength(before);
  });
});

describe("SpaceActions rename", () => {
  let actions: SpaceActions;

  beforeEach(async () => {
    tauri.reset();
    tauri.answer("snapshot", snap);
    const injector = Injector.create({
      providers: [
        TauriBridge,
        SpacesStore,
        { provide: UI_STORAGE, useValue: null },
        UiState,
        SpaceActions,
      ],
    });
    await injector.get(SpacesStore).refresh();
    tauri.answer("space_rename", () => undefined);
    actions = injector.get(SpaceActions);
  });

  it("opens the dialog prefilled with the current label", () => {
    actions.askRename("w2");
    expect(actions.renaming()).toEqual({ workspaceId: "w2", current: "Space 2" });
    actions.cancelRename();
    expect(actions.renaming()).toBeNull();
  });

  it("ignores an unknown space", () => {
    actions.askRename("nope");
    expect(actions.renaming()).toBeNull();
  });

  it("renames with the trimmed name, closes the dialog and re-reads the snapshot", async () => {
    actions.askRename("w2");
    const before = tauri.calls("snapshot").length;
    expect(await actions.confirmRename("  Renamed ")).toBe(true);
    expect(tauri.calls("space_rename")).toEqual([{ spaceId: "w2", label: "Renamed" }]);
    expect(tauri.calls("snapshot")).toHaveLength(before + 1);
    expect(actions.renaming()).toBeNull();
    expect(actions.renameError()).toBeNull();
  });

  it("rejects a blank name without calling herdr and keeps the dialog open", async () => {
    actions.askRename("w2");
    expect(await actions.confirmRename("   ")).toBe(false);
    expect(tauri.calls("space_rename")).toEqual([]);
    expect(actions.renameError()).toBe("The name of a space cannot be empty.");
    expect(actions.renaming()).not.toBeNull();
  });

  it("does not call herdr when the label is unchanged", async () => {
    actions.askRename("w2");
    expect(await actions.confirmRename("Space 2")).toBe(true);
    expect(tauri.calls("space_rename")).toEqual([]);
    expect(actions.renaming()).toBeNull();
  });

  it("shows herdr's error in the dialog and keeps it open", async () => {
    tauri.answer("space_rename", () => {
      throw "workspace not found";
    });
    actions.askRename("w2");
    expect(await actions.confirmRename("Renamed")).toBe(false);
    expect(actions.renameError()).toContain("workspace not found");
    expect(actions.renaming()).toEqual({ workspaceId: "w2", current: "Space 2" });
  });
});
