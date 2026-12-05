// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { EditorView } from "@codemirror/view";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChangedFile } from "../changes/changes";
import { Attention, type StatusChange } from "../core/attention";
import { EditorDocuments } from "../core/editor-documents";
import { EditorTabs } from "../core/editor-tabs";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import type { Terminal } from "../core/snapshot";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { FileTree } from "../file-tree/file-tree";
import { ConflictBar } from "../file-preview/conflict-bar";
import { FilePreview } from "../file-preview/file-preview";
import { WriterBar } from "../file-preview/writer-bar";
import { TabBar } from "../ui/helix-candidates/tab-bar/tab-bar";
import { PaneEditorFile } from "./file-view";
import { PaneEditor } from "./pane-editor";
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

const README = "/work/alpha/README.md";

const changed = (path: string, status: ChangedFile["status"]): ChangedFile => ({
  path,
  status,
  conflicted: false,
  old_path: null,
  additions: 1,
  deletions: 0,
  binary: false,
  staged: false,
});

let disk: Record<string, string>;
let changes: ChangedFile[];

const panes = signal(new Map<string, Terminal>());
const lastChanges = signal<readonly StatusChange[]>([]);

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
  TestBed.resetTestingModule();
  await new Promise<void>((r) => queueMicrotask(r));
  tauri.reset();
  lastChanges.set([]);
  setPanes(terminal("t1", { label: "left" }), terminal("t2", { label: "right" }));
  disk = { [README]: "one\ntwo\n", "/work/alpha/new.txt": "new" };
  changes = [];
  tauri.answer("fs_pane_root", () => "/work/alpha");
  tauri.answer("fs_list", (a) =>
    a!["dir"] === ""
      ? [
          { name: "src", kind: "dir", ignored: false },
          { name: "README.md", kind: "file", ignored: false },
          { name: "new.txt", kind: "file", ignored: false },
        ]
      : [],
  );
  tauri.answer("preview_read", (a) => {
    const data = disk[a!["path"] as string];
    return { state: "text", text: data, size: data.length, hash: data };
  });
  tauri.answer("repo_prefix", () => "");
  tauri.answer("changes_list", () => ({
    base: "main",
    scope: "base",
    from: "a",
    files: changes,
  }));
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: null },
      {
        provide: SpacesStore,
        useValue: {
          panes,
          all: () => ({ tabs: [] }),
          snapshot: () => ({ tabs: [], terminals: [...panes().values()], spaces: [] }),
          pane: (id: string) => panes().get(id),
          refresh: () => Promise.resolve(),
        },
      },
      { provide: Attention, useValue: { lastChanges } },
      { provide: SettingsStore, useValue: { settings: signal(DEFAULT_SETTINGS) } },
      { provide: SpaceActions, useValue: { notify: () => undefined } },
    ],
  });
  for (const component of [
    PaneEditor,
    FileTree,
    PaneEditorFile,
    QuickOpen,
    TabBar,
    ConflictBar,
    WriterBar,
    FilePreview,
  ]) {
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

/** Views side by side, as split groups show them; `all` settles every one. */
const open: ComponentFixture<unknown>[] = [];
beforeEach(() => (open.length = 0));
async function all() {
  for (const fixture of open) await settle(fixture);
  for (const fixture of open) await settle(fixture);
}

function view(fixture: ComponentFixture<unknown>) {
  open.push(fixture);
  const el = fixture.nativeElement as HTMLElement;
  document.body.append(el);
  const button = (name: string) =>
    [...el.querySelectorAll("button")].find((b) => b.textContent!.trim() === name);
  const click = async (target: Element) => {
    (target as HTMLElement).click();
    await all();
  };
  const source = () =>
    vi.waitFor(() => {
      fixture.detectChanges();
      const content = el.querySelector<HTMLElement>(".cm-content");
      if (!content) throw new Error("no source view yet");
      return content;
    });
  const code = async () => EditorView.findFromDOM(await source())!;
  const type = async (text: string) => {
    const editor = await code();
    editor.dispatch({ changes: { from: editor.state.doc.length, insert: text } });
    await all();
  };
  return { fixture, el, button, click, source, code, type };
}

async function paneEditor(paneId = "t1") {
  TestBed.inject(EditorTabs).openPaneEditor(paneId);
  const fixture = TestBed.createComponent(PaneEditor);
  fixture.componentRef.setInput("paneId", paneId);
  const base = view(fixture);
  await all();
  const row = (name: string) =>
    [...base.el.querySelectorAll<HTMLElement>('[role="treeitem"] .hx-tree-node-label')].find(
      (label) => label.textContent!.trim() === name,
    )!;
  const treeMark = (name: string) =>
    row(name).parentElement!.querySelector(".letter, .mark")?.textContent!.trim() ?? null;
  const tabMark = (name: string) =>
    [...base.el.querySelectorAll('[role="tab"]')]
      .find((t) => t.querySelector(".label")!.textContent === name)!
      .querySelector(".status")
      ?.textContent!.trim() ?? null;
  const pick = async (name: string) => {
    await base.click(row(name));
    row(name).dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await all();
  };
  return { ...base, treeMark, tabMark, pick };
}

describe("PaneEditor change marks", () => {
  it("shows the status letters in the tree, on folders and on the file tabs", async () => {
    changes = [
      changed("README.md", "modified"),
      changed("new.txt", "untracked"),
      changed("src/main.rs", "added"),
    ];
    const editor = await paneEditor();
    await editor.pick("README.md");
    await editor.pick("new.txt");
    expect(editor.treeMark("README.md")).toBe("M");
    expect(editor.treeMark("new.txt")).toBe("U");
    expect(editor.treeMark("src")).toBe("A");
    expect(editor.tabMark("README.md")).toBe("M");
    expect(editor.tabMark("new.txt")).toBe("U");
  });

  it("marks the tab of a deleted file with D", async () => {
    const editor = await paneEditor();
    await editor.pick("README.md");
    expect(editor.tabMark("README.md")).toBeNull();
    changes = [changed("README.md", "deleted")];
    tauri.emit("fs-changed", { root: "/work/alpha", dir: "" });
    await all();
    expect(editor.tabMark("README.md")).toBe("D");
  });

  it("reads the marks again when the pane turns done", async () => {
    // The pane's directory is outside the shown root: only the pane's own status says so.
    const editor = await paneEditor();
    await editor.pick("README.md");
    setPanes(terminal("t1", { cwd: "/elsewhere" }));
    changes = [changed("README.md", "modified")];
    lastChanges.set([{ paneId: "t1", status: "done" }]);
    await all();
    expect(editor.tabMark("README.md")).toBe("M");
    expect(editor.treeMark("README.md")).toBe("M");
  });

  it("reads the marks again when the folder of a file outside the tree's listings changes", async () => {
    const editor = await paneEditor();
    await editor.pick("README.md");
    changes = [changed("README.md", "modified")];
    tauri.emit("fs-changed", { root: "/work/alpha", dir: "src" });
    await all();
    expect(editor.tabMark("README.md")).toBe("M");
  });
});

describe("PaneEditor agent bar", () => {
  const BAR = "The agent is working in this worktree";

  it("shows while the pane's agent works and locks nothing", async () => {
    const editor = await paneEditor();
    await editor.pick("README.md");
    expect(editor.el.textContent).not.toContain(BAR);
    setPanes(terminal("t1", { agent_status: "working" }));
    await all();
    expect(editor.el.textContent).toContain(BAR);
    await editor.click(editor.button("Edit")!);
    await editor.type("!");
    expect(TestBed.inject(EditorDocuments).dirtyPaths()).toEqual([README]);
    setPanes(terminal("t1", { agent_status: "done" }));
    await all();
    expect(editor.el.textContent).not.toContain(BAR);
  });

  it("stays away while only another pane's agent works", async () => {
    setPanes(terminal("t1"), terminal("t2", { agent_status: "working" }));
    const editor = await paneEditor();
    expect(editor.el.textContent).not.toContain(BAR);
  });
});

describe("one writer view per file", () => {
  async function two() {
    const left = await paneEditor("t1");
    const right = await paneEditor("t2");
    await left.pick("README.md");
    await right.pick("README.md");
    await left.click(left.button("Edit")!);
    return { left, right };
  }

  it("makes the other view read-only and names the editing one", async () => {
    const { left, right } = await two();
    await left.type("three");
    expect(right.el.textContent).toContain("Edited in left editor");
    expect((await right.code()).state.readOnly).toBe(true);
    expect((await right.code()).state.doc.toString()).toBe("one\ntwo\nthree");
    expect(right.button("Edit")).toBeUndefined();
    expect(right.button("Save")).toBeUndefined();
    expect(left.el.textContent).not.toContain("Edited in");
    expect((await left.code()).state.readOnly).toBe(false);
  });

  it("does not save from a read-only view", async () => {
    const { left, right } = await two();
    await left.type("three");
    right.el.dispatchEvent(
      new KeyboardEvent("keydown", { key: "s", ctrlKey: true, bubbles: true, cancelable: true }),
    );
    await all();
    expect(tauri.calls("preview_write")).toEqual([]);
  });

  it("moves writing to the view that takes over, with the buffer", async () => {
    const { left, right } = await two();
    await left.type("three");
    await right.click(right.button("Take over")!);
    expect(left.el.textContent).toContain("Edited in right editor");
    expect((await left.code()).state.readOnly).toBe(true);
    expect((await right.code()).state.readOnly).toBe(false);
    await right.type("!");
    expect((await left.code()).state.doc.toString()).toBe("one\ntwo\nthree!");
  });

  it("frees the file when the writing view closes it", async () => {
    const { left, right } = await two();
    await left.type("three");
    await left.click(left.el.querySelector('[role="tab"] .close')!);
    expect(right.el.textContent).not.toContain("Edited in");
    expect(right.button("Edit")).toBeDefined();
  });

  it("frees the file when the writing editor tab closes, and when Edit is switched off", async () => {
    const { left, right } = await two();
    await left.click(left.button("Edit")!);
    expect(right.el.textContent).not.toContain("Edited in");
    await left.click(left.button("Edit")!);
    expect(right.el.textContent).toContain("Edited in left editor");
    TestBed.inject(EditorTabs).close("editor:t1");
    await all();
    expect(right.el.textContent).not.toContain("Edited in");
  });

  it("is read-only in the preview tab too, and the preview can take over", async () => {
    const editor = await paneEditor("t1");
    await editor.pick("README.md");
    await editor.click(editor.button("Edit")!);
    TestBed.inject(EditorTabs).openPreview(README);
    const fixture = TestBed.createComponent(FilePreview);
    fixture.componentRef.setInput("path", README);
    const preview = view(fixture);
    await all();
    expect(preview.el.textContent).toContain("Edited in left editor");
    expect(preview.button("Edit")).toBeUndefined();
    await preview.click(preview.button("Take over")!);
    expect((await preview.code()).state.readOnly).toBe(false);
    expect(editor.el.textContent).toContain("Edited in the preview tab");
  });

  it("names the Changes tab when its diff edits the file", async () => {
    const editor = await paneEditor("t1");
    await editor.pick("README.md");
    TestBed.inject(EditorDocuments).claim(README, "changes:/work/alpha");
    await all();
    expect(editor.el.textContent).toContain("Edited in the Changes tab");
  });
});

describe("a file changed on disk", () => {
  it("reloads a clean file in place and keeps the cursor on its text", async () => {
    const editor = await paneEditor();
    await editor.pick("README.md");
    const code = await editor.code();
    // Before "two".
    code.dispatch({ selection: { anchor: 4 } });
    disk[README] = "zero\none\ntwo\n";
    tauri.emit("fs-changed", { root: "/work/alpha", dir: "" });
    await all();
    expect(await editor.code()).toBe(code);
    expect(code.state.doc.toString()).toBe("zero\none\ntwo\n");
    expect(code.state.selection.main.anchor).toBe(9);
    expect(editor.el.querySelector(".conflict")).toBeNull();
  });
});
