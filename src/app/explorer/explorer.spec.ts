// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { SpacesStore } from "../core/spaces-store";
import { PaneActions } from "../core/pane-actions";
import { EditorTabs } from "../core/editor-tabs";
import { ExplorerSelection } from "../core/explorer-selection";
import { SpaceActions } from "../core/space-actions";
import { DEFAULT_SETTINGS, SettingsStore, type Settings } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { TaskStarter } from "../core/task-start";
import type { RepoCandidate } from "../core/repo-groups-model";
import { UI_STATE_KEY, UI_STORAGE } from "../core/ui-state";
import {
  Explorer,
  explorerNodes,
  filterNodes,
  labelParts,
  spaceDirs,
  type DirEntry,
} from "./explorer";

const dir = (path: string): DirEntry => ({ path, name: path.split("/").pop()! });

describe("explorerNodes", () => {
  it("labels roots by path and keeps unloaded folders expandable", () => {
    const [root] = explorerNodes(["~"], new Map(), new Set());
    expect(root).toMatchObject({ key: "~", label: "~", leaf: false, expanded: false });
    expect(root.children).toEqual([]);
  });

  it("nests loaded children by name and marks the expanded ones", () => {
    const children = new Map([["/r", [dir("/r/a"), dir("/r/b")]]]);
    const [root] = explorerNodes(["/r"], children, new Set(["/r"]));
    expect(root.expanded).toBe(true);
    expect(root.children!.map((c) => [c.key, c.label])).toEqual([
      ["/r/a", "a"],
      ["/r/b", "b"],
    ]);
  });

  it("makes a loaded empty folder a leaf", () => {
    const [root] = explorerNodes(["/r"], new Map([["/r", []]]), new Set());
    expect(root.leaf).toBe(true);
  });
});

describe("filterNodes", () => {
  const nodes = explorerNodes(
    ["/r"],
    new Map([
      ["/r", [dir("/r/Alpha"), dir("/r/beta")]],
      ["/r/Alpha", [dir("/r/Alpha/deep")]],
    ]),
    new Set(),
  );

  it("keeps everything for an empty query", () => {
    expect(filterNodes(nodes, "  ")).toEqual(nodes);
  });

  it("matches case-insensitively and keeps and expands the ancestors", () => {
    const [root] = filterNodes(nodes, "DEE");
    expect(root).toMatchObject({ key: "/r", expanded: true });
    expect(root.children!.map((c) => c.key)).toEqual(["/r/Alpha"]);
    expect(root.children![0]).toMatchObject({ expanded: true });
    expect(root.children![0].children!.map((c) => c.key)).toEqual(["/r/Alpha/deep"]);
  });

  it("hides what does not match and returns nothing without a match", () => {
    const [root] = filterNodes(nodes, "bet");
    expect(root.children!.map((c) => c.label)).toEqual(["beta"]);
    expect(filterNodes(nodes, "zzz")).toEqual([]);
  });
});

describe("labelParts", () => {
  it("splits around every case-insensitive match", () => {
    expect(labelParts("Foo-foo", "fo")).toEqual([
      { text: "Fo", hit: true },
      { text: "o-", hit: false },
      { text: "fo", hit: true },
      { text: "o", hit: false },
    ]);
    expect(labelParts("abc", "")).toEqual([{ text: "abc", hit: false }]);
  });
});

const tree: Record<string, DirEntry[]> = {
  "/r": [dir("/r/a"), dir("/r/locked")],
  "/r/a": [dir("/r/a/deep")],
  "/r/locked": [],
};

/** What `scan_repo_folder` answers per folder. */
const scans: Record<string, RepoCandidate[]> = {};

async function setup(
  stored?: object,
  roots: string[] = ["/r"],
  spaceCwds: string[] = [],
  extra: Partial<Settings> = {},
) {
  const create = vi.fn(async () => undefined);
  const openTerminalIn = vi.fn(async (dir: string) => ({ terminal_id: "p9", dir }));
  const open = vi.fn();
  const openOrganization = vi.fn();
  TestBed.resetTestingModule();
  const calls: { path: string; hidden: boolean }[] = [];
  const data = new Map<string, string>();
  if (stored) data.set(UI_STATE_KEY, JSON.stringify(stored));
  TestBed.configureTestingModule({
    providers: [
      {
        provide: TauriBridge,
        useValue: {
          invoke: vi.fn(async (command: string, args: { path: string; hidden: boolean }) => {
            if (command === "repo_info") return {};
            if (command === "scan_repo_folder") return scans[args.path] ?? [];
            calls.push(args);
            if (args.path === "/r/locked") throw new Error("permission denied");
            return tree[args.path] ?? [];
          }),
        },
      },
      { provide: SpaceActions, useValue: { create } },
      { provide: PaneActions, useValue: { openTerminalIn } },
      { provide: EditorTabs, useValue: { open, openOrganization } },
      {
        provide: SpacesStore,
        useValue: {
          snapshot: signal({ spaces: [], tabs: [], terminals: spaceCwds.map((cwd) => ({ cwd })) }),
        },
      },
      {
        provide: SettingsStore,
        useValue: { settings: signal({ ...DEFAULT_SETTINGS, explorerRoots: roots, ...extra }) },
      },
      {
        provide: UI_STORAGE,
        useValue: {
          getItem: (k: string) => data.get(k) ?? null,
          setItem: (k: string, v: string) => void data.set(k, v),
        },
      },
    ],
  });
  TestBed.overrideComponent(Explorer, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/explorer/explorer.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(Explorer);
  const root = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    for (let i = 0; i < 4; i++) {
      fixture.detectChanges();
      await fixture.whenStable();
    }
  };
  await settle();
  const labels = () =>
    [...root.querySelectorAll('[role="treeitem"]')].map((e) =>
      e.querySelector(".hx-tree-node-label")?.textContent?.trim(),
    );
  const toggle = async (label: string) => {
    const item = [...root.querySelectorAll('[role="treeitem"]')].find(
      (e) => e.querySelector(".hx-tree-node-label")?.textContent?.trim() === label,
    );
    item!.querySelector<HTMLElement>(".hx-tree-node-toggle")!.click();
    await settle();
  };
  const item = (label: string) =>
    [...root.querySelectorAll('[role="treeitem"]')].find(
      (e) => e.querySelector(".hx-tree-node-label")?.textContent?.trim() === label,
    )!;
  const type = async (value: string) => {
    const input = root.querySelector<HTMLInputElement>("input.filter")!;
    input.value = value;
    input.dispatchEvent(new Event("input"));
    await settle();
  };
  return {
    calls,
    data,
    labels,
    toggle,
    create,
    item,
    root,
    settle,
    type,
    openTerminalIn,
    open,
    openOrganization,
  };
}

describe("Explorer with the real hx-tree", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  it("shows the configured root and lists nothing below it until it expands", async () => {
    const { labels, calls } = await setup();
    expect(labels()).toEqual(["/r"]);
    expect(calls).toEqual([{ path: "/r", hidden: false }]);
  });

  it("expands a folder to its subfolders and remembers it", async () => {
    const { labels, toggle, data } = await setup();
    await toggle("/r");
    expect(labels()).toEqual(["/r", "a", "locked"]);
    expect(JSON.parse(data.get(UI_STATE_KEY)!).expandedDirs).toEqual(["/r"]);
  });

  it("shows an unreadable folder without children and without an error", async () => {
    const { labels, toggle } = await setup();
    await toggle("/r");
    await toggle("locked");
    expect(labels()).toEqual(["/r", "a", "locked"]);
  });

  it("restores the expanded folders after a restart", async () => {
    const { labels } = await setup({ expandedDirs: ["/r", "/r/a"] });
    expect(labels()).toEqual(["/r", "a", "deep", "locked"]);
  });

  it("restores expanded folders under a ~ root, whose children have absolute paths", async () => {
    tree["~"] = [dir("/home/x/code")];
    tree["/home/x/code"] = [dir("/home/x/code/app")];
    const { labels } = await setup({ expandedDirs: ["~", "/home/x/code"] }, ["~"]);
    expect(labels()).toEqual(["~", "code", "app"]);
  });

  it("marks directories that have a space", async () => {
    const { toggle, item } = await setup(undefined, ["/r"], ["/r/a/"]);
    await toggle("/r");
    expect(item("a").querySelector(".has-space")).not.toBeNull();
    expect(item("locked").querySelector(".has-space")).toBeNull();
  });

  it("creates a space from the context menu", async () => {
    const { toggle, item, root, create, settle } = await setup();
    await toggle("/r");
    item("a")
      .querySelector(".dir")!
      .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    await settle();
    root.querySelector<HTMLElement>('[role="menuitem"]')!.click();
    await settle();
    expect(create).toHaveBeenCalledWith("/r/a", "");
    expect(root.querySelector('[role="menu"]')).toBeNull();
  });

  it("offers to create a repository group on a folder that contains repositories", async () => {
    scans["/r/a"] = [{ name: "api", path: "/r/a/api", repo: "acme/api" }];
    const { toggle, item, root, settle } = await setup();
    await toggle("/r");
    const entries = async (label: string) => {
      item(label)
        .querySelector(".dir")!
        .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
      await settle();
      return [...root.querySelectorAll<HTMLElement>('[role="menuitem"]')].map((e) =>
        e.textContent?.trim(),
      );
    };
    expect(await entries("locked")).not.toContain("Create repository group…");
    expect(await entries("a")).toContain("Create repository group…");
    [...root.querySelectorAll<HTMLElement>('[role="menuitem"]')]
      .find((e) => e.textContent?.trim() === "Create repository group…")!
      .click();
    await settle();
    expect(root.querySelector("app-repo-group-dialog")).not.toBeNull();
    delete scans["/r/a"];
  });

  it("offers to define a folder as a source root and opens the dialog", async () => {
    const { toggle, item, root, settle } = await setup();
    await toggle("/r");
    item("a")
      .querySelector(".dir")!
      .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    await settle();
    [...root.querySelectorAll<HTMLElement>('[role="menuitem"]')]
      .find((e) => e.textContent?.trim() === "Define as source root")!
      .click();
    await settle();
    expect(root.querySelector("app-source-root-dialog")).not.toBeNull();
  });

  it("badges a folder that is a source root", async () => {
    const sourceRoots = [
      { path: "/r/a/", provider: "github" as const, url: "https://github.com/acme" },
    ];
    const { toggle, item } = await setup(undefined, ["/r"], [], { sourceRoots });
    await toggle("/r");
    expect(item("a").querySelector(".root-badge")).not.toBeNull();
    expect(item("locked").querySelector(".root-badge")).toBeNull();
  });

  it("offers Repositories only on a source root and opens the list", async () => {
    const sourceRoots = [
      { path: "/r/a/", provider: "github" as const, url: "https://github.com/acme" },
    ];
    const { toggle, item, root, settle, openOrganization } = await setup(undefined, ["/r"], [], {
      sourceRoots,
    });
    await toggle("/r");
    const labels = async (name: string) => {
      item(name)
        .querySelector(".dir")!
        .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
      await settle();
      return [...root.querySelectorAll<HTMLElement>('[role="menuitem"]')];
    };
    const other = (await labels("locked")).map((e) => e.textContent?.trim());
    expect(other).not.toContain("Repositories…");
    expect(other).not.toContain("Organization view");
    (await labels("a")).find((e) => e.textContent?.trim() === "Repositories…")!.click();
    await settle();
    expect(root.querySelector("app-repo-list-dialog")).not.toBeNull();
    (root.querySelector("app-repo-list-dialog") as HTMLElement).remove();
    (await labels("a")).find((e) => e.textContent?.trim() === "Organization view")!.click();
    await settle();
    expect(openOrganization).toHaveBeenCalledWith("/r/a/");
  });

  it("offers to start a multi-repo task with the repositories of the folder", async () => {
    scans["/r/a"] = [
      { name: "api", path: "/r/a/api", repo: "acme/api" },
      { name: "local", path: "/r/a/local", repo: null },
      { name: "web", path: "/r/a/web", repo: "acme/web" },
    ];
    const { toggle, item, root, settle } = await setup();
    await toggle("/r");
    item("a")
      .querySelector(".dir")!
      .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    await settle();
    [...root.querySelectorAll<HTMLElement>('[role="menuitem"]')]
      .find((e) => e.textContent?.trim() === "Start multi-repo task…")!
      .click();
    await settle();
    expect(TestBed.inject(TaskStarter).multi()).toEqual(["acme/api", "acme/web"]);
    delete scans["/r/a"];
  });

  it("opens a terminal from the context menu and shows it", async () => {
    const { toggle, item, root, openTerminalIn, open, settle } = await setup();
    await toggle("/r");
    item("a")
      .querySelector(".dir")!
      .dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    await settle();
    const entry = [...root.querySelectorAll<HTMLElement>('[role="menuitem"]')].find(
      (e) => e.textContent?.trim() === "Open terminal here",
    )!;
    entry.click();
    await settle();
    expect(openTerminalIn).toHaveBeenCalledWith("/r/a");
    expect(open).toHaveBeenCalledWith("p9", true);
    expect(TestBed.inject(ExplorerSelection).dir()).toBe("/r/a");
  });

  it("opens a terminal from the inline action of any directory", async () => {
    const { toggle, item, openTerminalIn } = await setup();
    await toggle("/r");
    item("locked").querySelector<HTMLElement>(".open-terminal")!.click();
    expect(openTerminalIn).toHaveBeenCalledWith("/r/locked");
  });

  it("creates (or focuses) a space on double-click", async () => {
    const { toggle, item, create } = await setup();
    await toggle("/r");
    item("a")
      .querySelector(".dir")!
      .dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    expect(create).toHaveBeenCalledWith("/r/a", "");
  });
});

describe("Explorer filter", () => {
  it("filters by name, keeps the ancestors expanded and highlights the match", async () => {
    const { labels, toggle, type, item, data } = await setup({ expandedDirs: ["/r"] });
    await toggle("a");
    await type("DEE");
    expect(labels()).toEqual(["/r", "a", "deep"]);
    expect(item("deep").querySelector(".hit")?.textContent).toBe("dee");
    expect(JSON.parse(data.get(UI_STATE_KEY)!).expandedDirs).toEqual(["/r", "/r/a"]);
  });

  it("shows a message without a match and restores the expansion when cleared", async () => {
    const { labels, root, type } = await setup({ expandedDirs: ["/r"] });
    await type("zzz");
    expect(labels()).toEqual([]);
    expect(root.textContent).toContain("No matching folders");
    await type("");
    expect(labels()).toEqual(["/r", "a", "locked"]);
  });

  it("does not expand a collapsed folder permanently", async () => {
    const { labels, type, data } = await setup({ expandedDirs: ["/r", "/r/a"] });
    await type("deep");
    expect(labels()).toEqual(["/r", "a", "deep"]);
    await type("");
    expect(labels()).toEqual(["/r", "a", "deep", "locked"]);
    expect(JSON.parse(data.get(UI_STATE_KEY)!).expandedDirs).toEqual(["/r", "/r/a"]);
  });

  it("clears the filter on Escape and focuses it on Ctrl+F", async () => {
    const { labels, root, type, settle } = await setup({ expandedDirs: ["/r"] });
    const input = root.querySelector<HTMLInputElement>("input.filter")!;
    root.dispatchEvent(new KeyboardEvent("keydown", { key: "f", ctrlKey: true, bubbles: true }));
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "f", ctrlKey: true, bubbles: true }));
    await type("lock");
    expect(labels()).toEqual(["/r", "locked"]);
    input.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    await settle();
    expect(input.value).toBe("");
    expect(labels()).toEqual(["/r", "a", "locked"]);
  });

  it("keeps the double-click and the space marker on filtered rows", async () => {
    const { toggle, type, item, create } = await setup(undefined, ["/r"], ["/r/a"]);
    await toggle("/r");
    await type("a");
    expect(item("a").querySelector(".has-space")).not.toBeNull();
    item("a")
      .querySelector(".dir")!
      .dispatchEvent(new MouseEvent("dblclick", { bubbles: true }));
    expect(create).toHaveBeenCalledWith("/r/a", "");
  });
});

describe("spaceDirs", () => {
  it("collects cwd and foreground cwd without trailing slashes and skips empty ones", () => {
    expect(
      spaceDirs({
        spaces: [],
        terminals: [
          { space_id: "s1", cwd: "/a/", foreground_cwd: "/a/b" },
          { space_id: "s1", cwd: "" },
          { space_id: "s1" },
          { space_id: "s1", cwd: "/" },
        ],
      }),
    ).toEqual(new Set(["/a", "/a/b", "/"]));
  });

  it("marks the directory of a space, not where its terminals run", () => {
    expect(
      spaceDirs({
        spaces: [{ space_id: "s1", cwd: "/src/gravionlabs/" }],
        terminals: [{ space_id: "s1", cwd: "/src/gravionlabs/nixe" }],
      }),
    ).toEqual(new Set(["/src/gravionlabs"]));
  });

  it("falls back to the terminal directories of a space without one", () => {
    expect(
      spaceDirs({
        spaces: [{ space_id: "s1", cwd: "" }, { space_id: "s2" }],
        terminals: [
          { space_id: "s1", cwd: "/a" },
          { space_id: "s2", foreground_cwd: "/b" },
        ],
      }),
    ).toEqual(new Set(["/a", "/b"]));
  });
});
