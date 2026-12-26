import { Injector } from "@angular/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Terminal, Snapshot } from "./snapshot";
import { SpacesStore } from "./spaces-store";
import { PaneActions } from "./pane-actions";
import { UI_STORAGE, UiState } from "./ui-state";
import { SettingsStore } from "./settings";
import { SpaceActions } from "./space-actions";
import { TauriBridge } from "./tauri";
import { tauri } from "./tauri.mock";
import { StartGate } from "./start-gate";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

const pane = (terminal_id: string, over: Partial<Terminal> = {}): Terminal => ({
  terminal_id,
  tab_id: "w1:t1",
  space_id: "w1",
  agent_status: "idle",
  cwd: "/work/app",
  ...over,
});

describe("PaneActions", () => {
  let current: Snapshot;
  let actions: PaneActions;
  let ui: UiState;
  let store: SpacesStore;

  beforeEach(async () => {
    tauri.reset();
    current = {
      spaces: [{ space_id: "w1", label: "One", number: 1, agent_status: "idle" }],
      tabs: [{ tab_id: "w1:t1", space_id: "w1", label: "main", number: 1, agent_status: "idle" }],
      terminals: [pane("w1:p1"), pane("w1:p2", { agent: "claude", agent_status: "working" })],
    };
    tauri.answer("snapshot", () => current);
    const injector = Injector.create({
      providers: [
        { provide: UI_STORAGE, useValue: null },
        UiState,
        TauriBridge,
        StartGate,
        SpacesStore,
        SettingsStore,
        SpaceActions,
        PaneActions,
      ],
    });
    store = injector.get(SpacesStore);
    actions = injector.get(PaneActions);
    ui = injector.get(UiState);
    await store.refresh();
  });

  describe("save the tab as a layout", () => {
    beforeEach(async () => {
      tauri.answer("set_layouts", () => null);
      current = {
        ...current,
        tabs: [
          {
            tab_id: "w1:t1",
            space_id: "w1",
            label: "main",
            number: 1,
            agent_status: "idle",
            root: { kind: "terminal", terminal_id: "w1:p1" },
          },
          {
            tab_id: "w1:t2",
            space_id: "w1",
            label: "docs",
            number: 2,
            agent_status: "idle",
            parent: "w1:t1",
            root: { kind: "terminal", terminal_id: "w1:p2" },
          },
        ],
        terminals: [pane("w1:p1"), pane("w1:p2", { tab_id: "w1:t2" })],
      };
      await store.refresh();
    });

    it("offers the tab's name and writes the tab with its child tabs", async () => {
      actions.askSaveLayout("w1:p1");
      expect(actions.dialog()).toMatchObject({
        kind: "save-layout",
        tabId: "w1:t1",
        current: "main",
      });
      expect(await actions.confirmSaveLayout("saved")).toBe(true);
      expect(actions.dialog()).toBeNull();
      expect(tauri.calls("set_layouts")).toEqual([
        {
          layouts: [{ name: "saved", tabs: [{ name: "main", children: [{ name: "docs" }] }] }],
        },
      ]);
    });

    it("says so for a pane it has no tab for (a remote machine)", () => {
      actions.askSaveLayout("m::p1");
      expect(actions.dialog()).toBeNull();
      expect(actions.error()).toContain("this Mac");
    });

    it("refuses an empty name and keeps the dialog", async () => {
      actions.askSaveLayout("w1:p1");
      expect(await actions.confirmSaveLayout("  ")).toBe(false);
      expect(actions.error()).toBe("A layout needs a name.");
      expect(actions.dialog()).not.toBeNull();
      expect(tauri.calls("set_layouts")).toEqual([]);
    });
  });

  describe("restart on the new host", () => {
    beforeEach(async () => {
      current = {
        ...current,
        terminals: [
          pane("w1:p1", { host_version: "0.15.0", host_bundled_version: "0.16.0" }),
          pane("w1:p2", { host_version: "0.16.0", host_bundled_version: "0.16.0" }),
        ],
      };
      await store.refresh();
    });

    it("asks first, naming both versions", () => {
      actions.askRestart("w1:p1");
      expect(actions.dialog()).toMatchObject({
        kind: "restart",
        paneId: "w1:p1",
        have: "0.15.0",
        bundled: "0.16.0",
      });
      expect(tauri.calls("pane_restart")).toEqual([]);
    });

    it("asks nothing for a terminal on the current host", () => {
      actions.askRestart("w1:p2");
      expect(actions.dialog()).toBeNull();
    });

    it("restarts after the confirmation and hands the place to the new terminal", async () => {
      tauri.answer("pane_restart", () => "w1:p9");
      actions.askRestart("w1:p1");
      const result = await actions.confirmRestart();
      expect(tauri.calls("pane_restart")).toEqual([{ terminalId: "w1:p1" }]);
      expect(result).toEqual({ paneId: "w1:p1", successor: "w1:p9" });
      expect(actions.dialog()).toBeNull();
    });

    it("cancelling restarts nothing", async () => {
      actions.askRestart("w1:p1");
      actions.cancel();
      expect(await actions.confirmRestart()).toBeUndefined();
      expect(tauri.calls("pane_restart")).toEqual([]);
    });

    it("keeps the error when the restart fails", async () => {
      tauri.answer("pane_restart", () => {
        throw "terminal gone";
      });
      actions.askRestart("w1:p1");
      expect(await actions.confirmRestart()).toBeUndefined();
      expect(actions.error()).toBe("terminal gone");
    });
  });

  it("asks what the pane action of a menu needs (#2603)", () => {
    actions.ask("w1:p1", "close");
    expect(actions.dialog()).toMatchObject({ kind: "close", paneId: "w1:p1" });
    actions.cancel();
    actions.ask("w1:p1", "rename");
    expect(actions.renaming()).toBe("w1:p1");
    actions.ask("w1:p1", "no-such-action");
    expect(actions.dialog()).toBeNull();
  });

  it("asks for the type of the pane in the chosen space (#1049)", () => {
    actions.askNew("w1");
    expect(actions.dialog()).toEqual({ kind: "new", workspaceId: "w1" });
  });

  it("creates a terminal in the space's directory and returns the new pane", async () => {
    tauri.answer("terminal_create", () => {
      current = {
        ...current,
        terminals: [...current.terminals, pane("w1:p3", { cwd: "/tmp" })],
      };
      return "w1:p3";
    });
    actions.askNew("w1");
    const created = await actions.confirmNew();
    expect(tauri.calls("terminal_create")).toEqual([{ spaceId: "w1", cwd: null }]);
    expect(tauri.calls("agent_start")).toEqual([]);
    expect(created?.terminal_id).toBe("w1:p3");
    expect(actions.dialog()).toBeNull();
  });

  it("starts the agent of an agent type in the new pane", async () => {
    tauri.answer("terminal_create", () => {
      current = {
        ...current,
        terminals: [...current.terminals, pane("w1:p3")],
      };
      return "w1:p3";
    });
    actions.askNew("w1");
    const created = await actions.confirmNew({ kind: "claude", args: [] });
    expect(created?.terminal_id).toBe("w1:p3");
    expect(tauri.calls("agent_start")).toEqual([
      { terminalId: "w1:p3", kind: "claude", name: null, args: [] },
    ]);
  });

  it("keeps the pane and shows the reason when the agent does not start", async () => {
    tauri.answer("terminal_create", () => {
      current = {
        ...current,
        terminals: [...current.terminals, pane("w1:p3")],
      };
      return "w1:p3";
    });
    tauri.answer("agent_start", () => {
      throw "no such program";
    });
    actions.askNew("w1");
    expect((await actions.confirmNew({ kind: "claude", args: [] }))?.terminal_id).toBe("w1:p3");
    expect(actions.error()).toBe("no such program");
  });

  it("creates nothing when the server returns no pane", async () => {
    tauri.answer("terminal_create", () => null);
    actions.askNew("w1");
    expect(await actions.confirmNew({ kind: "claude", args: [] })).toBeUndefined();
    expect(tauri.calls("agent_start")).toEqual([]);
  });

  it("splits in the pane's own directory", async () => {
    tauri.answer("pane_split", () => "w1:p9");
    await actions.split("w1:p1", "down");
    expect(tauri.calls("pane_split")).toEqual([
      { target: "w1:p1", direction: "down", cwd: "/work/app" },
    ]);
  });

  it("reports a failed split instead of throwing", async () => {
    tauri.answer("pane_split", () => {
      throw "herdr not_found: no pane";
    });
    expect(await actions.split("w1:p1", "right")).toBeUndefined();
    expect(actions.error()).toContain("not_found");
    actions.dismissError();
    expect(actions.error()).toBeNull();
  });

  it("starts the chosen agent in the pane with name and args", async () => {
    actions.askStartAgent("w1:p1");
    expect(actions.dialog()).toMatchObject({ kind: "agent", paneId: "w1:p1" });
    expect(await actions.confirmStartAgent(" codex ", " helper ", "--fast")).toBe(true);
    expect(tauri.calls("agent_start")).toEqual([
      { terminalId: "w1:p1", kind: "codex", name: "helper", args: ["--fast"] },
    ]);
    expect(actions.dialog()).toBeNull();
  });

  it("splits the args field into argv elements", async () => {
    actions.askStartAgent("w1:p1");
    await actions.confirmStartAgent("claude", "", "  --model   opus ");
    expect(tauri.calls("agent_start")).toEqual([
      { terminalId: "w1:p1", kind: "claude", name: null, args: ["--model", "opus"] },
    ]);
  });

  it("sends no name when the field is empty and starts nothing without a kind", async () => {
    actions.askStartAgent("w1:p1");
    expect(await actions.confirmStartAgent("claude", " ", "")).toBe(true);
    expect(tauri.calls("agent_start")).toEqual([
      { terminalId: "w1:p1", kind: "claude", name: null, args: [] },
    ]);
    actions.askStartAgent("w1:p1");
    expect(await actions.confirmStartAgent(" ", "", "")).toBe(false);
    expect(tauri.calls("agent_start")).toHaveLength(1);
  });

  it("reports a failed agent start", async () => {
    tauri.answer("agent_start", () => {
      throw "herdr agent_start_failed: not at a prompt";
    });
    actions.askStartAgent("w1:p1");
    expect(await actions.confirmStartAgent("claude", "", "")).toBe(false);
    expect(actions.error()).toContain("not at a prompt");
  });

  it("renames an agent pane through agent.rename", async () => {
    actions.askRename("w1:p2");
    expect(actions.renaming()).toBe("w1:p2");
    expect(actions.dialog()).toBeNull();
    expect(await actions.rename("w1:p2", " review ")).toBe(true);
    expect(tauri.calls("agent_rename")).toEqual([{ target: "w1:p2", name: "review" }]);
    expect(tauri.calls("pane_rename")).toEqual([]);
  });

  it("renames a plain terminal through pane.rename and clears with an empty name", async () => {
    await actions.rename("w1:p1", "build");
    await actions.rename("w1:p1", "  ");
    expect(tauri.calls("pane_rename")).toEqual([
      { terminalId: "w1:p1", label: "build" },
      { terminalId: "w1:p1", label: null },
    ]);
  });

  it("shows a collapsed sidebar for the field", () => {
    ui.sidebarCollapsed.set(true);
    actions.askRename("w1:p1");
    expect(ui.sidebarCollapsed()).toBe(false);
  });

  it("cancels an inline rename and clears the error", () => {
    actions.askRename("w1:p1");
    actions.cancelRename();
    expect(actions.renaming()).toBeNull();
  });

  it("is busy while the rename is sent", async () => {
    let release!: () => void;
    tauri.invoke.mockImplementationOnce(() => new Promise<void>((r) => (release = r)));
    const sent = actions.rename("w1:p1", "x");
    expect(actions.renameBusy()).toBe(true);
    release();
    await sent;
    expect(actions.renameBusy()).toBe(false);
  });

  it("does nothing on confirm without the matching dialog", async () => {
    expect(await actions.confirmStartAgent("claude", "", "")).toBe(false);
    expect(tauri.invoke).not.toHaveBeenCalledWith("agent_rename", expect.anything());
  });

  it("does not close before the user confirmed", () => {
    actions.askClose("w1:p2");
    expect(tauri.calls("pane_close")).toEqual([]);
    expect(actions.dialog()).toMatchObject({ kind: "close", paneId: "w1:p2", name: "claude" });
    actions.cancel();
    expect(actions.dialog()).toBeNull();
    expect(tauri.calls("pane_close")).toEqual([]);
  });

  it("warns about a running agent in the close confirmation", () => {
    actions.askClose("w1:p2");
    expect(actions.dialog()).toMatchObject({ warning: expect.stringContaining("working") });
  });

  it("closes the confirmed pane and re-reads the snapshot", async () => {
    tauri.answer("pane_close", () => {
      current = {
        ...current,
        terminals: current.terminals.filter((p) => p.terminal_id !== "w1:p1"),
      };
    });
    actions.askClose("w1:p1");
    expect(await actions.confirmClose()).toEqual({ paneId: "w1:p1" });
    expect(tauri.calls("pane_close")).toEqual([{ terminalId: "w1:p1" }]);
    expect(store.pane("w1:p1")).toBeUndefined();
  });

  it("resolves the successor in the split tab from the snapshot before the close", async () => {
    const leaf = (terminal_id: string) => ({ kind: "terminal" as const, terminal_id });
    current = {
      ...current,
      tabs: [
        {
          ...current.tabs[0],
          root: {
            kind: "split",
            split_id: "s1",
            direction: "right",
            ratio: 0.5,
            children: [leaf("w1:p1"), leaf("w1:p2")],
          },
        },
      ],
    };
    await store.refresh();
    tauri.answer("pane_close", () => {
      current = {
        ...current,
        tabs: [{ ...current.tabs[0], root: leaf("w1:p2") }],
        terminals: current.terminals.filter((p) => p.terminal_id !== "w1:p1"),
      };
    });
    actions.askClose("w1:p1");
    expect(await actions.confirmClose()).toEqual({ paneId: "w1:p1", successor: "w1:p2" });
    expect(store.pane("w1:p1")).toBeUndefined();
  });

  it("keeps the error when herdr refuses the close", async () => {
    tauri.answer("pane_close", () => {
      throw "herdr not_found: gone";
    });
    actions.askClose("w1:p1");
    expect(await actions.confirmClose()).toBeUndefined();
    expect(actions.error()).toContain("gone");
  });

  it("confirms nothing without a matching dialog", async () => {
    expect(await actions.confirmClose()).toBeUndefined();
    expect(await actions.confirmNew()).toBeUndefined();
    expect(tauri.calls("pane_close")).toEqual([]);
  });

  describe("openTerminalIn", () => {
    it("adds a terminal to the space whose root contains the directory, with that cwd", async () => {
      tauri.answer("terminal_create", () => "w1:p3");
      const created = pane("w1:p3", { cwd: "/work/app/src" });
      tauri.answer("snapshot", () => ({ ...current, terminals: [...current.terminals, created] }));
      const result = await actions.openTerminalIn("/work/app/src");
      expect(tauri.calls("terminal_create")).toEqual([{ spaceId: "w1", cwd: "/work/app/src" }]);
      expect(result?.terminal_id).toBe("w1:p3");
    });

    it("creates a space for the directory when no space contains it", async () => {
      tauri.answer("create_space", () => ({ space_id: "w2", created: true }));
      const fresh = pane("w2:p1", { space_id: "w2", cwd: "/other" });
      tauri.answer("snapshot", () => ({ ...current, terminals: [...current.terminals, fresh] }));
      const result = await actions.openTerminalIn("/other");
      expect(tauri.calls("terminal_create")).toEqual([]);
      expect(tauri.calls("create_space")[0]).toMatchObject({ cwd: "/other" });
      expect(result?.terminal_id).toBe("w2:p1");
    });

    it("does nothing for a blank directory", async () => {
      expect(await actions.openTerminalIn("  ")).toBeUndefined();
      expect(tauri.calls("terminal_create")).toEqual([]);
    });
  });
});

describe("PaneActions split tabs", () => {
  async function actions(): Promise<PaneActions> {
    tauri.reset();
    tauri.answer("snapshot", () => ({ spaces: [], tabs: [], terminals: [] }));
    const injector = Injector.create({
      providers: [
        { provide: UI_STORAGE, useValue: null },
        UiState,
        TauriBridge,
        StartGate,
        SpacesStore,
        SpaceActions,
        PaneActions,
      ],
    });
    return injector.get(PaneActions);
  }

  it("sends the ratio of a divider with the tab and split id", async () => {
    const a = await actions();
    tauri.answer("tab_resize_split", () => null);
    await a.resizeSplit("tab1", "split2", 0.4);
    expect(tauri.calls("tab_resize_split")).toEqual([
      { tabId: "tab1", splitId: "split2", ratio: 0.4 },
    ]);
  });

  it("keeps only the latest ratio while a request is in flight", async () => {
    const a = await actions();
    let release!: () => void;
    tauri.answer("tab_resize_split", () => new Promise<void>((r) => (release = r)));
    const first = a.resizeSplit("tab1", "split2", 0.4);
    void a.resizeSplit("tab1", "split2", 0.5);
    void a.resizeSplit("tab1", "split2", 0.6);
    await Promise.resolve();
    release();
    await new Promise((r) => setTimeout(r, 0));
    release();
    await first;
    expect(tauri.calls("tab_resize_split").map((c) => (c as { ratio: number }).ratio)).toEqual([
      0.4, 0.6,
    ]);
  });

  it("reports a refused resize", async () => {
    const a = await actions();
    tauri.answer("tab_resize_split", () => {
      throw "split nope not found";
    });
    await a.resizeSplit("tab1", "nope", 0.5);
    expect(a.error()).toContain("not found");
  });

  it("focuses a pane of a tab on the server", async () => {
    const a = await actions();
    tauri.answer("tab_focus", () => null);
    await a.focusPane("tab1", "t2");
    expect(tauri.calls("tab_focus")).toEqual([{ tabId: "tab1", terminalId: "t2" }]);
  });
});

describe("PaneActions start gate (#1804)", () => {
  const GATE = "Claude 5h at 86 %, resets 09:50";
  let actions: PaneActions;
  let gate: StartGate;

  beforeEach(async () => {
    tauri.reset();
    tauri.answer("snapshot", () => ({
      spaces: [{ space_id: "w1", label: "One", number: 1, agent_status: "idle" }],
      tabs: [],
      terminals: [pane("w1:p1")],
    }));
    tauri.answer("terminal_create", () => "w1:p1");
    tauri.answer("limits_start_gate", () => GATE);
    const injector = Injector.create({
      providers: [
        { provide: UI_STORAGE, useValue: null },
        UiState,
        TauriBridge,
        StartGate,
        SpacesStore,
        SpaceActions,
        PaneActions,
      ],
    });
    await injector.get(SpacesStore).refresh();
    actions = injector.get(PaneActions);
    gate = injector.get(StartGate);
  });

  const account = { agent: "claude", name: "work" };
  const starts = {
    "a new agent pane": () => {
      actions.askNew("w1");
      return actions.confirmNew({ kind: "claude", args: [] }, account);
    },
    "an agent in a pane": () => {
      actions.askStartAgent("w1:p1");
      return actions.confirmStartAgent("claude", "", "", account);
    },
  };

  it.each(Object.entries(starts))(
    "%s asks for its account; a cancel creates nothing",
    async (_, start) => {
      const done = start();
      await vi.waitFor(() => expect(gate.current()?.reasons).toEqual([GATE]));
      gate.current()!.answer(false);
      expect(await done).toBeFalsy();
      expect(tauri.calls("terminal_create")).toEqual([]);
      expect(tauri.calls("agent_start")).toEqual([]);
      expect(tauri.calls("limits_start_gate")).toEqual([
        { program: "claude", account: "work", machine: null },
      ]);
    },
  );

  it.each(Object.entries(starts))("%s starts after a yes", async (_, start) => {
    const done = start();
    await vi.waitFor(() => expect(gate.current()).not.toBeNull());
    gate.current()!.answer(true);
    await done;
    expect(tauri.calls("agent_start")).toHaveLength(1);
  });

  it("a plain terminal does not ask", async () => {
    actions.askNew("w1");
    await actions.confirmNew();
    expect(tauri.calls("limits_start_gate")).toEqual([]);
    expect(tauri.calls("terminal_create")).toHaveLength(1);
  });
});
