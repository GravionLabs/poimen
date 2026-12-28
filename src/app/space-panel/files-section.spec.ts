// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { By } from "@angular/platform-browser";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import { Attention } from "../core/attention";
import { EditorTabs, previewTab } from "../core/editor-tabs";
import type { Space, SpaceNode } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { UI_STORAGE } from "../core/ui-state";
import { FileTree } from "../file-tree/file-tree";
import { ActiveSpace } from "./active-space";
import { FilesSection } from "./files-section";
import { FakeTauriBridge } from "../../testing/fake-tauri-bridge";
import { TauriBridge } from "../core/tauri";

const tauri = new FakeTauriBridge();

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

beforeEach(() => tauri.reset());

describe("space panel: files", () => {
  it("shows the tree of the space's directory and opens preview and pinned tabs", async () => {
    tauri.answer("fs_list", () => [
      { name: "a.md", kind: "file", ignored: false },
      { name: "b.md", kind: "file", ignored: false },
    ]);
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
        { provide: TauriBridge, useValue: tauri },
        { provide: UI_STORAGE, useValue: { getItem: () => null, setItem: () => undefined } },
        { provide: ActiveSpace, useValue: { space: signal(space) } },
        {
          provide: SpacesStore,
          useValue: { spaces: signal<SpaceNode[]>([]), panes: signal(new Map()) },
        },
        { provide: Attention, useValue: { lastChanges: signal([]) } },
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
});
