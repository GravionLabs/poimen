// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorTabs } from "./editor-tabs";
import { Machines, type MachineStatus } from "./machines";
import { PaneActions } from "./pane-actions";
import { PromptDrafts } from "./prompt-drafts";
import { RemoteSpaces } from "./remote-spaces";
import { SpaceActions } from "./space-actions";
import { qualifySnapshot, type Snapshot, type TabTree, type Terminal } from "./snapshot";
import { REFRESH_DEBOUNCE_MS, SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";
import { tauri } from "./tauri.mock";
import { UI_STORAGE } from "./ui-state";
import { followVanishedPanes, vanishedPanes } from "./vanished-panes";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

const leaf = (terminal_id: string): TabTree => ({ kind: "terminal", terminal_id });

/** One space; `tab1` holds `ids` (split when there are two), `tab2` the pane `other`. */
function snap(...ids: string[]): Snapshot {
  const root: TabTree | undefined =
    ids.length > 1
      ? {
          kind: "split",
          split_id: "x",
          direction: "right",
          ratio: 0.5,
          children: [leaf(ids[0]), leaf(ids[1])],
        }
      : ids.map(leaf)[0];
  const tab = (tab_id: string, number: number, tree?: TabTree) => ({
    tab_id,
    space_id: "s1",
    label: tab_id,
    number,
    agent_status: "idle" as const,
    root: tree,
  });
  const terminal = (terminal_id: string, tab_id: string): Terminal => ({
    terminal_id,
    tab_id,
    space_id: "s1",
    agent_status: "idle",
  });
  return {
    spaces: [{ space_id: "s1", label: "api", number: 1, agent_status: "idle" }],
    tabs: [...(root ? [tab("tab1", 1, root)] : []), tab("tab2", 2, leaf("other"))],
    terminals: [...ids.map((id) => terminal(id, "tab1")), terminal("other", "tab2")],
  };
}

const byId = (s: Snapshot) => new Map(s.terminals.map((t) => [t.terminal_id, t]));

describe("vanishedPanes", () => {
  it("names the panes that left the snapshot, not the new ones", () => {
    expect(vanishedPanes(byId(snap("a")), snap("b"), new Set())).toEqual([
      { paneId: "a", successor: "b" },
    ]);
    expect(vanishedPanes(new Map(), snap("a"), new Set())).toEqual([]);
  });

  it("names a remaining leaf of a split tab as the successor", () => {
    expect(vanishedPanes(byId(snap("a", "b")), snap("b"), new Set())).toEqual([
      { paneId: "a", successor: "b" },
    ]);
  });

  it("counts a machine's pane only when that machine was read", () => {
    const previous = byId(qualifySnapshot("box", snap("a")));
    const current = qualifySnapshot("box", snap());
    expect(vanishedPanes(previous, current, new Set())).toEqual([]);
    expect(vanishedPanes(previous, current, new Set(["box"]))).toEqual([{ paneId: "box::a" }]);
  });
});

const box = { name: "box", ssh: "box", reposDir: "~/Source/{owner}/{repo}" };
const connected: MachineStatus = { ...box, state: "connected", serverVersion: "0.17.0" };
const offline: MachineStatus = { ...box, state: "offline", error: "ssh: timeout" };

describe("followVanishedPanes", () => {
  let local: Snapshot;
  let remote: Snapshot;
  const notify = vi.fn();

  beforeAll(() => {
    try {
      getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
    } catch {
      // already initialized
    }
  });

  beforeEach(() => {
    vi.useFakeTimers();
    notify.mockClear();
    local = snap("a");
    remote = snap("a");
    tauri.reset();
    tauri.answer("list_machines", () => [{ ...connected }]);
    tauri.answer("snapshot", () => local);
    tauri.answer("machine_snapshot", () => remote);
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [TauriBridge, SpacesStore, { provide: UI_STORAGE, useValue: null }],
    });
  });

  afterEach(() => {
    vi.useRealTimers();
  });

  async function started() {
    const store = TestBed.inject(SpacesStore);
    const tabs = TestBed.inject(EditorTabs);
    TestBed.runInInjectionContext(() => followVanishedPanes(notify));
    await TestBed.inject(Machines).start();
    await TestBed.inject(RemoteSpaces).start();
    await store.start();
    TestBed.tick();
    await vi.advanceTimersByTimeAsync(0);
    TestBed.tick();
    return { store, tabs };
  }

  async function reread(event = "terminals.changed") {
    tauri.emit("backend", { kind: event });
    await vi.advanceTimersByTimeAsync(REFRESH_DEBOUNCE_MS);
    TestBed.tick();
  }

  it("closes the tab of a pane that another client closed and says so once", async () => {
    const { tabs } = await started();
    tabs.open("a", true);
    tabs.openFlow("other");
    local = snap();
    await reread();
    await reread();
    expect([...tabs.openIds()]).toEqual(["poimen:flow:other"]);
    expect(notify.mock.calls).toEqual([["1 tab was closed because its pane no longer exists."]]);
  });

  it("drops the prompt draft of a terminal that closed, also one the app closed", async () => {
    local = snap("a", "b");
    await started();
    const drafts = TestBed.inject(PromptDrafts);
    drafts.set("a", "closed by the app");
    drafts.set("b", "closed elsewhere");
    drafts.set("other", "stays");
    tauri.answer("pane_close", () => {
      local = snap("b");
    });
    const actions = TestBed.inject(PaneActions);
    actions.askClose("a");
    await actions.confirmClose();
    await reread();
    local = snap();
    await reread();
    expect(["a", "b", "other"].map((id) => drafts.text(id))).toEqual(["", "", "stays"]);
    expect(tauri.invoke).toHaveBeenCalledWith("terminal_draft", { target: "a", draft: false });
    expect(tauri.invoke).toHaveBeenCalledWith("terminal_draft", { target: "b", draft: false });
  });

  it("keeps the editor tab of a split tab on the remaining leaf", async () => {
    local = snap("a", "b");
    const { tabs } = await started();
    tabs.open("a", true);
    local = snap("b");
    await reread();
    expect([...tabs.openIds()]).toEqual(["b"]);
    expect(notify).not.toHaveBeenCalled();
  });

  it("keeps a tab whose pane was in no snapshot yet", async () => {
    const { tabs } = await started();
    tabs.open("fresh", true);
    await reread();
    expect([...tabs.openIds()]).toEqual(["fresh"]);
  });

  it("closes nothing while the connection is lost, and closes once a read succeeds again", async () => {
    const { store, tabs } = await started();
    tabs.open("a", true);
    local = snap();
    tauri.emit("backend", { kind: "poimen.disconnected", data: { reason: "gone" } });
    await store.refresh();
    TestBed.tick();
    expect([...tabs.openIds()]).toEqual(["a"]);
    await reread("poimen.connected");
    expect([...tabs.openIds()]).toEqual([]);
  });

  it("keeps the tab of an offline machine and closes it when the machine is read", async () => {
    const { tabs } = await started();
    tabs.open("box::a", true);
    tauri.emit("machine:state_changed", offline);
    TestBed.tick();
    expect([...tabs.openIds()]).toEqual(["box::a"]);
    remote = snap();
    tauri.emit("machine:state_changed", connected);
    TestBed.tick();
    await vi.advanceTimersByTimeAsync(0);
    TestBed.tick();
    expect([...tabs.openIds()]).toEqual([]);
  });

  it("leaves a pane the app closes itself to its own handover", async () => {
    local = snap("a", "b");
    const { tabs } = await started();
    tabs.open("a", true);
    // The event's re-read arrives while the close is still in flight.
    tauri.answer("pane_close", async () => {
      local = snap("b");
      await TestBed.inject(SpacesStore).refresh();
      TestBed.tick();
    });
    const actions = TestBed.inject(PaneActions);
    actions.askClose("a");
    const closed = await actions.confirmClose();
    TestBed.tick();
    expect(closed).toEqual({ paneId: "a", successor: "b" });
    expect([...tabs.openIds()]).toEqual(["a"]);
  });

  // The effect runs only after the close is over: no change detection while it is in flight.
  it("says nothing about a pane the app closed, also without a re-read during the close", async () => {
    const { tabs } = await started();
    tabs.open("a", true);
    tauri.answer("pane_close", () => {
      local = snap();
    });
    const actions = TestBed.inject(PaneActions);
    actions.askClose("a");
    await actions.confirmClose();
    TestBed.tick();
    expect([...tabs.openIds()]).toEqual(["a"]);
    expect(notify).not.toHaveBeenCalled();
  });

  it("keeps the tab of a pane the app restarted for the handover", async () => {
    local = snap("a");
    local.terminals[0] = {
      ...local.terminals[0],
      host_version: "1.0.0",
      host_bundled_version: "2.0.0",
    };
    const { tabs } = await started();
    tabs.open("a", true);
    tauri.answer("pane_restart", () => {
      local = snap("b");
      return "b";
    });
    const actions = TestBed.inject(PaneActions);
    actions.askRestart("a");
    const restarted = await actions.confirmRestart();
    TestBed.tick();
    expect(restarted).toEqual({ paneId: "a", successor: "b" });
    expect([...tabs.openIds()]).toEqual(["a"]);
    expect(notify).not.toHaveBeenCalled();
  });

  it("says nothing about the panes of a space the app closed", async () => {
    const { tabs } = await started();
    tabs.open("a", true);
    tauri.answer("space_close", () => {
      local = { spaces: [], tabs: [], terminals: [] };
    });
    const actions = TestBed.inject(SpaceActions);
    await actions.requestClose("s1");
    await actions.confirmClose();
    TestBed.tick();
    expect([...tabs.openIds()]).toEqual(["a"]);
    expect(notify).not.toHaveBeenCalled();
  });

  it("closes the tab of a pane whose close by the app failed, once it is gone", async () => {
    const { tabs } = await started();
    tabs.open("a", true);
    tauri.answer("pane_close", () => {
      throw new Error("refused");
    });
    const actions = TestBed.inject(PaneActions);
    actions.askClose("a");
    await actions.confirmClose();
    local = snap();
    await reread();
    expect([...tabs.openIds()]).toEqual([]);
  });
});
