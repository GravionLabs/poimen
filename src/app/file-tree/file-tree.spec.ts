// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { ChangedFile } from "../changes/changes";
import { Attention, type StatusChange } from "../core/attention";
import type { Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { FileTree, type OpenedFile } from "./file-tree";
import { PAGE } from "./file-tree-model";
import { TreeView } from "./file-tree-state";
import type { FsEntry } from "./file-watch";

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

const dir = (name: string, ignored = false): FsEntry => ({ name, kind: "dir", ignored });
const file = (name: string, ignored = false): FsEntry => ({ name, kind: "file", ignored });

const changed = (path: string, over: Partial<ChangedFile> = {}): ChangedFile => ({
  path,
  old_path: null,
  status: "modified",
  additions: 1,
  deletions: 0,
  binary: false,
  staged: false,
  conflicted: false,
  ...over,
});

/** The directories of the fake file backend by `root` and relative directory. */
let disk: Record<string, FsEntry[]>;
let changes: ChangedFile[];

function fakeBackend(): void {
  disk = {
    "/repo/sub:": [
      file("file10.ts"),
      file("file9.ts"),
      dir("src"),
      dir("target", true),
      dir("docs"),
      file(".env", true),
      file("README.md"),
    ],
    "/repo/sub:src": [dir("deep"), file("main.ts"), file("new.ts")],
    "/repo/sub:src/deep": [file("leaf.ts")],
    "/repo/sub:docs": [file("guide.md")],
    "/repo/sub:target": [file("out.bin", true)],
    "/other:": [file("other.txt")],
  };
  changes = [
    changed("sub/src/main.ts"),
    changed("sub/src/new.ts", { status: "untracked" }),
    changed("sub/docs/gone.md", { status: "deleted" }),
    changed("outside.ts"),
  ];
  tauri.answer("fs_list", (args) => {
    const entries = disk[`${String(args!["root"])}:${String(args!["dir"])}`];
    if (!entries) throw "The directory does not exist";
    return entries;
  });
  tauri.answer("changes_list", () => ({ base: "main", scope: "base", from: "a", files: changes }));
  tauri.answer("repo_prefix", () => "sub/");
}

async function render(view = new TreeView(), keep = false) {
  const lastChanges = signal<readonly StatusChange[]>([]);
  const panes = signal(new Map([["t1", { terminal_id: "t1", cwd: "/repo/sub" } as Terminal]]));
  if (!keep) TestBed.resetTestingModule();
  if (!keep) {
    TestBed.configureTestingModule({
      providers: [
        { provide: SpacesStore, useValue: { panes } },
        { provide: Attention, useValue: { lastChanges } },
      ],
    });
    TestBed.overrideComponent(FileTree, { set: { styleUrl: undefined, styles: [] } });
  }
  const fixture = TestBed.createComponent(FileTree);
  fixture.componentRef.setInput("root", "/repo/sub");
  fixture.componentRef.setInput("view", view);
  const opened: OpenedFile[] = [];
  fixture.componentInstance.opened.subscribe((o) => opened.push(o));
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
  const names = () =>
    [...el.querySelectorAll(".hx-tree-node-label")].map((e) => e.textContent!.trim());
  const row = (path: string) => el.querySelector<HTMLElement>(`[data-path="${path}"]`)!;
  const item = (path: string) => row(path).closest<HTMLElement>("[role=treeitem]")!;
  const click = async (path: string) => {
    row(path).click();
    await settle();
  };
  const key = async (target: HTMLElement, init: KeyboardEventInit) => {
    target.dispatchEvent(
      new KeyboardEvent("keydown", { bubbles: true, cancelable: true, ...init }),
    );
    await settle();
  };
  const filter = () => el.querySelector<HTMLInputElement>("input.filter")!;
  const type = async (text: string) => {
    filter().value = text;
    filter().dispatchEvent(new Event("input"));
    await settle();
  };
  const ignored = async () => {
    el.querySelector<HTMLButtonElement>(".ignored-toggle")!.click();
    await settle();
  };
  const listed = () => tauri.calls("fs_list").map((a) => a!["dir"]);
  return {
    el,
    fixture,
    settle,
    names,
    row,
    item,
    click,
    key,
    filter,
    type,
    ignored,
    listed,
    opened,
    lastChanges,
  };
}

const ROOT_NAMES = ["docs", "src", "file9.ts", "file10.ts", "README.md"];

beforeEach(async () => {
  // Destroys the last test's tree and lets its `fs_unwatch` calls run before they are forgotten.
  TestBed.resetTestingModule();
  for (let i = 0; i < 5; i++) await Promise.resolve();
  tauri.reset();
  fakeBackend();
  document.body.replaceChildren();
});

describe("file tree: listing", () => {
  it("shows the root only, directories first in natural order, without ignored entries", async () => {
    const { el, names, listed } = await render();
    expect(el.querySelector("[role=tree]")?.getAttribute("aria-label")).toBe("Files");
    expect(names()).toEqual(ROOT_NAMES);
    expect(listed()).toEqual([""]);
    expect(tauri.calls("fs_watch")).toEqual([{ root: "/repo/sub", dir: "" }]);
  });

  it("reads and watches children on expand and unwatches them on collapse", async () => {
    const { click, names } = await render();
    await click("src");
    expect(names()).toEqual(["docs", "src", "deep", "main.ts", "new.ts", ...ROOT_NAMES.slice(2)]);
    expect(tauri.calls("fs_watch").at(-1)).toEqual({ root: "/repo/sub", dir: "src" });
    await click("src/deep");
    expect(names()).toContain("leaf.ts");
    await click("src");
    expect(names()).toEqual(ROOT_NAMES);
    expect(tauri.calls("fs_unwatch")).toEqual([
      { root: "/repo/sub", dir: "src" },
      { root: "/repo/sub", dir: "src/deep" },
    ]);
    // The folder below it is still expanded when its parent opens again.
    await click("src");
    expect(names()).toContain("leaf.ts");
  });

  it("shows ignored entries dimmed only when asked", async () => {
    const { ignored, names, row, click } = await render();
    await ignored();
    expect(names()).toEqual(["docs", "src", "target", ".env", ...ROOT_NAMES.slice(2)]);
    expect(row("target").querySelector(".hx-tree-node-label")!.classList).toContain("ignored");
    expect(row("src").querySelector(".hx-tree-node-label")!.classList).not.toContain("ignored");
    await click("target");
    expect(row("target/out.bin").querySelector(".hx-tree-node-label")!.classList).toContain(
      "ignored",
    );
    await ignored();
    expect(names()).toEqual(ROOT_NAMES);
    expect(tauri.calls("fs_unwatch")).toEqual([{ root: "/repo/sub", dir: "target" }]);
  });

  it("follows a change on disk of a shown directory only", async () => {
    const { click, names, settle, listed } = await render();
    await click("src");
    disk["/repo/sub:src"] = [file("added.ts")];
    tauri.emit("fs-changed", { root: "/other", dir: "src" });
    tauri.emit("fs-changed", { root: "/repo/sub", dir: "docs" });
    await settle();
    expect(listed()).toEqual(["", "src"]);
    tauri.emit("fs-changed", { root: "/repo/sub", dir: "src" });
    await settle();
    expect(names()).toContain("added.ts");
    expect(names()).not.toContain("main.ts");
    expect(tauri.calls("changes_list")).toHaveLength(2);
  });

  it("forgets an expanded folder that disappeared and reads it again when it returns", async () => {
    const { click, names, settle } = await render();
    await click("src");
    const root = disk["/repo/sub:"];
    disk["/repo/sub:"] = [file("README.md")];
    tauri.emit("fs-changed", { root: "/repo/sub", dir: "" });
    await settle();
    expect(names()).toEqual(["README.md"]);
    expect(tauri.calls("fs_unwatch")).toEqual([{ root: "/repo/sub", dir: "src" }]);
    disk["/repo/sub:"] = root;
    tauri.emit("fs-changed", { root: "/repo/sub", dir: "" });
    await settle();
    expect(names()).toContain("main.ts");
  });

  it("releases every watch when it is destroyed", async () => {
    const { click, fixture, settle } = await render();
    await click("src");
    fixture.destroy();
    await settle();
    expect(tauri.calls("fs_unwatch")).toHaveLength(tauri.calls("fs_watch").length);
    expect(tauri.unlisten).toHaveBeenCalledWith("fs-changed");
  });

  it("shows why the root cannot be listed and reads it again on Retry", async () => {
    const saved = disk["/repo/sub:"];
    delete disk["/repo/sub:"];
    const { el, settle, names } = await render();
    expect(el.querySelector("hx-message")?.textContent).toContain("does not exist");
    disk["/repo/sub:"] = saved;
    el.querySelector<HTMLButtonElement>(".retry")!.click();
    await settle();
    expect(names()).toEqual(ROOT_NAMES);
  });

  it("still lists a directory it cannot watch, and does not unwatch it", async () => {
    tauri.answer("fs_watch", () => {
      throw "The directory cannot be watched";
    });
    const { names, fixture, settle } = await render();
    expect(names()).toEqual(ROOT_NAMES);
    fixture.destroy();
    await settle();
    expect(tauri.calls("fs_unwatch")).toEqual([]);
  });

  it("bounds a large directory and shows the rest on request", async () => {
    disk["/repo/sub:"] = Array.from({ length: PAGE + 3 }, (_, i) => file(`f${i}`));
    const { names, el, settle } = await render();
    expect(names()).toHaveLength(PAGE + 1);
    expect(names().at(-1)).toBe("Show more (3 left)");
    el.querySelector<HTMLElement>(".entry.more")!.click();
    await settle();
    expect(names()).toHaveLength(PAGE + 3);
    expect(names().at(-1)).toBe(`f${PAGE + 2}`);
  });
});

describe("file tree: git status", () => {
  it("colors files by their status and marks the folders above a change", async () => {
    const { click, row } = await render();
    expect(tauri.calls("changes_list")).toEqual([{ dir: "/repo/sub", scope: "base" }]);
    expect(row("src").querySelector(".mark")?.className).toContain("s-modified");
    // The only change below it is a deleted file, which has no row of its own.
    expect(row("docs").querySelector(".mark")?.className).toContain("s-modified");
    expect(row("README.md").querySelector(".letter")).toBeNull();
    await click("src");
    expect(row("src/main.ts").querySelector(".hx-tree-node-label")?.className).toContain(
      "s-modified",
    );
    expect(row("src/main.ts").querySelector(".letter")?.textContent?.trim()).toBe("M");
    expect(row("src/new.ts").querySelector(".letter")?.textContent?.trim()).toBe("U");
    expect(row("src/new.ts").querySelector(".hx-tree-node-label")?.className).toContain(
      "s-untracked",
    );
    expect(row("src/deep").querySelector(".mark")).toBeNull();
  });

  it("lets a conflict outrank other changes, and an addition mark a folder as added", async () => {
    changes = [
      changed("sub/src/main.ts", { conflicted: true }),
      changed("sub/src/new.ts"),
      changed("sub/docs/guide.md", { status: "added" }),
    ];
    const { row } = await render();
    expect(row("src").querySelector(".mark")?.className).toContain("s-conflicted");
    expect(row("docs").querySelector(".mark")?.className).toContain("s-added");
  });

  it("reads the status again for a done agent and on window focus", async () => {
    const { row, settle, lastChanges } = await render();
    changes = [];
    lastChanges.set([{ paneId: "t1", status: "done" } as StatusChange]);
    await settle();
    expect(tauri.calls("changes_list")).toHaveLength(2);
    expect(row("src").querySelector(".mark")).toBeNull();
    window.dispatchEvent(new Event("focus"));
    await settle();
    expect(tauri.calls("changes_list")).toHaveLength(3);
  });

  it("shows the tree without colors outside a repository", async () => {
    tauri.answer("changes_list", () => {
      throw "not a git repository";
    });
    const { el, names } = await render();
    expect(names()).toEqual(ROOT_NAMES);
    expect(el.querySelector(".mark")).toBeNull();
    expect(el.querySelector("hx-message")).toBeNull();
  });
});

describe("file tree: opening", () => {
  it("reports a click as a preview and a double click as a pin", async () => {
    const { click, row, opened, settle } = await render();
    await click("README.md");
    expect(opened).toEqual([{ path: "README.md", pinned: false }]);
    row("README.md").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await settle();
    expect(opened.at(-1)).toEqual({ path: "README.md", pinned: true });
    await click("src");
    row("src").dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    await click("src/main.ts");
    expect(opened.slice(2)).toEqual([{ path: "src/main.ts", pinned: false }]);
  });

  it("works from the keyboard: arrows move and expand, Enter previews, Ctrl+Enter pins", async () => {
    const { item, key, opened, names } = await render();
    const focused = () =>
      document.activeElement?.querySelector(".entry")?.getAttribute("data-path");
    item("docs").focus();
    await key(item("docs"), { key: "ArrowDown" });
    expect(focused()).toBe("src");
    await key(item("src"), { key: "ArrowRight" });
    expect(names()).toContain("main.ts");
    await key(item("src"), { key: "ArrowRight" });
    expect(focused()).toBe("src/deep");
    await key(item("src/main.ts"), { key: "Enter" });
    await key(item("src/main.ts"), { key: "Enter", ctrlKey: true });
    expect(opened).toEqual([
      { path: "src/main.ts", pinned: false },
      { path: "src/main.ts", pinned: true },
    ]);
    await key(item("src"), { key: "Enter" });
    expect(names()).not.toContain("main.ts");
  });
});

describe("file tree: filter and state", () => {
  it("names the ignored toggle as an icon button with its pressed state", async () => {
    const { el, ignored } = await render();
    const toggle = el.querySelector<HTMLButtonElement>(".ignored-toggle")!;
    expect(toggle.getAttribute("aria-label")).toBe("Show files ignored by git");
    expect(toggle.getAttribute("aria-pressed")).toBe("false");
    expect(toggle.textContent?.trim()).toBe("");
    expect(toggle.querySelector("app-icon")).not.toBeNull();
    expect(toggle.classList).not.toContain("app-filter-set");
    await ignored();
    expect(toggle.getAttribute("aria-pressed")).toBe("true");
    expect(toggle.classList).toContain("app-filter-set");
    await ignored();
    expect(toggle.classList).not.toContain("app-filter-set");
  });

  it("keeps the loaded names that match, with their folders", async () => {
    const { click, type, names, el } = await render();
    await click("src");
    await type("MAIN");
    expect(names()).toEqual(["src", "main.ts"]);
    await type("nothing");
    expect(names()).toEqual([]);
    expect(el.querySelector(".note")?.textContent).toContain("No matching files");
    await type("");
    expect(names()).toContain("README.md");
  });

  it("moves to the filter with Cmd/Ctrl+F and clears it with Escape", async () => {
    const { item, key, filter, type, names } = await render();
    item("src").focus();
    await key(item("src"), { key: "f", ctrlKey: true });
    expect(document.activeElement).toBe(filter());
    await type("readme");
    expect(names()).toEqual(["README.md"]);
    await key(filter(), { key: "Escape" });
    expect(filter().value).toBe("");
    expect(names()).toEqual(ROOT_NAMES);
  });

  it("keeps expanded folders and the filter in the view its host owns", async () => {
    const view = new TreeView();
    const first = await render(view);
    await first.click("src");
    await first.type("ts");
    first.fixture.destroy();
    first.el.remove();
    const other = await render(new TreeView(), true);
    expect(other.names()).toEqual(ROOT_NAMES);
    expect(other.filter().value).toBe("");
    other.fixture.destroy();
    other.el.remove();
    const again = await render(view, true);
    expect(again.filter().value).toBe("ts");
    expect(again.names()).toContain("main.ts");
  });

  it("shows another root with its own folders when the host changes it", async () => {
    const { click, names, fixture, settle } = await render();
    await click("src");
    fixture.componentRef.setInput("root", "/other");
    fixture.componentRef.setInput("view", new TreeView());
    await settle();
    expect(names()).toEqual(["other.txt"]);
    expect(tauri.calls("fs_unwatch").map((a) => a!["dir"])).toEqual(["", "src"]);
  });
});
