// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorTabs } from "../core/editor-tabs";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { qualifyId, type Terminal } from "../core/snapshot";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { PaneEditorStates } from "../pane-editor/pane-editor-state";
import { fileLinkMenu, FileLinkActions } from "./file-link-actions";
import type { FileLinkTarget } from "./file-links";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const ids = (changed: boolean, pane = "t1") =>
  fileLinkMenu(changed, pane).flatMap((g) => g.items.map((e) => e.id));

describe("fileLinkMenu", () => {
  it("offers the editor, the pane editor and the preview for any file", () => {
    expect(ids(false)).toEqual(["open", "pane-editor", "preview"]);
  });

  it("adds Show in Changes for a changed file, with the same groups on every call", () => {
    expect(ids(true)).toEqual(["open", "pane-editor", "preview", "changes"]);
    expect(fileLinkMenu(true, "t1")).toBe(fileLinkMenu(true, "t2"));
  });

  it("has no pane editor on a remote pane", () => {
    const remote = qualifyId("box", "t1");
    expect(ids(false, remote)).toEqual(["open", "preview"]);
    expect(ids(true, remote)).toEqual(["open", "preview", "changes"]);
  });
});

describe("FileLinkActions", () => {
  const settings = signal(DEFAULT_SETTINGS);
  const panes = new Map([["t1", { terminal_id: "t1", tab_id: "tab1" } as Terminal]]);
  const target: FileLinkTarget = {
    file: { path: "/work/alpha/./src/main.rs", repo: { root: "/work/alpha", rel: "src/main.rs" } },
    line: 12,
    column: 3,
  };
  const actions = () => TestBed.inject(FileLinkActions);
  const editor = () => TestBed.inject(EditorTabs);
  const tabs = () =>
    editor()
      .groups()
      .flatMap((g) => g.tabs.map((t) => t.paneId));
  const state = () => TestBed.inject(PaneEditorStates).of("t1");
  const inPaneEditor = () =>
    settings.set({ ...DEFAULT_SETTINGS, fileLinksOpen: "pane-editor" as const });

  beforeEach(() => {
    TestBed.resetTestingModule();
    tauri.reset();
    settings.set(DEFAULT_SETTINGS);
    tauri.answer("fs_pane_file", () => ({ root: "/work/alpha", path: "src/main.rs" }));
    tauri.answer("changes_list", () => ({ files: [{ path: "src/main.rs" }] }));
    tauri.answer("open_in_editor", () => null);
    TestBed.configureTestingModule({
      providers: [
        { provide: UI_STORAGE, useValue: null },
        { provide: SpacesStore, useValue: { panes: () => panes, all: () => ({ tabs: [] }) } },
        { provide: SettingsStore, useValue: { settings } },
        { provide: SpaceActions, useValue: { notify: vi.fn() } },
      ],
    });
  });

  it("answers a click with the menu to show while links open externally", async () => {
    await expect(actions().click("t1", target)).resolves.toBe(true);
    await expect(actions().click("t1", { file: { path: "/tmp/x" } })).resolves.toBe(false);
    expect(tauri.calls("fs_pane_file")).toEqual([]);
    expect(tabs()).toEqual([]);
  });

  it("opens the external editor at the position from the menu", () => {
    actions().pick("open", target, "t1");
    expect(tauri.calls("open_in_editor")).toEqual([
      { path: "/work/alpha/./src/main.rs", line: 12, column: 3 },
    ]);
  });

  it("opens the pane editor at line and column on a click with the setting", async () => {
    inPaneEditor();
    await expect(actions().click("t1", target)).resolves.toBeNull();
    expect(tauri.calls("fs_pane_file")).toEqual([
      { pane: "t1", path: "/work/alpha/./src/main.rs" },
    ]);
    expect(tabs()).toEqual(["t1", "editor:t1"]);
    expect(editor().activeId()).toBe("editor:t1");
    expect(state().root()).toBe("/work/alpha");
    expect(state().file()).toBe("/work/alpha/src/main.rs");
    expect(state().position()).toEqual({ path: "/work/alpha/src/main.rs", line: 12, column: 3 });
    expect(tauri.calls("open_in_editor")).toEqual([]);
  });

  it("focuses the open editor, switches its root and starts at column 1 without one", async () => {
    inPaneEditor();
    await actions().click("t1", target);
    editor().activate("t1");
    state().switchTo("/work/old");
    await actions().click("t1", { ...target, line: 4, column: undefined });
    expect(tabs()).toEqual(["t1", "editor:t1"]);
    expect(editor().activeId()).toBe("editor:t1");
    expect(state().root()).toBe("/work/alpha");
    expect(state().position()).toMatchObject({ line: 4, column: 1 });
  });

  it("keeps the tree of the same root and scrolls nowhere without a line", async () => {
    const tree = () => state().tree();
    actions().pick("pane-editor", target, "t1");
    await vi.waitFor(() => expect(state().file()).not.toBeNull());
    const before = tree();
    await actions().openInPaneEditor("t1", { file: target.file });
    expect(tree()).toBe(before);
    expect(state().position()).toBeNull();
  });

  it.each([
    ["outside the pane root", () => null],
    [
      "the backend cannot place",
      () => {
        throw "The pane has no directory";
      },
    ],
  ])("shows a file %s in the preview tab", async (_, answer) => {
    inPaneEditor();
    tauri.answer("fs_pane_file", answer);
    await actions().click("t1", target);
    expect(tabs()).toEqual(["preview:/work/alpha/./src/main.rs"]);
  });

  it("shows the file of a pane that is gone in the preview tab", async () => {
    await actions().openInPaneEditor("gone", target);
    expect(tabs()).toEqual(["preview:/work/alpha/./src/main.rs"]);
  });
});
