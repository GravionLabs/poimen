// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE, UiState } from "../core/ui-state";
import { ConflictBar } from "../file-preview/conflict-bar";
import type { FilePreviewData } from "../file-preview/preview-model";
import { FileTree } from "../file-tree/file-tree";
import type { FsEntry } from "../file-tree/file-watch";
import { TabBar } from "../ui/helix-candidates/tab-bar/tab-bar";
import { PaneEditorFile } from "./file-view";
import { PaneEditor } from "./pane-editor";
import { PaneEditorStates } from "./pane-editor-state";
import { QuickOpen } from "./quick-open";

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

const entry = (name: string, kind: "dir" | "file"): FsEntry => ({ name, kind, ignored: false });
const listings: Record<string, FsEntry[]> = {
  "/work/alpha/": [entry("src", "dir"), entry("README.md", "file")],
  "/work/alpha/src": [entry("main.rs", "file")],
};
const contents: Record<string, FilePreviewData> = {
  "/work/alpha/README.md": { state: "text", text: "# Alpha", size: 7, hash: "a" },
  "/work/alpha/src/main.rs": { state: "text", text: "fn main() {}", size: 12, hash: "b" },
};

beforeEach(() => {
  TestBed.resetTestingModule();
  tauri.reset();
  tauri.answer("fs_pane_root", () => "/work/alpha");
  tauri.answer("fs_list", (a) => listings[`${a!["root"] as string}/${a!["dir"] as string}`] ?? []);
  tauri.answer("preview_read", (a) => contents[a!["path"] as string]);
  tauri.answer("fs_search", () => []);
  tauri.answer("repo_prefix", () => "");
  tauri.answer("changes_list", () => ({ base: "main", scope: "base", from: "a", files: [] }));
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: null },
      {
        provide: SpacesStore,
        useValue: {
          panes: signal(
            new Map([
              ["t1", { terminal_id: "t1", tab_id: "tab1", space_id: "s1", cwd: "/work/alpha" }],
            ]),
          ),
          all: () => ({ tabs: [] }),
          snapshot: () => ({ tabs: [], terminals: [], spaces: [] }),
          pane: () => ({ terminal_id: "t1", tab_id: "tab1", space_id: "s1", cwd: "/work/alpha" }),
          refresh: () => Promise.resolve(),
        },
      },
      { provide: SettingsStore, useValue: { settings: signal(DEFAULT_SETTINGS) } },
      { provide: SpaceActions, useValue: { notify: () => {} } },
    ],
  });
  for (const component of [PaneEditor, FileTree, PaneEditorFile, QuickOpen, TabBar, ConflictBar]) {
    TestBed.overrideComponent(component, { set: { styleUrl: undefined, styles: [] } });
  }
});

async function settle(fixture: ComponentFixture<unknown>) {
  for (let i = 0; i < 6; i++) {
    fixture.detectChanges();
    await new Promise<void>((r) => queueMicrotask(r));
    await fixture.whenStable();
  }
  fixture.detectChanges();
}

async function render() {
  const fixture = TestBed.createComponent(PaneEditor);
  fixture.componentRef.setInput("paneId", "t1");
  await settle(fixture);
  const el = fixture.nativeElement as HTMLElement;
  const row = (name: string) =>
    [...el.querySelectorAll<HTMLElement>(".hx-tree-node-label")].find(
      (n) => n.textContent!.trim() === name,
    )!;
  const click = async (target: Element) => {
    (target as HTMLElement).click();
    await settle(fixture);
  };
  const source = () =>
    vi.waitFor(() => {
      fixture.detectChanges();
      const content = el.querySelector(".cm-content");
      if (!content) throw new Error("no source view yet");
      return content;
    });
  return { row, click, source };
}

describe("PaneEditor layout (#1407)", () => {
  it("restores the stored layout and drops a file the backend reports missing", async () => {
    TestBed.inject(UiState).paneEditors.set("t1", {
      root: "/work/alpha",
      active: "src/main.rs",
      expanded: ["src"],
      treeWidth: 300,
      scroll: {},
      files: [
        { path: "gone.md", pinned: false },
        { path: "src/main.rs", pinned: true },
      ],
    });
    tauri.answer("preview_read", (a) => {
      const path = a!["path"] as string;
      if (path.endsWith("/gone.md")) throw "The file does not exist";
      return contents[path];
    });
    const view = await render();
    expect(TestBed.inject(PaneEditorStates).of("t1").files()).toEqual([
      { path: "/work/alpha/src/main.rs", pinned: true },
    ]);
    expect((await view.source()).textContent).toBe("fn main() {}");
  });

  it("stores its layout as its file tabs change", async () => {
    const view = await render();
    await view.click(view.row("README.md"));
    expect(TestBed.inject(UiState).paneEditors.stored()["t1"]?.files).toEqual([
      { path: "README.md", pinned: false },
    ]);
  });
});
