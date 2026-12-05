// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { HxSettingsRegistry, type HxCustomSettingItem } from "@gravionlabs/helix-desktop";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore, type Settings } from "../core/settings";
import { tauri } from "../core/tauri.mock";
import { TauriBridge } from "../core/tauri";
import { UiState, UI_STORAGE } from "../core/ui-state";
import { provideAppearanceSettings } from "./appearance-settings";
import { overrideEditors, toggleOf } from "./settings-editors.mock";
import { SettingsView } from "./settings-view";
import { moved, withRoot, workspacePages, type WorkspaceTemplates } from "./workspace-settings";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

beforeEach(() => vi.spyOn(console, "warn").mockImplementation(() => undefined));

afterEach(() => {
  TestBed.resetTestingModule();
  document.documentElement.removeAttribute("style");
});

describe("explorer root helpers", () => {
  it("moves an item and clamps at the ends", () => {
    expect(moved(["a", "b", "c"], 0, 1)).toEqual(["b", "a", "c"]);
    expect(moved(["a", "b", "c"], 2, -1)).toEqual(["a", "c", "b"]);
    expect(moved(["a", "b"], 0, -1)).toEqual(["a", "b"]);
  });

  it("appends a new root once", () => {
    expect(withRoot(["~"], "/srv")).toEqual(["~", "/srv"]);
    expect(withRoot(["~", "/srv"], "/srv")).toEqual(["~", "/srv"]);
  });

  it("treats the absolute and the ~ spelling of a root as the same", () => {
    const home = "/Users/x";
    expect(withRoot(["~/Source"], "/Users/x/Source", home)).toEqual(["~/Source"]);
    expect(withRoot(["~"], "/Users/x", home)).toEqual(["~"]);
    expect(withRoot(["~"], "/Users/x/", home)).toEqual(["~"]);
    expect(withRoot(["/Users/x/Source"], "/Users/x/Source/", home)).toEqual(["/Users/x/Source"]);
    expect(withRoot(["~"], "/Users/xy", home)).toEqual(["~", "/Users/xy"]);
  });

  it("matches Windows spellings of a root below the home directory", () => {
    const home = "C:\\Users\\x";
    expect(withRoot(["~/Source"], "C:\\Users\\x\\Source", home)).toEqual(["~/Source"]);
    expect(withRoot(["~"], "c:\\users\\X\\", home)).toEqual(["~"]);
    expect(withRoot(["~"], "C:\\Users\\xy", home)).toEqual(["~", "C:\\Users\\xy"]);
    expect(withRoot(["~"], "D:\\src", home)).toEqual(["~", "D:\\src"]);
  });
});

function setup(page: string, settings: Partial<Settings> = {}) {
  tauri.reset();
  tauri.answer("schedules_list", () => ({ paused: false, schedules: [] }));
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [{ provide: UI_STORAGE, useValue: null }, provideAppearanceSettings()],
  });
  TestBed.overrideComponent(SettingsView, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      styleUrls: undefined,
      template: readFileSync("src/app/settings-view/settings-view.html", "utf8"),
    },
  });
  overrideEditors();
  TestBed.inject(UiState).selectSettingsPage(page);
  const store = TestBed.inject(SettingsStore);
  store["_settings"].set({ ...DEFAULT_SETTINGS, ...settings });
  const fixture = TestBed.createComponent(SettingsView);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  /** Renders until `expected` passes: writes and deferred editors finish later. */
  const until = (expected: () => void) =>
    vi.waitFor(() => {
      fixture.detectChanges();
      expected();
    });
  return { fixture, host, store, until };
}

function flip(box: HTMLInputElement, checked: boolean): void {
  box.checked = checked;
  box.dispatchEvent(new Event("change"));
}

const button = (host: HTMLElement, label: string) =>
  host.querySelector<HTMLButtonElement>(`button[aria-label="${label}"]`)!;

const headings = (host: HTMLElement) =>
  [...host.querySelectorAll("hx-settings-section h2")].map((h) => h.textContent!.trim());

describe("registered Workspace pages", () => {
  it("registers the pages in order while the view exists", () => {
    const { fixture } = setup("explorer");
    const registry = TestBed.inject(HxSettingsRegistry);
    const workspace = () => registry.groups().find((g) => g.id === "workspace");
    expect(workspace()!.pages.map((p) => p.title)).toEqual([
      "Explorer",
      "Templates",
      "Layouts",
      "Snippets",
      "Repository groups",
      "Source roots",
      "Board lanes",
      "Palette",
      "Schedules",
      "Keyboard",
      "Trusted projects",
    ]);
    fixture.destroy();
    expect(workspace()).toBeUndefined();
  });

  it("splits each page into sections of items, with toggles for the independent switches", () => {
    setup("explorer");
    const registry = TestBed.inject(HxSettingsRegistry);
    const shape = (id: string) =>
      registry
        .resolve(id)!
        .sections()
        .map((s) => [s.title ?? "", s.items.map((i) => `${i.kind}:${i.id}`)]);
    expect(shape("explorer")).toEqual([
      ["Folders", ["custom:explorer-roots", "toggle:show-hidden"]],
      ["File links", ["segmented:file-links-open"]],
    ]);
    expect(shape("palette")).toEqual([
      ["Detected sources", ["toggle:palette-source-scripts", "toggle:palette-source-skills"]],
      ["", ["custom:hidden-entries"]],
    ]);
    expect(shape("schedules")).toEqual([
      ["", ["toggle:schedules-paused"]],
      ["", ["custom:schedules"]],
    ]);
    expect(shape("trusted-projects")).toEqual([["", ["custom:trusted-projects"]]]);
    for (const id of ["spaces", "layouts", "snippets", "keyboard"]) {
      expect(shape(id)).toEqual([["", [`custom:${id}`]]]);
    }
  });

  it("has every keyword of an editor item in its templates", () => {
    const read = (...names: string[]) =>
      names
        .map((name) => readFileSync(`src/app/settings-view/${name}.html`, "utf8"))
        .join()
        .toLowerCase();
    const sources: Record<string, string> = {
      explorer: read("workspace-settings"),
      spaces: read("space-templates-editor"),
      layouts: read("layouts-editor", "layout-tabs-editor"),
      snippets: read("snippets-editor"),
      "repo-groups": read("repo-groups-editor"),
      "source-roots": read("source-roots-editor"),
      "board-lanes": read("board-lanes-editor"),
      palette: read("palette-editor"),
      schedules: read("schedules-editor"),
      keyboard: read("shortcuts-editor"),
      "trusted-projects": read("workspace-settings"),
    };
    const off = { get: () => false, set: () => Promise.resolve() };
    const pages = workspacePages(() => ({}) as WorkspaceTemplates, {
      showHidden: off,
      fileLinksOpen: { get: () => "external", set: () => Promise.resolve() },
      paletteSource: () => off,
      schedulesPaused: off,
    });
    for (const page of pages) {
      const items = page.sections().flatMap((s) => s.items);
      for (const item of items.filter((i) => i.kind === "custom") as HxCustomSettingItem[]) {
        for (const keyword of item.keywords!) {
          expect(sources[page.id], `${page.id}: ${keyword}`).toContain(keyword.toLowerCase());
        }
      }
    }
  });

  it.each([
    ["hidden folders", "explorer", "Explorer", "Show hidden folders"],
    ["Pause all schedules", "schedules", "Schedules", "Pause all schedules"],
    ["Skills", "palette", "Palette", "Show skills in the palette"],
    ["Record", "keyboard", "Keyboard", "Record"],
    ["Revoke", "trusted-projects", "Trusted projects", "No project is trusted."],
  ])("finds %s on its page and highlights the item", async (query, id, title, text) => {
    const { fixture, host, until } = setup(id);
    const search = host.querySelector<HTMLInputElement>('input[type="search"]')!;
    search.value = query;
    search.dispatchEvent(new Event("input"));
    fixture.detectChanges();
    const found = [...host.querySelectorAll(".hx-tree-node-label")].map((e) =>
      e.textContent!.trim(),
    );
    expect(found).toContain(title);
    const hits = () => [...host.querySelectorAll(".hx-settings-hit")];
    expect(hits()).toHaveLength(1);
    await until(() => expect(hits()[0].textContent).toContain(text));
  });

  it("renders each editor in its page", async () => {
    const { host, until } = setup("spaces");
    const editors: [string, string][] = [
      ["spaces", "app-space-templates-editor"],
      ["layouts", "app-layouts-editor"],
      ["snippets", "app-snippets-editor"],
      ["repo-groups", "app-repo-groups-editor"],
      ["source-roots", "app-source-roots-editor"],
      ["board-lanes", "app-board-lanes-editor"],
      ["palette", "app-palette-editor"],
      ["schedules", "app-schedules-editor"],
      ["keyboard", "app-shortcuts-editor"],
    ];
    for (const [page, selector] of editors) {
      TestBed.inject(UiState).selectSettingsPage(page);
      await until(() => expect(host.querySelector(selector), page).not.toBeNull());
    }
  });
});

describe("Explorer page", () => {
  const roots = (explorerRoots: string[]) => setup("explorer", { explorerRoots });

  it("lists the roots and keeps the last one", () => {
    const { host } = roots(["~"]);
    expect(headings(host)).toEqual(["Folders", "File links"]);
    expect(host.querySelector(".path")!.textContent).toBe("~");
    expect(button(host, "Remove ~").disabled).toBe(true);
    expect(button(host, "Move ~ up").disabled).toBe(true);
  });

  it("removes and reorders roots", () => {
    const { host } = roots(["~", "/srv"]);
    button(host, "Move /srv up").click();
    expect(tauri.calls("set_explorer_roots")).toEqual([{ roots: ["/srv", "~"] }]);
  });

  it("removes a root", () => {
    const { host } = roots(["~", "/srv"]);
    button(host, "Remove ~").click();
    expect(tauri.calls("set_explorer_roots")).toEqual([{ roots: ["/srv"] }]);
  });

  it("adds a folder from the picker and ignores a cancel", async () => {
    const { host } = roots(["~"]);
    const pick = vi.spyOn(TestBed.inject(TauriBridge), "pickDirectory");
    pick.mockResolvedValueOnce(null).mockResolvedValueOnce("/srv/projects");
    const add = [...host.querySelectorAll<HTMLButtonElement>("button")].find((b) =>
      b.textContent?.includes("Add folder"),
    )!;
    add.click();
    await Promise.resolve();
    expect(tauri.calls("set_explorer_roots")).toEqual([]);
    add.click();
    await vi.waitFor(() =>
      expect(tauri.calls("set_explorer_roots")).toEqual([{ roots: ["~", "/srv/projects"] }]),
    );
  });

  it("saves the hidden folders option on change", async () => {
    const { host, store, until } = setup("explorer");
    flip(toggleOf(host, "Show hidden folders"), true);
    await until(() => expect(toggleOf(host, "Show hidden folders").checked).toBe(true));
    expect(tauri.calls("set_explorer_show_hidden")).toEqual([{ show: true }]);
    expect(store.settings().explorerShowHidden).toBe(true);
  });

  it("shows a write error of the hidden folders option and puts the switch back", async () => {
    const { host, until } = setup("explorer");
    tauri.answer("set_explorer_show_hidden", () => {
      throw new Error("read-only");
    });
    flip(toggleOf(host, "Show hidden folders"), true);
    await until(() => {
      expect(host.querySelector(".error")?.textContent).toContain("read-only");
      expect(toggleOf(host, "Show hidden folders").checked).toBe(false);
    });
  });
});

describe("Palette page toggles", () => {
  it("shows the saved sources", () => {
    const { host } = setup("palette", {
      palette: { scripts: true, skills: false, hidden: {} },
    });
    expect(toggleOf(host, "Show scripts in the palette").checked).toBe(true);
    expect(toggleOf(host, "Show skills in the palette").checked).toBe(false);
  });

  it("turns a source off by writing only palette", async () => {
    const { host } = setup("palette");
    flip(toggleOf(host, "Show skills in the palette"), false);
    expect(tauri.calls("set_palette")).toEqual([
      { palette: { sources: { scripts: true, skills: false }, hidden: {} } },
    ]);
  });

  it("shows a write error and puts the switch back", async () => {
    const { host, until } = setup("palette");
    tauri.answer("set_palette", () => {
      throw "disk full";
    });
    flip(toggleOf(host, "Show scripts in the palette"), false);
    await until(() => {
      expect(host.querySelector("app-palette-editor [role=alert]")?.textContent).toContain(
        "disk full",
      );
      expect(toggleOf(host, "Show scripts in the palette").checked).toBe(true);
    });
  });
});

describe("Schedules page toggle", () => {
  it("pauses all schedules and reads the list again", async () => {
    const { host, until } = setup("schedules");
    await until(() => expect(host.querySelector("app-schedules-editor")).not.toBeNull());
    tauri.answer("schedules_list", () => ({ paused: true, schedules: [] }));
    flip(toggleOf(host, "Pause all schedules"), true);
    await until(() => expect(toggleOf(host, "Pause all schedules").checked).toBe(true));
    expect(tauri.calls("set_schedules_paused")).toEqual([{ paused: true }]);
  });

  it("shows a write error and puts the switch back", async () => {
    const { host, until } = setup("schedules");
    await until(() => expect(host.querySelector("app-schedules-editor")).not.toBeNull());
    tauri.answer("set_schedules_paused", () => {
      throw "triggers is not an object";
    });
    flip(toggleOf(host, "Pause all schedules"), true);
    await until(() => {
      expect(host.querySelector("app-schedules-editor [role=alert]")?.textContent).toContain(
        "triggers is not an object",
      );
      expect(toggleOf(host, "Pause all schedules").checked).toBe(false);
    });
  });
});

describe("Trusted projects page", () => {
  const revokeButtons = (host: HTMLElement) => [
    ...host.querySelectorAll<HTMLButtonElement>('ul[aria-label="Trusted projects"] button'),
  ];

  it("says so when no project is trusted", () => {
    const { host } = setup("trusted-projects");
    expect(revokeButtons(host)).toHaveLength(0);
    expect(host.textContent).toContain("No project is trusted.");
  });

  it("lists the roots and revokes one", async () => {
    const { host, store, until } = setup("trusted-projects", {
      trustedProjects: { "/work/b": "h2", "/work/a": "h1" },
    });
    const rows = [...host.querySelectorAll('ul[aria-label="Trusted projects"] .path')];
    expect(rows.map((r) => r.textContent)).toEqual(["/work/a", "/work/b"]);
    revokeButtons(host)[0].click();
    await until(() => expect(revokeButtons(host)).toHaveLength(1));
    expect(tauri.calls("revoke_project")).toEqual([{ root: "/work/a" }]);
    expect(store.settings().trustedProjects).toEqual({ "/work/b": "h2" });
  });

  it("keeps the root and shows the error when the revoke fails", async () => {
    const { host, store, until } = setup("trusted-projects", {
      trustedProjects: { "/work/a": "h1" },
    });
    tauri.answer("revoke_project", () => {
      throw "disk full";
    });
    revokeButtons(host)[0].click();
    await until(() => expect(host.querySelector(".error")?.textContent).toContain("disk full"));
    expect(store.settings().trustedProjects).toEqual({ "/work/a": "h1" });
  });
});
