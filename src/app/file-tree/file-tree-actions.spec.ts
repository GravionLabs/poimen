// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Attention } from "../core/attention";
import { EditorTabs, changesTab, previewTab } from "../core/editor-tabs";
import { ExternalEditor } from "../core/external-editor";
import { PaneActions } from "../core/pane-actions";
import { PaneEditorOpener } from "../core/pane-editor";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import {
  dialogOf,
  expectFocusInside,
  focusOpener,
  press,
} from "../ui/dialog-shell/dialog-contract";
import { FileTree } from "./file-tree";
import { fileMenu, type MenuTarget } from "./file-tree-actions";
import { TreeView } from "./file-tree-state";
import type { FsEntry } from "./file-watch";
import { NO_MARKS, PAGE, treeNodes, type TreeEdit } from "./file-tree-model";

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

const dir = (name: string): FsEntry => ({ name, kind: "dir", ignored: false });
const file = (name: string): FsEntry => ({ name, kind: "file", ignored: false });

let disk: Record<string, FsEntry[]>;
const editor = { open: vi.fn(async () => true) };
const panes = { openTerminalIn: vi.fn(async () => ({ terminal_id: "t9" })) };
const actions = { notify: vi.fn(), fail: vi.fn() };
const clipboard = vi.fn(async () => undefined);

beforeEach(async () => {
  TestBed.resetTestingModule();
  for (let i = 0; i < 5; i++) await Promise.resolve();
  tauri.reset();
  vi.clearAllMocks();
  document.body.replaceChildren();
  Object.defineProperty(navigator, "clipboard", {
    configurable: true,
    value: { writeText: clipboard },
  });
  disk = { "": [dir("src"), file("README.md")], src: [file("main.ts")] };
  tauri.answer("fs_list", (args) => disk[String(args!["dir"])] ?? []);
  tauri.answer("changes_list", () => ({
    base: "main",
    scope: "base",
    from: "a",
    files: [
      {
        path: "sub/src/main.ts",
        old_path: null,
        status: "modified",
        additions: 1,
        deletions: 0,
        binary: false,
        staged: false,
        conflicted: false,
      },
    ],
  }));
  tauri.answer("repo_prefix", () => "sub/");
});

const openFile = vi.fn(async () => true);

async function render(paneIds: string[] = ["t1", "t2"]) {
  const spacePanes = new Map(paneIds.map((id) => [id, { terminal_id: id, space_id: "a" }]));
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: { getItem: () => null, setItem: () => undefined } },
      { provide: SpacesStore, useValue: { panes: signal(spacePanes) } },
      { provide: PaneEditorOpener, useValue: { openFile } },
      { provide: Attention, useValue: { lastChanges: signal([]) } },
      { provide: ExternalEditor, useValue: editor },
      { provide: PaneActions, useValue: panes },
      { provide: SpaceActions, useValue: actions },
    ],
  });
  TestBed.overrideComponent(FileTree, { set: { styleUrl: undefined, styles: [] } });
  const view = new TreeView();
  const fixture = TestBed.createComponent(FileTree);
  fixture.componentRef.setInput("root", "/repo/sub");
  fixture.componentRef.setInput("view", view);
  fixture.componentRef.setInput("paneSpace", "a");
  const el = fixture.nativeElement as HTMLElement;
  document.body.append(el);
  const settle = async () => {
    for (let i = 0; i < 8; i++) {
      TestBed.tick();
      await fixture.whenStable();
      await Promise.resolve();
    }
    fixture.detectChanges();
  };
  await settle();
  const row = (path: string) => el.querySelector<HTMLElement>(`[data-path="${path}"]`)!;
  const menu = async (path: string | null) => {
    const target = path === null ? el.querySelector<HTMLElement>("[role=tree]")! : row(path);
    const event = new MouseEvent("contextmenu", {
      bubbles: true,
      cancelable: true,
      clientX: 5,
      clientY: 5,
    });
    target.dispatchEvent(event);
    await settle();
    return event;
  };
  const items = () => [...el.querySelectorAll<HTMLElement>("[role=menuitem]")];
  const labels = () => items().map((i) => i.textContent!.trim());
  const pick = async (path: string | null, label: string) => {
    await menu(path);
    items()
      .find((i) => i.textContent!.trim() === label)!
      .click();
    await settle();
  };
  const field = () => el.querySelector<HTMLInputElement>("input.name-field");
  const enter = async (name: string, key = "Enter") => {
    const input = field()!;
    input.value = name;
    input.dispatchEvent(new Event("input"));
    input.dispatchEvent(new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true }));
    await settle();
  };
  const changed = async (dir: string) => {
    tauri.emit("fs-changed", { root: "/repo/sub", dir });
    await settle();
  };
  const names = () =>
    [...el.querySelectorAll(".hx-tree-node-label")].map((e) => e.textContent!.trim());
  return {
    el,
    view,
    settle,
    row,
    menu,
    items,
    labels,
    pick,
    field,
    enter,
    changed,
    names,
  };
}

const at = { x: 0, y: 0 };
const ids = (target: Partial<MenuTarget>, pane: boolean | string = true) =>
  fileMenu({ path: "a", kind: "file", changed: false, at, ...target }, pane).flatMap((g) =>
    g.items.map((i) => i.id),
  );

describe("file menu: entries", () => {
  const common = ["new-file", "new-folder", "rename", "delete", "copy-path", "copy-relative"];

  it("offers the file actions on a file, and Show in Changes on a changed one", () => {
    expect(ids({})).toEqual([...common, "preview", "pane-editor", "external"]);
    expect(ids({ changed: true }).at(-1)).toBe("changes");
  });

  it("offers a terminal on a folder", () => {
    expect(ids({ kind: "dir" })).toEqual([...common, "terminal", "external"]);
  });

  it("never renames or deletes the root", () => {
    expect(ids({ path: "", kind: "dir" })).toEqual([
      "new-file",
      "new-folder",
      "copy-path",
      "terminal",
      "external",
    ]);
  });

  it("leaves the pane editor entry out for a host without it", () => {
    expect(ids({}, false)).not.toContain("pane-editor");
  });
});

describe("file menu: in the tree", () => {
  it("opens on a row and beside the rows, in place of the system's menu", async () => {
    const { menu, labels, view } = await render();
    expect((await menu("README.md")).defaultPrevented).toBe(true);
    expect(view.selected()).toBe("README.md");
    expect(labels()).toContain("Preview");
    press("Escape");
    await menu(null);
    expect(labels()).toContain("Open in Terminal");
    expect(labels()).not.toContain("Rename");
  });

  it("opens at the row for the keyboard", async () => {
    const { row, settle, labels } = await render();
    row("src")
      .closest("[role=treeitem]")!
      .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    await settle();
    expect(labels()).toContain("Open in Terminal");
  });

  it("disables the pane editor entry with its reason", async () => {
    const { menu, items, settle } = await render([]);
    await menu("README.md");
    const entry = items().find((i) => i.textContent!.includes("pane editor"))!;
    expect(entry.getAttribute("aria-disabled")).toBe("true");
    entry.click();
    await settle();
    expect(tauri.calls("fs_pane_file")).toEqual([]);
  });

  it("opens a file in the editor of a pane whose root holds it, the active one first", async () => {
    tauri.answer("fs_pane_file", (args) =>
      args!["pane"] === "t1" ? { root: "/repo/sub", path: "README.md" } : null,
    );
    const { pick } = await render();
    TestBed.inject(EditorTabs).open("t2", true);
    await pick("README.md", "Open in pane editor");
    expect(tauri.calls("fs_pane_file")).toEqual([
      { pane: "t2", path: "/repo/sub/README.md" },
      { pane: "t1", path: "/repo/sub/README.md" },
    ]);
    expect(openFile).toHaveBeenCalledWith("t1", { root: "/repo/sub", path: "README.md" }, {});
    tauri.answer("fs_pane_file", () => null);
    await pick("README.md", "Open in pane editor");
    expect(openFile).toHaveBeenCalledTimes(1);
    expect(actions.fail).toHaveBeenCalledWith(
      "Open in pane editor: no pane of the space has this file below its root",
    );
  });

  it("copies the paths", async () => {
    const { pick } = await render();
    await pick("README.md", "Copy Path");
    expect(clipboard).toHaveBeenLastCalledWith("/repo/sub/README.md");
    await pick("README.md", "Copy Relative Path");
    expect(clipboard).toHaveBeenLastCalledWith("README.md");
    await pick(null, "Copy Path");
    expect(clipboard).toHaveBeenLastCalledWith("/repo/sub");
  });

  it("runs the open actions", async () => {
    const { pick, settle, row, el } = await render();
    const tabs = TestBed.inject(EditorTabs);
    await pick("README.md", "Preview");
    expect(tabs.activeId()).toBe(previewTab("/repo/sub/README.md"));
    await pick("README.md", "Open in external editor");
    expect(editor.open).toHaveBeenLastCalledWith("/repo/sub/README.md");
    await pick("src", "Open in Terminal");
    expect(panes.openTerminalIn).toHaveBeenCalledWith("/repo/sub/src");
    expect(tabs.activeId()).toBe("t9");
    row("src").click();
    await settle();
    await pick("src/main.ts", "Show in Changes");
    expect(tabs.activeId()).toBe(changesTab("/repo/sub"));
    expect(tabs.takeChangesFocus("/repo/sub")).toBe("sub/src/main.ts");
    expect(el.querySelector("[role=menu]")).toBeNull();
  });
});

const dialogButton = (el: HTMLElement, label: string) =>
  [...dialogOf(el).querySelectorAll<HTMLButtonElement>(".dialog-buttons button")].find(
    (b) => b.textContent!.trim() === label,
  )!;

describe("file menu: file operations", () => {
  it("creates a file in the folder and shows it after the watch", async () => {
    const { pick, field, enter, changed, names } = await render();
    await pick("src", "New File");
    expect(document.activeElement).toBe(field());
    expect(field()!.getAttribute("aria-label")).toBe("Name of the new file");
    disk["src"] = [file("main.ts"), file("new.ts")];
    await enter("new.ts");
    expect(tauri.calls("fs_create")).toEqual([
      { root: "/repo/sub", path: "src/new.ts", kind: "file" },
    ]);
    expect(field()).toBeNull();
    await changed("src");
    expect(names()).toEqual(["src", "main.ts", "new.ts", "README.md"]);
  });

  it("creates a folder beside a file", async () => {
    const { pick, enter } = await render();
    await pick("README.md", "New Folder");
    await enter("docs");
    expect(tauri.calls("fs_create")).toEqual([{ root: "/repo/sub", path: "docs", kind: "dir" }]);
  });

  it("renames in the row and keeps the folder open under its new name", async () => {
    const { pick, field, enter, row, settle, view } = await render();
    row("src").click();
    await settle();
    await pick("src", "Rename");
    expect(field()!.value).toBe("src");
    await enter("lib");
    expect(tauri.calls("fs_rename")).toEqual([{ root: "/repo/sub", path: "src", name: "lib" }]);
    expect([...view.expanded()]).toEqual(["lib"]);
    expect(view.selected()).toBe("lib");
  });

  it("does nothing for Escape, an empty and an unchanged name", async () => {
    const { pick, enter, field, names } = await render();
    for (const [name, key] of [
      ["x", "Escape"],
      ["", "Enter"],
      ["README.md", "Enter"],
    ]) {
      await pick("README.md", "Rename");
      await enter(name, key);
      expect(field()).toBeNull();
    }
    expect(tauri.calls("fs_rename")).toEqual([]);
    expect(names()).toEqual(["src", "README.md"]);
  });

  it("keeps the field while only the rows move, and ends it when the focus leaves", async () => {
    const { pick, field, settle, el } = await render();
    await pick(null, "New File");
    field()!.dispatchEvent(new FocusEvent("blur"));
    await settle();
    expect(field()).not.toBeNull();
    const other = el.querySelector<HTMLElement>("input.filter")!;
    field()!.dispatchEvent(new FocusEvent("blur", { relatedTarget: other }));
    await settle();
    expect(field()).toBeNull();
  });

  it("keeps the field and says why when the name is refused", async () => {
    tauri.answer("fs_create", () => {
      throw "A file or folder with that name already exists";
    });
    const { pick, enter, field } = await render();
    await pick(null, "New File");
    await enter("README.md");
    expect(actions.fail).toHaveBeenCalledWith(
      "Cannot create README.md: A file or folder with that name already exists",
    );
    expect(field()!.value).toBe("README.md");
  });

  it("moves to the trash only after the confirmation, with Cancel as the default", async () => {
    const { pick, el, settle } = await render();
    await pick("src", "Delete…");
    expectFocusInside(el);
    expect(dialogOf(el).textContent).toContain("Delete folder?");
    expect(document.activeElement!.textContent!.trim()).toBe("Cancel");
    press("Enter");
    press("Escape");
    await settle();
    expect(el.querySelector("dialog")).toBeNull();
    expect(tauri.calls("fs_trash")).toEqual([]);
    await pick("README.md", "Delete…");
    el.querySelector<HTMLButtonElement>("dialog .confirm")!.click();
    await settle();
    expect(tauri.calls("fs_trash")).toEqual([{ root: "/repo/sub", path: "README.md" }]);
    expect(el.querySelector("dialog")).toBeNull();
  });

  it.each([
    ["Escape", () => press("Escape")],
    ["Cancel", (el: HTMLElement) => dialogButton(el, "Cancel").click()],
    ["Delete", (el: HTMLElement) => dialogButton(el, "Delete").click()],
  ])("gives the focus back to the opener after %s", async (_, close) => {
    const { pick, el, settle } = await render();
    const opener = focusOpener();
    await pick("README.md", "Delete…");
    expectFocusInside(el);
    close(el);
    await settle();
    expect(el.querySelector("dialog")).toBeNull();
    expect(document.activeElement).toBe(opener);
  });

  it("says why a delete failed", async () => {
    tauri.answer("fs_trash", () => {
      throw "The path is outside the space's directory";
    });
    const { pick, el, settle } = await render();
    await pick("README.md", "Delete…");
    el.querySelector<HTMLButtonElement>("dialog .confirm")!.click();
    await settle();
    expect(actions.fail).toHaveBeenCalledWith(
      "Cannot delete README.md: The path is outside the space's directory",
    );
  });
});

describe("file menu: the edited row stays in sight", () => {
  const rows = (edit: TreeEdit, query = "", limit = PAGE) =>
    treeNodes({
      listings: new Map([["", { entries: [file("a"), file("b"), file("c")] }]]),
      expanded: new Set(),
      showIgnored: false,
      query,
      limits: new Map([["", limit]]),
      marks: NO_MARKS,
      edit,
    }).map((n) => n.label);

  it("leads the directory with the new entry, whatever the filter and the page", () => {
    expect(rows({ type: "new", dir: "", kind: "file" }, "b")).toEqual(["", "b"]);
    expect(rows({ type: "new", dir: "", kind: "file" }, "", 1)).toEqual([
      "",
      "a",
      "Show more (2 left)",
    ]);
  });

  it("keeps a renamed entry that the filter or the page would hide", () => {
    expect(rows({ type: "rename", path: "c" }, "a")).toEqual(["a", "c"]);
    expect(rows({ type: "rename", path: "b" }, "", 1)).toEqual(["a", "b", "Show more (1 left)"]);
  });
});
