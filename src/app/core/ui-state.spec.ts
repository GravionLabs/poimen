import { Injector } from "@angular/core";
import { describe, expect, it } from "vitest";
import {
  SIDEBAR_DEFAULT_WIDTH,
  SIDEBAR_MAX_WIDTH,
  SIDEBAR_MIN_WIDTH,
  UI_STATE_KEY,
  UI_STORAGE,
  UiState,
  clampSidebarWidth,
  parseLayout,
  type UiStorage,
  ZOOM_LIMIT,
} from "./ui-state";

function fakeStorage(initial?: string): UiStorage & { data: Map<string, string> } {
  const data = new Map<string, string>();
  if (initial !== undefined) data.set(UI_STATE_KEY, initial);
  return {
    data,
    getItem: (key) => data.get(key) ?? null,
    setItem: (key, value) => void data.set(key, value),
  };
}

const stateOn = (storage: UiStorage | null) =>
  Injector.create({
    providers: [{ provide: UI_STORAGE, useValue: storage }, UiState],
  }).get(UiState);

describe("defaultsSeeded", () => {
  it("is remembered once the first-start defaults were written", () => {
    expect(parseLayout(null).defaultsSeeded).toBeUndefined();
    expect(parseLayout(JSON.stringify({ defaultsSeeded: true })).defaultsSeeded).toBe(true);
    expect(parseLayout(JSON.stringify({ defaultsSeeded: "yes" })).defaultsSeeded).toBeUndefined();
  });
});

describe("clampSidebarWidth", () => {
  it("keeps a width in range", () => expect(clampSidebarWidth(300)).toBe(300));
  it("raises to the minimum", () => expect(clampSidebarWidth(10)).toBe(SIDEBAR_MIN_WIDTH));
  it("lowers to the maximum", () => expect(clampSidebarWidth(9000)).toBe(SIDEBAR_MAX_WIDTH));
  it("falls back to the default for NaN", () =>
    expect(clampSidebarWidth(NaN)).toBe(SIDEBAR_DEFAULT_WIDTH));
});

describe("parseLayout", () => {
  it("returns defaults without stored state", () =>
    expect(parseLayout(null)).toEqual({
      sidebarWidth: 260,
      sidebarCollapsed: false,
      activeView: "spaces",
      expandedDirs: [],
      panelOpen: false,
      panelHeight: 260,
      panelTab: "output",
    }));
  it("reads stored values", () =>
    expect(parseLayout('{"sidebarWidth":320,"sidebarCollapsed":true}')).toEqual({
      sidebarWidth: 320,
      sidebarCollapsed: true,
      activeView: "spaces",
      expandedDirs: [],
      panelOpen: false,
      panelHeight: 260,
      panelTab: "output",
    }));
  it("clamps a stored width", () =>
    expect(parseLayout('{"sidebarWidth":5}').sidebarWidth).toBe(SIDEBAR_MIN_WIDTH));
  it("ignores corrupt json and wrong types", () => {
    const defaults = {
      sidebarWidth: 260,
      sidebarCollapsed: false,
      activeView: "spaces",
      expandedDirs: [],
      panelOpen: false,
      panelHeight: 260,
      panelTab: "output",
    };
    expect(parseLayout("{nope")).toEqual(defaults);
    expect(parseLayout("42")).toEqual(defaults);
    expect(parseLayout('{"sidebarWidth":"wide","sidebarCollapsed":1}')).toEqual(defaults);
  });
});

describe("UiState", () => {
  it("zooms in steps, clamps and resets without persisting", () => {
    const storage = fakeStorage();
    const state = stateOn(storage);
    state.zoomBy(2);
    state.zoomBy(-5);
    expect(state.zoom()).toBe(-3);
    state.zoomBy(100);
    expect(state.zoom()).toBe(ZOOM_LIMIT);
    state.zoomBy(null);
    expect(state.zoom()).toBe(0);
    expect(storage.data.size).toBe(0);
  });

  it("starts from defaults and persists width and collapse", () => {
    const storage = fakeStorage();
    const state = stateOn(storage);
    expect(state.sidebarWidth()).toBe(260);
    expect(state.sidebarCollapsed()).toBe(false);

    state.setSidebarWidth(340);
    state.toggleSidebar();

    expect(JSON.parse(storage.data.get(UI_STATE_KEY)!)).toEqual({
      sidebarWidth: 340,
      sidebarCollapsed: true,
      activeView: "spaces",
      expandedDirs: [],
      panelOpen: false,
      panelHeight: 260,
      panelTab: "output",
    });
  });

  it("restores the persisted layout on the next start", () => {
    const state = stateOn(fakeStorage('{"sidebarWidth":400,"sidebarCollapsed":true}'));
    expect(state.sidebarWidth()).toBe(400);
    expect(state.sidebarCollapsed()).toBe(true);
  });

  it("toggles back to expanded and clamps dragged widths", () => {
    const state = stateOn(fakeStorage());
    state.toggleSidebar();
    state.toggleSidebar();
    expect(state.sidebarCollapsed()).toBe(false);
    state.setSidebarWidth(1);
    expect(state.sidebarWidth()).toBe(SIDEBAR_MIN_WIDTH);
  });

  it("works without storage", () => {
    const state = stateOn(null);
    state.setSidebarWidth(300);
    expect(state.sidebarWidth()).toBe(300);
  });

  it("survives a storage that throws", () => {
    const state = stateOn({
      getItem: () => {
        throw new Error("blocked");
      },
      setItem: () => {
        throw new Error("full");
      },
    });
    state.toggleSidebar();
    expect(state.sidebarCollapsed()).toBe(true);
  });
});

describe("collapsed repositories of the GitHub views (#1829)", () => {
  it("starts expanded and stores each collapsed repository", () => {
    const storage = fakeStorage();
    const state = stateOn(storage);
    expect(state.collapsedRepos().size).toBe(0);
    state.setRepoCollapsed("GravionLabs/poimen", true);
    state.setRepoCollapsed("GravionLabs/helix", true);
    state.setRepoCollapsed("GravionLabs/helix", false);
    expect(JSON.parse(storage.data.get(UI_STATE_KEY)!).collapsedRepos).toEqual([
      "GravionLabs/poimen",
    ]);
  });

  it("restores the collapsed repositories on the next start", () => {
    const state = stateOn(fakeStorage('{"collapsedRepos":["GravionLabs/poimen",""]}'));
    expect([...state.collapsedRepos()]).toEqual(["GravionLabs/poimen"]);
  });

  it("keeps the collapsed issue numbers of a repository and drops empty lists", () => {
    const state = stateOn(
      fakeStorage('{"collapsedIssues":{"GravionLabs/poimen":[3,"x",7],"GravionLabs/helix":[]}}'),
    );
    expect(state.collapsedIssues()).toEqual({ "GravionLabs/poimen": [3, 7] });
  });
});

describe("editor state persistence", () => {
  it("round-trips the editor area next to the layout", () => {
    const storage = fakeStorage();
    const state = stateOn(storage);
    state.setSidebarWidth(300);
    state.saveEditor({ focusedId: 2 });
    expect(JSON.parse(storage.data.get(UI_STATE_KEY)!)).toEqual({
      sidebarWidth: 300,
      sidebarCollapsed: false,
      activeView: "spaces",
      expandedDirs: [],
      panelOpen: false,
      panelHeight: 260,
      panelTab: "output",
      editor: { focusedId: 2 },
    });
    expect(stateOn(storage).storedEditor).toEqual({ focusedId: 2 });
  });

  it("keeps the editor area when the sidebar changes", () => {
    const storage = fakeStorage(JSON.stringify({ editor: { focusedId: 5 } }));
    stateOn(storage).toggleSidebar();
    expect(JSON.parse(storage.data.get(UI_STATE_KEY)!).editor).toEqual({ focusedId: 5 });
  });
});

const VIEWS = ["spaces", "explorer"];

describe("view switching", () => {
  it("switches to another view and shows the sidebar", () => {
    const state = stateOn(fakeStorage());
    state.selectView("explorer", VIEWS);
    expect(state.activeView()).toBe("explorer");
    expect(state.sidebarCollapsed()).toBe(false);
  });

  it("collapses the sidebar on a click on the active view and reopens it", () => {
    const state = stateOn(fakeStorage());
    state.selectView("spaces", VIEWS);
    expect(state.sidebarCollapsed()).toBe(true);
    state.selectView("spaces", VIEWS);
    expect(state.sidebarCollapsed()).toBe(false);
  });

  it("keeps the sidebar open on a click on the active view while a tab view shows", () => {
    const state = stateOn(fakeStorage());
    state.selectView("spaces", VIEWS, true);
    expect(state.sidebarCollapsed()).toBe(false);
    expect(state.activeView()).toBe("spaces");
  });

  it("shows another view while the sidebar is collapsed", () => {
    const state = stateOn(fakeStorage());
    state.toggleSidebar();
    state.selectView("explorer", VIEWS);
    expect(state.activeView()).toBe("explorer");
    expect(state.sidebarCollapsed()).toBe(false);
  });

  it("ignores an unknown view", () => {
    const state = stateOn(fakeStorage());
    state.selectView("nope", VIEWS);
    expect(state.activeView()).toBe("spaces");
  });

  it("persists the view and the expanded folders across a restart", () => {
    const storage = fakeStorage();
    const state = stateOn(storage);
    state.selectView("explorer", VIEWS);
    state.setDirExpanded("/a", true);
    state.setDirExpanded("/a/b", true);
    state.setDirExpanded("/a", false);
    const next = stateOn(fakeStorage(storage.data.get(UI_STATE_KEY)));
    expect(next.activeView()).toBe("explorer");
    expect([...next.expandedDirs()]).toEqual(["/a/b"]);
  });

  it("ignores malformed stored view and folders", () => {
    const state = stateOn(fakeStorage('{"activeView":5,"expandedDirs":["/a",3]}'));
    expect(state.activeView()).toBe("spaces");
    expect([...state.expandedDirs()]).toEqual(["/a"]);
  });
});

describe("stored plugin panes", () => {
  it("reads the name per pane id and drops malformed entries", () => {
    expect(
      parseLayout('{"pluginPanes":{"w1:p5":"board","w1:p6":3,"w1:p7":""}}').pluginPanes,
    ).toEqual({
      "w1:p5": "board",
    });
    expect(parseLayout('{"pluginPanes":["x"]}').pluginPanes).toBeUndefined();
    expect(parseLayout("{}").pluginPanes).toBeUndefined();
  });
});

describe("settings view state", () => {
  it("round-trips the selected page and the collapsed groups", () => {
    const storage = fakeStorage();
    const state = stateOn(storage);
    expect(state.settingsPage()).toBeNull();
    state.selectSettingsPage("server");
    state.setSettingsCollapsed(["workspace", "backend"]);
    state.setSettingsCollapsed(["workspace"]);
    const stored = storage.data.get(UI_STATE_KEY)!;
    expect(parseLayout(stored).settingsPage).toBe("server");
    expect(parseLayout(stored).settingsCollapsed).toEqual(["workspace"]);
    state.setSettingsCollapsed([]);
    expect(parseLayout(storage.data.get(UI_STATE_KEY)!).settingsCollapsed).toBeUndefined();
  });

  it("ignores malformed stored values", () => {
    const layout = parseLayout(
      JSON.stringify({ settingsPage: 3, settingsCollapsed: ["a", 1, "", "a"] }),
    );
    expect(layout.settingsPage).toBeUndefined();
    expect(layout.settingsCollapsed).toEqual(["a"]);
    expect(
      parseLayout(JSON.stringify({ settingsCollapsed: "x" })).settingsCollapsed,
    ).toBeUndefined();
  });
});

describe("hooks offer state", () => {
  it("is open until declined, then remembered", () => {
    const storage = fakeStorage();
    const state = stateOn(storage);
    expect(state.hooksOfferDismissed()).toBe(false);
    state.dismissHooksOffer();
    expect(parseLayout(storage.data.get(UI_STATE_KEY)!).hooksOfferDismissed).toBe(true);
    expect(stateOn(storage).hooksOfferDismissed()).toBe(true);
  });

  it("remembers the agents whose hooks were seen installed", () => {
    const storage = fakeStorage();
    const state = stateOn(storage);
    state.setHooksSeen(["claude", "copilot"], []);
    state.setHooksSeen([], ["copilot"]);
    expect(stateOn(storage).hooksSeen()).toEqual(["claude"]);
    expect(parseLayout(JSON.stringify({ hooksSeen: ["a", 1, "a"] })).hooksSeen).toEqual(["a"]);
  });

  it("ignores a malformed stored value", () => {
    expect(
      parseLayout(JSON.stringify({ hooksOfferDismissed: "yes" })).hooksOfferDismissed,
    ).toBeUndefined();
  });
});

describe("GitHub empty repositories", () => {
  it("are hidden until shown, then remembered", () => {
    const storage = fakeStorage();
    const state = stateOn(storage);
    expect(state.githubShowEmpty()).toBe(false);
    state.setGithubShowEmpty(true);
    expect(parseLayout(storage.data.get(UI_STATE_KEY)!).githubShowEmpty).toBe(true);
    expect(stateOn(storage).githubShowEmpty()).toBe(true);
    state.setGithubShowEmpty(false);
    expect(stateOn(storage).githubShowEmpty()).toBe(false);
    expect(parseLayout(JSON.stringify({ githubShowEmpty: "yes" })).githubShowEmpty).toBeUndefined();
  });
});

describe("agent board chips (#1372)", () => {
  it("are remembered per window, cleaned on load and dropped when empty", () => {
    const storage = fakeStorage();
    const state = stateOn(storage);
    expect(state.agentBoardChips().spaces).toEqual([]);
    state.setAgentBoardChips({ spaces: ["api"], repos: [], machines: ["box"] });
    expect(stateOn(storage).agentBoardChips()).toEqual({
      spaces: ["api"],
      repos: [],
      machines: ["box"],
    });
    const junk = { agentBoardChips: { spaces: ["a", "a", 3, ""], repos: "x" } };
    expect(parseLayout(JSON.stringify(junk)).agentBoardChips).toEqual({
      spaces: ["a"],
      repos: [],
      machines: [],
    });
    state.setAgentBoardChips({ spaces: [], repos: [], machines: [] });
    expect(parseLayout(storage.data.get(UI_STATE_KEY)!).agentBoardChips).toBeUndefined();
  });
});

describe("pinned spaces (#710)", () => {
  it("pins, unpins and persists", () => {
    const storage = fakeStorage();
    const ui = stateOn(storage);
    ui.setSpacePinned("w1", true);
    ui.setSpacePinned("w1", true);
    ui.setSpacePinned("w2", true);
    expect(ui.pinnedSpaces()).toEqual(["w1", "w2"]);
    expect(JSON.parse(storage.data.get(UI_STATE_KEY)!).pinnedSpaces).toEqual(["w1", "w2"]);
    ui.setSpacePinned("w1", false);
    expect(stateOn(storage).pinnedSpaces()).toEqual(["w2"]);
  });

  it("validates the stored ids on load", () => {
    const ui = stateOn(fakeStorage(JSON.stringify({ pinnedSpaces: ["w1", 3, "", "w1", "w2"] })));
    expect(ui.pinnedSpaces()).toEqual(["w1", "w2"]);
    expect(stateOn(fakeStorage(JSON.stringify({ pinnedSpaces: "w1" }))).pinnedSpaces()).toEqual([]);
  });

  it("prunes the pins of closed spaces and saves only on a change", () => {
    const storage = fakeStorage(JSON.stringify({ pinnedSpaces: ["w1", "w2"] }));
    const ui = stateOn(storage);
    ui.prunePinnedSpaces(["w1", "w2", "w3"]);
    expect(storage.data.get(UI_STATE_KEY)).toContain("w2");
    ui.prunePinnedSpaces(["w2"]);
    expect(ui.pinnedSpaces()).toEqual(["w2"]);
    expect(JSON.parse(storage.data.get(UI_STATE_KEY)!).pinnedSpaces).toEqual(["w2"]);
  });
});

describe("recent spaces (#712)", () => {
  it("stores the focus time and persists it", () => {
    const storage = fakeStorage();
    const ui = stateOn(storage);
    ui.touchSpace("w1", 100);
    ui.touchSpace("w2", 200);
    ui.touchSpace("w1", 300);
    expect(ui.recentSpaces()).toEqual({ w1: 300, w2: 200 });
    expect(stateOn(storage).recentSpaces()).toEqual({ w1: 300, w2: 200 });
  });

  it("keeps the newest 200", () => {
    const ui = stateOn(fakeStorage());
    for (let i = 1; i <= 205; i++) ui.touchSpace(`w${i}`, i);
    const ids = Object.keys(ui.recentSpaces());
    expect(ids).toHaveLength(200);
    expect(ids).toContain("w205");
    expect(ids).not.toContain("w5");
  });

  it("drops invalid entries on load", () => {
    const ui = stateOn(
      fakeStorage(JSON.stringify({ recentSpaces: { w1: 5, w2: "x", "": 3, w3: -1 } })),
    );
    expect(ui.recentSpaces()).toEqual({ w1: 5 });
    expect(stateOn(fakeStorage(JSON.stringify({ recentSpaces: [1] }))).recentSpaces()).toEqual({});
  });

  it("prunes closed spaces and saves only on a change", () => {
    const storage = fakeStorage(JSON.stringify({ recentSpaces: { w1: 1, w2: 2 } }));
    const ui = stateOn(storage);
    ui.pruneRecentSpaces(["w1", "w2"]);
    ui.pruneRecentSpaces(["w2"]);
    expect(ui.recentSpaces()).toEqual({ w2: 2 });
    expect(JSON.parse(storage.data.get(UI_STATE_KEY)!).recentSpaces).toEqual({ w2: 2 });
  });
});
