// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { overrideEditors } from "../settings-view/settings-editors.mock";
import { SettingsView } from "../settings-view/settings-view";
import { provideAppearanceSettings } from "../settings-view/appearance-settings";
import { EditorTabs, GITHUB_TAB, SETTINGS_TAB, parseEditor, tabKind } from "./editor-tabs";
import { tauri } from "./tauri.mock";
import { UI_STORAGE, UI_STATE_KEY, UiState } from "./ui-state";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

describe("settings tab", () => {
  let tabs: EditorTabs;
  const ids = () => tabs.tabs().map((t) => t.paneId);

  beforeEach(() => {
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({ providers: [{ provide: UI_STORAGE, useValue: null }] });
    tabs = TestBed.inject(EditorTabs);
  });

  it("tells the settings tab from a pane", () => {
    expect(tabKind(SETTINGS_TAB)).toBe("settings");
    expect(tabKind("w1-p1")).toBe("pane");
  });

  it("opens one pinned settings tab and only activates it afterwards", () => {
    tabs.open("a", true);
    tabs.openSettings();
    expect(tabs.activeId()).toBe(SETTINGS_TAB);
    tabs.activate("a");
    tabs.openSettings();
    expect(ids()).toEqual(["a", SETTINGS_TAB]);
    expect(tabs.activeId()).toBe(SETTINGS_TAB);
    expect(tabs.tabs()[1].pinned).toBe(true);
  });

  it("opens the settings tab on a given page (deep link)", () => {
    tabs.openSettings("notifications");
    expect(tabs.activeId()).toBe(SETTINGS_TAB);
    expect(TestBed.inject(UiState).settingsPage()).toBe("notifications");
    tabs.openSettings();
    expect(TestBed.inject(UiState).settingsPage()).toBe("notifications");
  });

  it("is neither replaced by a preview pane nor replaces one", () => {
    tabs.open("a");
    tabs.openSettings();
    tabs.open("b");
    expect(ids()).toEqual(["b", SETTINGS_TAB]);
  });

  it("survives pruning of panes herdr no longer has", () => {
    tabs.open("a", true);
    tabs.openSettings();
    expect(tabs.prune(new Set())).toEqual(["a"]);
    expect(ids()).toEqual([SETTINGS_TAB]);
  });

  it("closes like any tab and opens again", () => {
    tabs.openSettings();
    tabs.close(SETTINGS_TAB);
    expect(tabs.openIds().size).toBe(0);
    tabs.openSettings();
    expect(tabs.activeId()).toBe(SETTINGS_TAB);
  });
});

describe("settings tab deep links through the settings view", () => {
  const data = new Map<string, string>();

  /** The settings view as the tab shows it, with `stored` as the persisted UI state. */
  function render(stored: object = {}) {
    tauri.reset();
    data.clear();
    data.set(UI_STATE_KEY, JSON.stringify(stored));
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [
        provideAppearanceSettings(),
        {
          provide: UI_STORAGE,
          useValue: {
            getItem: (k: string) => data.get(k) ?? null,
            setItem: (k: string, v: string) => void data.set(k, v),
          },
        },
      ],
    });
    TestBed.overrideComponent(SettingsView, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/settings-view/settings-view.html", "utf8"),
      },
    });
    overrideEditors();
    const tabs = TestBed.inject(EditorTabs);
    const fixture = TestBed.createComponent(SettingsView);
    fixture.detectChanges();
    const host = fixture.nativeElement as HTMLElement;
    const open = (page?: string) => {
      tabs.openSettings(page);
      fixture.detectChanges();
      return host.querySelector("h1")!.textContent!.replace(/\s+/g, " ").trim();
    };
    return { fixture, host, tabs, open };
  }

  beforeEach(() => vi.spyOn(console, "warn").mockImplementation(() => undefined));

  it("opens the tab on the page of the deep link", () => {
    const { tabs, open } = render();
    expect(open("machines")).toBe("Backend › Machines");
    expect(tabs.activeId()).toBe(SETTINGS_TAB);
    expect(open("schedules")).toBe("Workspace › Schedules");
    expect(open()).toBe("Workspace › Schedules");
  });

  it("opens a retired page id on its replacement", () => {
    const { open } = render();
    expect(open("color-scheme")).toBe("Appearance & Behavior › Appearance");
    expect(open("herdr")).toBe("Backend › Server");
    expect(open("space-layout")).toBe("Workspace › Layouts");
  });

  it("applies the persisted collapsed groups and persists a change", () => {
    const { fixture, host } = render({ settingsCollapsed: ["workspace"] });
    const node = (key: string) =>
      host.querySelector<HTMLElement>(`[role="treeitem"][data-key="${key}"]`);
    expect(node("g:workspace")!.getAttribute("aria-expanded")).toBe("false");
    expect(node("p:explorer")).toBeNull();
    node("g:backend")!.querySelector<HTMLElement>(".hx-tree-node-content")!.click();
    fixture.detectChanges();
    expect(node("p:server")).toBeNull();
    expect(JSON.parse(data.get(UI_STATE_KEY)!).settingsCollapsed).toEqual(["workspace", "backend"]);
  });
});

describe("restoring a layout of the removed plugin integration", () => {
  const layout = { kind: "group", id: 1 };
  const editor = (tabs: string[], activeId: string | null) => ({
    groups: [{ id: 1, tabs: tabs.map((paneId) => ({ paneId, pinned: true })), activeId }],
    layout,
    focusedId: 1,
  });
  const restore = (stored: object) => {
    const data = new Map<string, string>([[UI_STATE_KEY, JSON.stringify(stored)]]);
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [
        {
          provide: UI_STORAGE,
          useValue: {
            getItem: (k: string) => data.get(k) ?? null,
            setItem: (k: string, v: string) => void data.set(k, v),
          },
        },
      ],
    });
    return TestBed.inject(EditorTabs);
  };

  it("has no board tab kind any more", () => {
    expect(tabKind("poimen:deliver-board")).toBe("pane");
    expect(tabKind(SETTINGS_TAB)).toBe("settings");
  });

  it("opens the GitHub tab for a stored board tab, keeping it active", () => {
    const tabs = restore({ editor: editor(["a", "poimen:deliver-board"], "poimen:deliver-board") });
    expect(tabs.tabs().map((t) => t.paneId)).toEqual(["a", GITHUB_TAB]);
    expect(tabs.activeId()).toBe(GITHUB_TAB);
  });

  it("merges a stored board tab with an open GitHub tab", () => {
    const parsed = parseEditor(
      editor([GITHUB_TAB, "poimen:deliver-board"], "poimen:deliver-board"),
    );
    expect(parsed?.groups[0].tabs.map((t) => t.paneId)).toEqual([GITHUB_TAB]);
    expect(parsed?.groups[0].activeId).toBe(GITHUB_TAB);
  });

  it("drops the tabs of stored plugin panes and picks another active tab", () => {
    const tabs = restore({
      editor: editor(["a", "w1:p5", "b"], "w1:p5"),
      pluginPanes: { "w1:p5": "board" },
    });
    expect(tabs.tabs().map((t) => t.paneId)).toEqual(["a", "b"]);
    expect(tabs.activeId()).toBe("a");
  });

  it("restores an empty editor when only a plugin pane tab was open", () => {
    const tabs = restore({ editor: editor(["w1:p5"], "w1:p5"), pluginPanes: { "w1:p5": "x" } });
    expect(tabs.tabs()).toEqual([]);
    expect(tabs.activeId()).toBeNull();
  });

  it("still rejects an active tab that was never stored", () => {
    expect(parseEditor(editor(["a"], "zzz"))).toBeNull();
  });
});
