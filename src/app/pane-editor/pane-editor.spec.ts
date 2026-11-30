// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorTabs } from "../core/editor-tabs";
import { PANE_EDITOR_REMOTE_REASON, PaneEditorOpener } from "../core/pane-editor";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { qualifyId, type Terminal } from "../core/snapshot";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { FileTree } from "../file-tree/file-tree";
import type { FsEntry } from "../file-tree/file-watch";
import type { FilePreviewData } from "../file-preview/preview-model";
import { PaneEditorFile } from "./file-view";
import { PaneEditor } from "./pane-editor";
import { PaneEditorStates, TREE_MAX_WIDTH, TREE_MIN_WIDTH } from "./pane-editor-state";
import { QuickOpen } from "./quick-open";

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

const dir = (name: string, ignored = false): FsEntry => ({
  name,
  kind: "dir",
  ignored,
});
const file = (name: string, ignored = false): FsEntry => ({
  name,
  kind: "file",
  ignored,
});
const text = (data: string): FilePreviewData => ({
  state: "text",
  text: data,
  size: data.length,
  hash: data,
});

/** Listings by `root` + `/` + `dir`, files by path, as the backend answers. */
let listings: Record<string, FsEntry[]>;
let files: Record<string, FilePreviewData>;
let paneRoot: string;

const panes = signal(new Map<string, Terminal>());
const notices: string[] = [];
const settings = signal(DEFAULT_SETTINGS);
const tabs = signal<{ tab_id: string; root?: unknown }[]>([]);

const terminal = (id: string, extra: Partial<Terminal> = {}) =>
  ({
    terminal_id: id,
    tab_id: "tab1",
    space_id: "s1",
    cwd: "/work/alpha",
    ...extra,
  }) as Terminal;

const setPanes = (...list: Terminal[]) => panes.set(new Map(list.map((p) => [p.terminal_id, p])));

beforeEach(async () => {
  // The view of the test before ends its watches after the answer: forget those calls too.
  TestBed.resetTestingModule();
  await new Promise<void>((r) => queueMicrotask(r));
  tauri.reset();
  notices.length = 0;
  settings.set(DEFAULT_SETTINGS);
  tabs.set([]);
  setPanes(terminal("t1"));
  paneRoot = "/work/alpha";
  listings = {
    "/work/alpha/": [dir("src"), file("README.md"), file("app.bin"), file("build.log", true)],
    "/work/alpha/src": [file("main.rs")],
    "/work/beta/": [file("beta.txt")],
  };
  files = {
    "/work/alpha/README.md": text("# Alpha"),
    "/work/alpha/src/main.rs": text("fn main() {}"),
    "/work/alpha/app.bin": { state: "binary", size: 2048 },
    "/work/alpha/build.log": {
      state: "too_large",
      size: 2097152,
      limit: 1048576,
    },
  };
  tauri.answer("fs_pane_root", () => paneRoot);
  tauri.answer("fs_search", () => []);
  tauri.answer("fs_list", (a) => {
    const listed = listings[`${a!["root"] as string}/${a!["dir"] as string}`];
    if (!listed) throw "The directory does not exist";
    return listed;
  });
  tauri.answer("preview_read", (a) => files[a!["path"] as string]);
  tauri.answer("repo_prefix", () => "");
  tauri.answer("changes_list", () => ({
    base: "main",
    scope: "base",
    from: "a",
    files: [{ path: "README.md", status: "modified", conflicted: false, old_path: null }],
  }));
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: null },
      {
        provide: SpacesStore,
        useValue: { panes, all: () => ({ tabs: tabs() }) },
      },
      { provide: SettingsStore, useValue: { settings } },
      {
        provide: SpaceActions,
        useValue: { notify: (m: string) => notices.push(m) },
      },
    ],
  });
  for (const component of [PaneEditor, FileTree, PaneEditorFile, QuickOpen]) {
    TestBed.overrideComponent(component, {
      set: { styleUrl: undefined, styles: [] },
    });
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

async function render(paneId = "t1") {
  const fixture = TestBed.createComponent(PaneEditor);
  fixture.componentRef.setInput("paneId", paneId);
  await settle(fixture);
  const el = fixture.nativeElement as HTMLElement;
  const items = () => [...el.querySelectorAll<HTMLElement>('[role="treeitem"]')];
  const label = (item: Element) => item.querySelector(".hx-tree-node-label")!.textContent!.trim();
  const item = (name: string) => items().find((i) => label(i) === name)!;
  const row = (name: string) => item(name).querySelector<HTMLElement>(".hx-tree-node-label")!;
  const click = async (target: Element) => {
    (target as HTMLElement).click();
    await settle(fixture);
  };
  const key = async (target: Element, name: string) => {
    target.dispatchEvent(new KeyboardEvent("keydown", { key: name, bubbles: true }));
    await settle(fixture);
  };
  const button = (name: string) =>
    [...el.querySelectorAll("button")].find((b) => b.textContent!.trim() === name)!;
  /** The text of the source view once it is there (the view loads lazily). */
  const source = () =>
    vi.waitFor(() => {
      fixture.detectChanges();
      const content = el.querySelector(".cm-content");
      if (!content) throw new Error("no source view yet");
      return content;
    });
  return {
    fixture,
    el,
    names: () => items().map(label),
    item,
    row,
    click,
    key,
    button,
    source,
    settle: () => settle(fixture),
  };
}

describe("PaneEditorOpener", () => {
  const open = () => TestBed.inject(PaneEditorOpener);
  const editor = () => TestBed.inject(EditorTabs);
  const groups = () =>
    editor()
      .groups()
      .map((g) => g.tabs.map((t) => t.paneId));

  it("opens the editor beside the pane and focuses it when asked again", () => {
    editor().open("t1", true);
    open().open("t1");
    editor().activate("t1");
    open().openActive();
    expect(groups()).toEqual([["t1"], ["editor:t1"]]);
    expect(editor().activeId()).toBe("editor:t1");
    open().openActive();
    expect(groups()).toEqual([["t1"], ["editor:t1"]]);
  });

  it("places it as the setting says", () => {
    settings.set({ ...DEFAULT_SETTINGS, paneEditorPlacement: "same-group" });
    open().open("t1");
    expect(groups()).toEqual([["t1", "editor:t1"]]);
  });

  it("goes beside the tab of a split tab that shows the pane", () => {
    setPanes(terminal("t1"), terminal("t2"));
    tabs.set([
      {
        tab_id: "tab1",
        root: {
          kind: "split",
          split_id: "x",
          direction: "right",
          ratio: 0.5,
          children: [
            { kind: "terminal", terminal_id: "t1" },
            { kind: "terminal", terminal_id: "t2" },
          ],
        },
      },
    ]);
    editor().open("t1", true);
    open().open("t2");
    expect(groups()).toEqual([["t1"], ["editor:t2"]]);
  });

  it("says why nothing opens without a pane or for a remote one", () => {
    const remote = qualifyId("box", "t9");
    setPanes(terminal(remote, { machine: "box" }));
    open().openActive();
    open().open(remote);
    expect(groups()).toEqual([[]]);
    expect(notices).toEqual([
      "Open Pane Editor: there is no focused pane",
      `Open Pane Editor: ${PANE_EDITOR_REMOTE_REASON}`,
    ]);
  });
});

describe("PaneEditor", () => {
  it("shows the tree of the pane's root with ignored entries marked", async () => {
    const view = await render();
    expect(tauri.calls("fs_pane_root")).toEqual([{ pane: "t1" }]);
    expect(view.el.querySelector(".root")!.textContent).toBe("/work/alpha");
    expect(view.el.querySelector('[role="tree"]')!.getAttribute("aria-label")).toBe("Files");
    expect(view.names()).toEqual(["src", "app.bin", "build.log", "README.md"]);
    expect(view.row("build.log").classList).toContain("ignored");
    expect(view.row("README.md").classList).not.toContain("ignored");
    expect(tauri.calls("fs_watch")).toEqual([{ root: "/work/alpha", dir: "" }]);
    expect(view.el.textContent).toContain("Pick a file in the tree to read it.");
  });

  it("shows the git status of the pane's root in the shared tree", async () => {
    const view = await render();
    expect(tauri.calls("changes_list")).toEqual([{ dir: "/work/alpha", scope: "base" }]);
    expect(view.item("README.md").querySelector(".letter")!.textContent!.trim()).toBe("M");
  });

  it("lists and watches a folder while it is expanded, by click and by keyboard", async () => {
    const view = await render();
    await view.click(view.row("src"));
    expect(view.names()).toContain("main.rs");
    expect(tauri.calls("fs_watch")).toContainEqual({
      root: "/work/alpha",
      dir: "src",
    });
    await view.key(view.item("src"), "ArrowLeft");
    expect(view.item("src").getAttribute("aria-expanded")).toBe("false");
    expect(tauri.calls("fs_unwatch")).toEqual([{ root: "/work/alpha", dir: "src" }]);
    await view.key(view.item("src"), "ArrowRight");
    expect(view.item("src").getAttribute("aria-expanded")).toBe("true");
  });

  it("follows the changes of a watched folder", async () => {
    const view = await render();
    await view.click(view.row("src"));
    listings["/work/alpha/src"] = [file("lib.rs"), file("main.rs")];
    tauri.emit("fs-changed", { root: "/work/alpha", dir: "src" });
    await view.settle();
    expect(view.names()).toContain("lib.rs");
    listings["/work/alpha/"] = [file("README.md")];
    tauri.emit("fs-changed", { root: "/work/alpha", dir: "" });
    await view.settle();
    expect(view.names()).toEqual(["README.md"]);
    // The watch of the folder that is gone ends.
    expect(tauri.calls("fs_unwatch")).toEqual([{ root: "/work/alpha", dir: "src" }]);
  });

  it("shows a clicked file read-only in the source view, also by Enter", async () => {
    const view = await render();
    await view.click(view.row("README.md"));
    const content = await view.source();
    expect(content.textContent).toBe("# Alpha");
    expect(content.getAttribute("contenteditable")).toBe("false");
    await view.click(view.row("src"));
    await view.key(view.item("main.rs"), "Enter");
    await vi.waitFor(async () => {
      expect((await view.source()).textContent).toBe("fn main() {}");
    });
    expect(tauri.calls("preview_write")).toEqual([]);
  });

  it("reads the file again when its folder changes", async () => {
    const view = await render();
    await view.click(view.row("README.md"));
    await view.source();
    files["/work/alpha/README.md"] = text("# Beta");
    tauri.emit("fs-changed", { root: "/work/alpha", dir: "" });
    await view.settle();
    expect((await view.source()).textContent).toBe("# Beta");
  });

  it.each([
    ["app.bin", "Binary file (2.0 KiB)"],
    ["build.log", "Too large to preview (2.0 MiB, the limit is 1 MiB)"],
  ])("shows the preview's notice for %s", async (name, notice) => {
    const view = await render();
    await view.click(view.row(name));
    expect(view.el.querySelector("app-pane-editor-file")!.textContent).toContain(notice);
    expect(view.el.querySelector("app-source-view")).toBeNull();
  });

  it("offers to switch when the pane works in another root, and keeps the tree until then", async () => {
    const view = await render();
    await view.click(view.row("README.md"));
    paneRoot = "/work/beta";
    setPanes(terminal("t1", { foreground_cwd: "/work/beta" }));
    await view.settle();
    expect(view.el.querySelector(".moved")!.textContent).toContain(
      "The pane now works in /work/beta",
    );
    expect(view.names()).toContain("README.md");
    await view.click(view.button("Switch"));
    expect(view.el.querySelector(".moved")).toBeNull();
    expect(view.names()).toEqual(["beta.txt"]);
    expect(view.el.querySelector("app-pane-editor-file")).toBeNull();
    expect(tauri.calls("fs_unwatch")).toContainEqual({
      root: "/work/alpha",
      dir: "",
    });
  });

  it("keeps what it shows while a pane is hibernated or missing", async () => {
    const view = await render();
    setPanes(terminal("t1", { hibernated: true }));
    await view.settle();
    setPanes();
    await view.settle();
    expect(view.names()).toContain("README.md");
    expect(view.el.querySelector(".moved")).toBeNull();
  });

  it("says why there is no root and asks again on Retry", async () => {
    tauri.answer("fs_pane_root", () => {
      throw "The pane has no directory";
    });
    const view = await render();
    expect(view.el.textContent).toContain("The pane has no directory");
    tauri.answer("fs_pane_root", () => paneRoot);
    await view.click(view.button("Retry"));
    expect(view.names()).toContain("README.md");
  });

  it("collapses the tree and resizes it with the keyboard", async () => {
    const view = await render();
    const tree = view.el.querySelector<HTMLElement>("app-file-tree")!;
    const separator = () => view.el.querySelector<HTMLElement>('[role="separator"]')!;
    await view.key(separator(), "ArrowRight");
    expect(tree.style.width).toBe("250px");
    await view.key(separator(), "End");
    expect(tree.style.width).toBe(`${TREE_MAX_WIDTH}px`);
    await view.key(separator(), "Home");
    expect(tree.style.width).toBe(`${TREE_MIN_WIDTH}px`);
    await view.click(view.button("Hide files"));
    expect(tree.hidden).toBe(true);
    expect(separator()).toBeNull();
    await view.click(view.button("Show files"));
    expect(tree.hidden).toBe(false);
  });

  it("keeps folders and file while another tab shows, and drops them with the tab", async () => {
    const editor = TestBed.inject(EditorTabs);
    const states = TestBed.inject(PaneEditorStates);
    editor.openPaneEditor("t1");
    const first = await render();
    await first.click(first.row("src"));
    await first.click(first.row("main.rs"));
    first.fixture.destroy();
    await new Promise<void>((r) => queueMicrotask(r));
    // Every watch the view started ended with it.
    expect(tauri.calls("fs_unwatch")).toHaveLength(tauri.calls("fs_watch").length);
    const second = await render();
    expect(second.names()).toContain("main.rs");
    expect((await second.source()).textContent).toBe("fn main() {}");
    editor.close("editor:t1");
    await second.settle();
    expect(states.of("t1").root()).toBeNull();
  });

  const chord = async (view: Awaited<ReturnType<typeof render>>, target: Element) => {
    const event = new KeyboardEvent("keydown", {
      key: "p",
      ctrlKey: true,
      bubbles: true,
      cancelable: true,
    });
    target.dispatchEvent(event);
    await view.settle();
    return event;
  };

  it("opens quick open on its shortcut and shows the picked file", async () => {
    tauri.answer("fs_search", () => ["src/main.rs"]);
    const states = TestBed.inject(PaneEditorStates);
    const view = await render();
    expect(view.el.querySelector("app-quick-open")).toBeNull();
    const event = await chord(view, view.el.querySelector(".toggle-tree")!);
    expect(event.defaultPrevented).toBe(true);
    expect(tauri.calls("fs_search")[0]).toMatchObject({ root: "/work/alpha" });
    await view.key(view.el.querySelector("app-quick-open input")!, "Enter");
    expect(view.el.querySelector("app-quick-open")).toBeNull();
    expect((await view.source()).textContent).toBe("fn main() {}");
    // The tree knows its entries relative to the root.
    expect(states.of("t1").tree().selected()).toBe("src/main.rs");
    // The editor keeps the focus, so the shortcut works again.
    expect(document.activeElement).toBe(view.el);
  });

  it("lets the read-only text take the focus, so the shortcut works from it", async () => {
    const view = await render();
    await view.click(view.row("README.md"));
    const source = await view.source();
    (source as HTMLElement).focus();
    expect(document.activeElement).toBe(source);
    await chord(view, source);
    expect(view.el.querySelector("app-quick-open")).not.toBeNull();
  });

  it("closes only the list on Escape and returns the focus", async () => {
    const view = await render();
    const toggle = view.el.querySelector<HTMLElement>(".toggle-tree")!;
    toggle.focus();
    await chord(view, toggle);
    const outside = vi.fn();
    window.addEventListener("keydown", outside);
    await view.key(view.el.querySelector("app-quick-open input")!, "Escape");
    window.removeEventListener("keydown", outside);
    expect(outside).not.toHaveBeenCalled();
    expect(view.el.querySelector("app-quick-open")).toBeNull();
    expect(view.el.querySelector("app-file-tree")).not.toBeNull();
    expect(document.activeElement).toBe(toggle);
  });

  it("ignores the shortcut outside the editor and while there is no root", async () => {
    tauri.answer("fs_pane_root", () => {
      throw "The pane is gone";
    });
    const view = await render();
    await chord(view, document.body);
    await chord(view, view.el.querySelector(".toggle-tree")!);
    expect(view.el.querySelector("app-quick-open")).toBeNull();
  });
});
