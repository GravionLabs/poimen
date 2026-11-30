// @vitest-environment jsdom
import { signal, type Provider } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { By } from "@angular/platform-browser";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Attention } from "../core/attention";
import { EditorTabs, previewTab } from "../core/editor-tabs";
import { PaneEditorOpener } from "../core/pane-editor";
import type { Space, SpaceNode, Terminal } from "../core/snapshot";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { FileTree } from "../file-tree/file-tree";
import { ActiveSpace } from "./active-space";
import { FilesSection } from "./files-section";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

beforeEach(() => tauri.reset());

async function render(extra: Provider[] = [], panes = signal(new Map<string, Terminal>())) {
  const space: Space = {
    space_id: "a",
    label: "a",
    number: 1,
    agent_status: "unknown",
    cwd: "/work/a",
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: { getItem: () => null, setItem: () => undefined } },
      { provide: ActiveSpace, useValue: { space: signal(space) } },
      { provide: SpacesStore, useValue: { spaces: signal<SpaceNode[]>([]), panes } },
      { provide: Attention, useValue: { lastChanges: signal([]) } },
      ...extra,
    ],
  });
  TestBed.overrideComponent(FileTree, { set: { styleUrl: undefined, styles: [] } });
  const fixture = TestBed.createComponent(FilesSection);
  const el = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    for (let i = 0; i < 8; i++) {
      TestBed.tick();
      await fixture.whenStable();
      await Promise.resolve();
    }
    fixture.detectChanges();
  };
  await settle();
  const tree = () =>
    fixture.debugElement.query(By.directive(FileTree)).componentInstance as FileTree;
  return { fixture, el, settle, tree };
}

describe("space panel: files", () => {
  it("shows the tree of the space's directory and opens preview and pinned tabs", async () => {
    tauri.answer("fs_list", () => [
      { name: "a.md", kind: "file", ignored: false },
      { name: "b.md", kind: "file", ignored: false },
    ]);
    const { fixture, el } = await render();
    expect(fixture.debugElement.query(By.directive(FileTree))).not.toBeNull();
    expect(tauri.calls("fs_list")).toEqual([{ root: "/work/a", dir: "", hidden: true }]);
    const row = (name: string) => el.querySelector<HTMLElement>(`[data-path="${name}"]`)!;
    const tabs = TestBed.inject(EditorTabs);
    const open = () => tabs.tabs().map((t) => [t.paneId, t.pinned]);
    row("a.md").click();
    row("b.md").click();
    expect(open()).toEqual([[previewTab("/work/a/b.md"), false]]);
    row("b.md").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    row("a.md").click();
    expect(open()).toEqual([
      [previewTab("/work/a/b.md"), true],
      [previewTab("/work/a/a.md"), false],
    ]);
  });

  it("opens a file in the editor of a pane whose root holds it", async () => {
    tauri.answer("fs_pane_file", (args) =>
      args!["pane"] === "t2" ? { root: "/work/a", path: "a.md" } : null,
    );
    const openFile = vi.fn(() => true);
    const fail = vi.fn();
    const panes = signal(
      new Map(
        ["t1", "t2"].map((id) => [id, { terminal_id: id, space_id: "a" } as Terminal] as const),
      ),
    );
    const { tree, settle } = await render(
      [
        { provide: PaneEditorOpener, useValue: { openFile } },
        { provide: SpaceActions, useValue: { fail } },
      ],
      panes,
    );
    tree().paneEditorRequested.emit("a.md");
    await settle();
    expect(tauri.calls("fs_pane_file")).toEqual([
      { pane: "t1", path: "/work/a/a.md" },
      { pane: "t2", path: "/work/a/a.md" },
    ]);
    expect(openFile).toHaveBeenCalledWith("t2", { root: "/work/a", path: "a.md" }, {});
    expect(fail).not.toHaveBeenCalled();
    tauri.answer("fs_pane_file", () => null);
    tree().paneEditorRequested.emit("b.md");
    await settle();
    expect(openFile).toHaveBeenCalledTimes(1);
    expect(fail).toHaveBeenCalledWith(
      "Open in pane editor: no pane of the space has this file below its root",
    );
  });
});
