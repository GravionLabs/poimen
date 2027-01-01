import { Injector, signal } from "@angular/core";
import { beforeEach, describe, expect, it, vi } from "vitest";
import { AgentPicker } from "./agent-picker";
import { AgentPrompts } from "./agent-prompt";
import { AgentActions } from "../github/agent-actions";
import { IssueTasks } from "../github/issue-task";
import { AgentRuns } from "../github/agent-runs";
import { GithubFilter } from "../github/github-filter";
import { GithubIssues } from "../github/issues";
import { LeadingLabels } from "../github/leading-labels";
import { GithubMilestones } from "../github/milestones";
import { GithubPulls } from "../github/pulls";
import { CommandPalette, POIMEN_COMMANDS } from "./command-palette";
import { EditorTabs } from "./editor-tabs";
import { NEW_SPACE_REMOTE_REASON } from "./new-space";
import { PANE_EDITOR_REMOTE_REASON } from "./pane-editor";
import { PaletteVisibility } from "./palette-visibility";
import { ProjectEntries } from "./project-entries";
import { NotificationCenter } from "./notification-center";
import { PreviewSelections } from "./preview-selection";
import { ScriptEntries } from "./script-entries";
import { ScriptRuns } from "./script-runs";
import { SafeOutputs } from "../safe-outputs-dialog/safe-outputs";
import { SpaceBoardMove } from "./space-board-move";
import type { ScriptList, ScriptRow } from "./scripts";
import { SpaceActions } from "./space-actions";
import type { Snapshot } from "./snapshot";
import { PanelViews } from "../space-panel/panel-views";
import { SpacesStore } from "./spaces-store";
import { Keymap } from "./keymap";
import { Machines } from "./machines";
import { UI_STORAGE, UiState } from "./ui-state";
import { DEFAULT_SETTINGS, SettingsStore } from "./settings";
import type { Snippet } from "./snippets-model";
import { TauriBridge } from "./tauri";
import { tauri } from "./tauri.mock";
import { StartGate } from "./start-gate";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

const snapshot: Snapshot = {
  spaces: [{ space_id: "w1", label: "One", number: 1, agent_status: "idle" }],
  tabs: [{ tab_id: "w1:t1", space_id: "w1", label: "main", number: 1, agent_status: "idle" }],
  terminals: [
    { terminal_id: "w1:p1", tab_id: "w1:t1", space_id: "w1", agent_status: "idle", cwd: "/a" },
    {
      terminal_id: "w1:p2",
      tab_id: "w1:t1",
      space_id: "w1",
      agent_status: "idle",
      cwd: "/a",
      agent: "claude",
    },
  ],
};

describe("CommandPalette", () => {
  let palette: CommandPalette;
  let project: ProjectEntries;
  let settings: SettingsStore;
  let scriptEntries: ScriptEntries;
  let selections: PreviewSelections;
  let keymap: Keymap;
  const active = signal<string | null>("w1:p1");

  beforeEach(async () => {
    tauri.reset();
    active.set("w1:p1");
    tauri.answer("snapshot", () => snapshot);
    const injector = Injector.create({
      providers: [
        { provide: UI_STORAGE, useValue: null },
        TauriBridge,
        StartGate,
        SpacesStore,
        SettingsStore,
        Keymap,
        UiState,
        SpaceActions,
        AgentPrompts,
        AgentPicker,
        ProjectEntries,
        ScriptEntries,
        ScriptRuns,
        SafeOutputs,
        Machines,
        SpaceBoardMove,
        // The test space has no repository and no pull request: only Files is offered.
        { provide: PanelViews, useValue: { has: (id: string) => id === "files" } },
        PreviewSelections,
        NotificationCenter,
        PaletteVisibility,
        GithubFilter,
        GithubMilestones,
        GithubPulls,
        LeadingLabels,
        GithubIssues,
        AgentRuns,
        AgentActions,
        {
          provide: EditorTabs,
          useValue: { activeId: active, lastSpaceTab: active, groups: () => [] },
        },
        { provide: IssueTasks, useValue: { load: async () => {}, label: () => "Start task…" } },
        CommandPalette,
      ],
    });
    await injector.get(SpacesStore).refresh();
    palette = injector.get(CommandPalette);
    project = injector.get(ProjectEntries);
    settings = injector.get(SettingsStore);
    scriptEntries = injector.get(ScriptEntries);
    selections = injector.get(PreviewSelections);
    keymap = injector.get(Keymap);
  });

  it("lists snippets as Snippet: <label>, an agent one only while the active pane is an agent", () => {
    const snippets: Snippet[] = [
      { label: "tests", text: "cargo test", enter: true, target: "terminal" },
      { label: "deliver", text: "/deliver-loop", enter: true, target: "agent" },
    ];
    settings["_settings"].set({ ...DEFAULT_SETTINGS, snippets });
    palette.open();
    const titles = () => palette.items().flatMap((i) => (i.snippet ? [i.title] : []));
    expect(titles()).toEqual(["Snippet: tests"]);
    expect(palette.items().find((i) => i.snippet)).toMatchObject({ command: "snippet" });
    active.set("w1:p2");
    expect(titles()).toEqual(["Snippet: tests", "Snippet: deliver"]);
    active.set(null);
    expect(titles()).toEqual([]);
  });

  it("offers Deliver milestone… for a local pane and not for a pane on a machine (#746)", () => {
    const titles = () => palette.items().map((i) => i.title);
    palette.open();
    expect(titles()).toContain("Deliver milestone…");
    const local = palette.activePane();
    vi.spyOn(palette, "activePane").mockReturnValue({ ...local!, machine: "box" });
    // The list is a computed over its sources: a changed active tab recomputes it.
    active.set("w1:p2");
    expect(titles()).not.toContain("Deliver milestone…");
  });

  it("offers Deliver milestone… unless Deliver is turned off (#2107)", async () => {
    const offered = () => palette.items().some((i) => i.command === "deliverMilestone");
    palette.open();
    for (const [deliverEnabled, expected] of [
      [false, false],
      [true, true],
      [false, false],
      [null, true],
    ] as const) {
      tauri.answer("get_settings", () => ({ deliverEnabled }));
      await settings.start();
      await vi.waitFor(() => expect(offered()).toBe(expected));
    }
  });

  it("offers Open Pane Editor with its shortcut, disabled with the reason on a machine", () => {
    const entry = () =>
      palette
        .items()
        .filter((i) => i.command === "openPaneEditor")
        .map((i) => [i.title, i.shortcut, i.disabled]);
    // The default shortcut is Cmd+Shift+E on macOS and Ctrl+Shift+E elsewhere: the platform of
    // the machine that runs the test decides which one the keymap shows.
    const shortcut = keymap.mac ? "⇧⌘E" : "Ctrl+Shift+E";
    palette.open();
    expect(entry()).toEqual([["Open Pane Editor", shortcut, undefined]]);
    const local = palette.activePane();
    vi.spyOn(palette, "activePane").mockReturnValue({ ...local!, terminal_id: "box::p1" });
    active.set("w1:p2");
    expect(entry()).toEqual([["Open Pane Editor", shortcut, PANE_EDITOR_REMOTE_REASON]]);
  });

  it("offers New Space… and New Worktree Space…, disabled with the reason on a machine", () => {
    const entries = () =>
      palette
        .items()
        .filter((i) => i.command === "newSpace" || i.command === "newWorktreeSpace")
        .map((i) => [i.title, i.shortcut, i.disabled]);
    palette.open();
    expect(entries()).toEqual([
      ["New Space…", "", undefined],
      ["New Worktree Space…", "", undefined],
    ]);
    const local = palette.activePane();
    vi.spyOn(palette, "activePane").mockReturnValue({ ...local!, terminal_id: "box::p1" });
    active.set("w1:p2");
    expect(entries()).toEqual([
      ["New Space…", "", NEW_SPACE_REMOTE_REASON],
      ["New Worktree Space…", "", NEW_SPACE_REMOTE_REASON],
    ]);
  });

  describe("tabs", () => {
    const entries = (commands: string[], presets: string[] = []) => {
      tauri.answer("project_entries", () => ({
        commands: commands.map((name) => ({ name })),
        presets,
        locked: false,
      }));
      project.setDir("/a");
    };
    const ids = () => palette.sourceTabs().map((t) => t.id);

    it("hides a tab without entries; All is always there", async () => {
      entries([]);
      await project.reload();
      palette.open();
      expect(ids()).toEqual(["all", "commands"]);
      entries(["build"]);
      await project.reload();
      expect(ids()).toEqual(["all", "commands", "project"]);
    });

    it("filters the list by tab and keeps the query when the tab changes", async () => {
      entries(["build"], ["duo"]);
      await project.reload();
      palette.open();
      palette.selectTab("project");
      expect(palette.items().map((i) => i.title)).toEqual(["Project: build", "Preset: duo"]);
      palette.setQuery("duo");
      expect(palette.items().map((i) => i.title)).toEqual(["Preset: duo"]);
      palette.stepTab(-1);
      expect(palette.tab()).toBe("commands");
      expect(palette.query()).toBe("duo");
      expect(palette.items().every((i) => i.source !== "project")).toBe(true);
    });

    it("cycles with step, wrapping around", async () => {
      entries(["build"]);
      await project.reload();
      palette.open();
      const seen = [palette.tab()];
      for (let n = 0; n < 3; n++) {
        palette.stepTab(1);
        seen.push(palette.tab());
      }
      expect(seen).toEqual(["all", "commands", "project", "all"]);
      palette.stepTab(-1);
      expect(palette.tab()).toBe("project");
    });

    it("remembers the last tab, and opens on All while it is hidden", async () => {
      entries(["build"]);
      await project.reload();
      palette.open();
      palette.selectTab("project");
      palette.close();
      palette.open();
      expect(palette.tab()).toBe("project");
      palette.close();
      entries([]);
      await project.reload();
      palette.open();
      expect(palette.tab()).toBe("all");
    });

    it("labels each entry with its source", async () => {
      entries(["build"]);
      await project.reload();
      palette.open();
      const source = (title: string) => palette.items().find((i) => i.title === title);
      expect(palette.sourceLabel(source("Project: build")!)).toBe("Project");
      expect(palette.sourceLabel(source("Open Settings")!)).toBe("Poimen");
    });
  });

  it("lists the poimen commands in order and nothing else", () => {
    palette.open();
    const items = palette.items();
    expect(items[0]).toMatchObject({ command: "newTerminal" });
    const commands = items.map((i) => i.command).filter((c) => c !== "moveSpaceToLane");
    // The test space has no repository and no pull request: only the Files view is offered.
    const withoutViews = POIMEN_COMMANDS.filter(
      (c) => c.id !== "toggleProjectChanges" && c.id !== "toggleProjectChecks",
    );
    expect(commands).toEqual(withoutViews.map((c) => c.id));
  });

  it("offers Release Notes, without a shortcut (#2805)", () => {
    palette.open();
    expect(palette.items().find((i) => i.command === "showReleaseNotes")).toMatchObject({
      title: "Release Notes",
      shortcut: "",
    });
  });

  it("offers Toggle Project Files, and Changes and Checks only while the space has them (#1632)", () => {
    palette.open();
    const titles = palette.items().map((i) => i.title);
    expect(titles).toContain("Toggle Project Files");
    expect(titles).not.toContain("Toggle Project Changes");
    expect(titles).not.toContain("Toggle Project Checks");
    expect(palette.items().find((i) => i.command === "toggleProjectFiles")?.shortcut).toBe("");
  });

  it("offers Move Space to <lane> for the space of the active pane, not into its own lane (#1603)", () => {
    palette.open();
    const lanes = () => palette.items().filter((i) => i.command === "moveSpaceToLane");
    expect(lanes().map((i) => i.title)).toEqual([
      "Move Space to Todo",
      "Move Space to In progress",
      "Move Space to In review",
      "Move Space to Done",
    ]);
    // A space without a status is in the first lane already.
    expect(lanes().map((i) => [i.moveToLane, !!i.disabled])).toEqual([
      ["todo", true],
      ["in-progress", false],
      ["in-review", false],
      ["done", false],
    ]);
    active.set(null);
    expect(lanes()).toEqual([]);
  });

  it("offers Open Space Board", () => {
    palette.open();
    expect(palette.items().find((i) => i.command === "openSpaceBoard")).toMatchObject({
      title: "Open Space Board",
    });
  });

  it("offers Project: Verify", () => {
    palette.open();
    expect(palette.items().find((i) => i.command === "projectVerify")).toMatchObject({
      title: "Project: Verify",
    });
  });

  it("offers the sort commands, and Move Space only in manual mode", async () => {
    palette.open();
    expect(palette.items().map((i) => i.command)).toEqual(
      expect.arrayContaining([
        "sortSpacesManual",
        "sortSpacesByName",
        "sortSpacesByAttention",
        "sortSpacesRecent",
        "sortSpacesNow",
        "moveSpaceUp",
      ]),
    );
    await settings.setSidebarSort("name");
    const commands = palette.items().map((i) => i.command);
    expect(commands).toContain("sortSpacesNow");
    expect(commands).not.toContain("moveSpaceUp");
    expect(commands).not.toContain("moveSpaceDown");
  });

  it("offers no plugin entries", () => {
    palette.open();
    palette.setQuery("plugin");
    expect(palette.items()).toEqual([]);
  });

  it("offers Close Space for the active space", async () => {
    palette.open();
    palette.setQuery("close space");
    expect(palette.items()[0]).toMatchObject({ command: "closeSpace" });
  });

  it("offers Rename Space", async () => {
    palette.open();
    palette.setQuery("rename space");
    expect(palette.items()[0]).toMatchObject({ command: "renameSpace" });
  });

  it("shows the shortcut of a command", async () => {
    palette.open();
    const toggle = palette.items().find((i) => i.key === "command:toggleSidebar");
    expect(toggle?.shortcut).not.toBe("");
  });

  it("groups an empty query under Poimen", async () => {
    palette.open();
    const headings = palette.rows().flatMap((r) => (r.type === "heading" ? [r.label] : []));
    expect(headings).toEqual(["Poimen"]);
    expect(palette.rows()[0]).toMatchObject({ type: "heading", label: "Poimen" });
    expect(palette.items()).toHaveLength(palette.rows().filter((r) => r.type === "item").length);
  });

  it("shows one ranked list with title match positions for a query", async () => {
    palette.open();
    palette.setQuery("zoom");
    expect(palette.rows().every((r) => r.type === "item")).toBe(true);
    const first = palette.rows()[0];
    expect(first.type === "item" && first.positions).toEqual([0, 1, 2, 3]);
  });

  it("finds the words of a title in any order", () => {
    palette.open();
    palette.setQuery("tab close");
    expect(palette.items()[0].title).toBe("Close Tab");
  });

  it("lists the last run entries under Recent, newest first, without repeating them", async () => {
    palette.open();
    for (const key of ["command:closeTab", "command:refresh", "command:zoomIn"]) {
      palette.recordRun(palette.items().find((i) => i.key === key)!);
    }
    palette.recordRun(palette.items().find((i) => i.key === "command:closeTab")!);
    palette.open();
    const rows = palette.rows();
    expect(rows[0]).toMatchObject({ type: "heading", label: "Recent" });
    expect(rows.slice(1, 4).map((r) => r.key)).toEqual([
      "command:closeTab",
      "command:zoomIn",
      "command:refresh",
    ]);
    expect(rows.filter((r) => r.key === "command:closeTab")).toHaveLength(1);
    expect(rows[4]).toMatchObject({ type: "heading", label: "Poimen" });
  });

  it("keeps only the last five run entries and ignores ones that no longer exist", async () => {
    palette.open();
    const keys = ["newTerminal", "closeTab", "closeAll", "refresh", "toggleSidebar", "splitRight"];
    for (const k of keys) palette.recordRun(palette.items().find((i) => i.key === `command:${k}`)!);
    palette.recordRun({ ...palette.items()[0], key: "gone" });
    palette.open();
    const recent = palette
      .rows()
      .slice(1, 5)
      .map((r) => r.key);
    expect(recent).toEqual([
      "command:splitRight",
      "command:toggleSidebar",
      "command:refresh",
      "command:closeAll",
    ]);
  });

  it("filters fuzzily across the commands", async () => {
    palette.open();
    palette.setQuery("tglsb");
    expect(palette.items().map((i) => i.title)).toEqual(["Toggle Sidebar"]);
    palette.setQuery("zoom");
    expect(palette.items().map((i) => i.title)).toEqual(["Zoom In", "Zoom Out", "Reset Zoom"]);
    palette.setQuery("qqqq");
    expect(palette.items()).toEqual([]);
    expect(palette.current()).toBeUndefined();
  });

  it("moves the highlight with wrap-around and resets it on a new query", async () => {
    palette.open();
    const n = palette.items().length;
    palette.move(-1);
    expect(palette.selected()).toBe(n - 1);
    palette.move(1);
    expect(palette.selected()).toBe(0);
    palette.move(1);
    palette.setQuery("a");
    expect(palette.selected()).toBe(0);
  });

  describe("detected scripts", () => {
    const scripts = [
      { source: "npm", name: "build", description: "tsc -p ." },
      { source: "npm", name: "test", description: "vitest" },
    ];
    async function load(commands: string[] = []) {
      tauri.answer("project_entries", () => ({
        commands: commands.map((name) => ({ name, target: "terminal" })),
        presets: [],
        locked: false,
      }));
      tauri.answer("detected_entries", () => scripts);
      project.setDir("/a");
      await project.reload();
      palette.open();
    }

    it("shows a Scripts tab with the command line of each script as its description", async () => {
      await load();
      expect(palette.sourceTabs().map((t) => t.id)).toContain("scripts");
      palette.selectTab("scripts");
      expect(palette.items().map((i) => [i.title, i.description])).toEqual([
        ["Script: build", "tsc -p ."],
        ["Script: test", "vitest"],
      ]);
      expect(palette.items()[0].command).toBe("detectedEntry");
      expect(palette.items()[0].detected).toEqual(scripts[0]);
    });

    it("has no Scripts tab without detected scripts", async () => {
      tauri.answer("detected_entries", () => []);
      project.setDir("/a");
      await project.reload();
      expect(palette.sourceTabs().map((t) => t.id)).not.toContain("scripts");
    });

    it("hides a script whose name a commands[] entry of the project file has", async () => {
      await load(["test"]);
      palette.selectTab("scripts");
      expect(palette.items().map((i) => i.title)).toEqual(["Script: build"]);
      palette.selectTab("all");
      const titles = palette.items().map((i) => i.title);
      expect(titles).toContain("Project: test");
      expect(titles).not.toContain("Script: test");
    });
  });

  describe("agent scripts (#1094)", () => {
    const script = (name: string, more: Partial<ScriptRow> = {}): ScriptRow => ({
      path: `/a/.agents/scripts/${name}.md`,
      fileName: `${name}.md`,
      name,
      description: `Does ${name}`,
      harness: "claude",
      triggers: [],
      errors: [],
      hidden: null,
      trust: "trusted",
      inputs: [],
      usesFile: false,
      usesSelection: false,
      needsScheduleConsent: false,
      droppedTools: [],
      ...more,
    });
    const list = (more: Partial<ScriptList>): ScriptList => ({
      projectDir: "/a/.agents/scripts",
      projectDirExists: true,
      userDir: "/u/scripts",
      project: [],
      user: [],
      errors: [],
      ...more,
    });
    async function load(scripts: Partial<ScriptList>) {
      tauri.answer("scripts_list", () => list(scripts));
      palette.open();
      await scriptEntries.reload();
    }
    it("lists every valid script of the project and the user as Script: <name>", async () => {
      await load({
        project: [script("review"), script("broken", { errors: ["body: empty"] })],
        user: [script("notes"), script("review", { hidden: "Hidden: the project script" })],
      });
      palette.selectTab("scripts");
      const items = palette.items().filter((i) => i.agentScript);
      expect(items.map((i) => [i.title, i.agentScript?.place, i.description])).toEqual([
        ["Script: notes", "user", "Does notes"],
        ["Script: review", "project", "Does review"],
      ]);
      expect(items[0].command).toBe("agentScript");
      expect(items[0].disabled).toBeUndefined();
    });

    it("marks a gh-aw workflow, runs it from its place and disables one that needs an issue", async () => {
      await load({
        project: [
          script("summary", { ghAw: true }),
          script("triage", { ghAw: true, needsEvent: true }),
        ],
      });
      palette.selectTab("scripts");
      const items = palette.items().filter((i) => i.agentScript);
      expect(items.map((i) => [i.title, i.agentScript?.place, i.disabled ?? null])).toEqual([
        ["Script: summary (gh-aw)", "workflows", null],
        ["Script: triage (gh-aw)", "workflows", "runs only on an issue or pull request"],
      ]);
    });

    it("disables a script that needs a file or a selection while no file preview is active", async () => {
      await load({
        user: [
          script("explain", { usesFile: true }),
          script("rewrite", { usesSelection: true }),
          script("both", { usesFile: true, usesSelection: true }),
        ],
      });
      palette.selectTab("scripts");
      const disabled = () =>
        Object.fromEntries(palette.items().map((i) => [i.title, i.disabled ?? null]));
      expect(disabled()).toEqual({
        "Script: both": "needs an open file",
        "Script: explain": "needs an open file",
        "Script: rewrite": "needs a selection",
      });
      // A preview tab with a selection in it satisfies both.
      active.set("preview:/a/main.rs");
      selections.set("/a/main.rs", "fn main() {}");
      expect(disabled()).toEqual({
        "Script: both": null,
        "Script: explain": null,
        "Script: rewrite": null,
      });
      // Without a selection only the one that needs it stays disabled.
      selections.set("/a/main.rs", "");
      expect(disabled()).toEqual({
        "Script: both": "needs a selection",
        "Script: explain": null,
        "Script: rewrite": "needs a selection",
      });
    });

    it("lists no script while no space is focused", async () => {
      active.set(null);
      await load({ user: [script("notes")] });
      expect(palette.items().some((i) => i.agentScript)).toBe(false);
    });
  });

  describe("detected skills", () => {
    const found = [
      { source: "npm", name: "build", description: "tsc" },
      { source: "skills", name: "deliver", description: "Ship an issue" },
      { source: "skills", name: "build", description: "Build skill" },
    ];
    async function load() {
      tauri.answer("project_entries", () => ({
        commands: [{ name: "build", target: "terminal" }],
        presets: [],
        locked: false,
      }));
      tauri.answer("detected_entries", () => found);
      project.setDir("/a");
      await project.reload();
      palette.open();
    }

    it("shows a Skills tab with name and description, apart from the scripts", async () => {
      await load();
      expect(palette.sourceTabs().map((t) => t.id)).toContain("skills");
      palette.selectTab("skills");
      expect(palette.items().map((i) => [i.title, i.description])).toEqual([
        ["Skill: deliver", "Ship an issue"],
        ["Skill: build", "Build skill"],
      ]);
      expect(palette.items()[0].detected).toEqual(found[1]);
    });

    it("keeps a skill that a commands[] entry shares its name with", async () => {
      await load();
      const titles = palette.items().map((i) => i.title);
      expect(titles).toContain("Skill: build");
      expect(titles).not.toContain("Script: build");
    });

    it("has no Skills tab without skills", async () => {
      tauri.answer("detected_entries", () => [found[0]]);
      project.setDir("/a");
      await project.reload();
      expect(palette.sourceTabs().map((t) => t.id)).not.toContain("skills");
    });
  });

  describe("hiding detected entries (#1218)", () => {
    const found = [
      { source: "npm", name: "build", description: "tsc" },
      { source: "npm", name: "test", description: "vitest" },
      { source: "skills", name: "deliver", description: "Ship" },
    ];
    async function load(dir = "/a") {
      tauri.answer("project_entries", () => ({ commands: [], presets: [], locked: false }));
      tauri.answer("detected_entries", () => found);
      tauri.answer("repo_root", () => "/repo");
      tauri.answer("set_palette", () => null);
      project.setDir(dir);
      await project.reload();
      palette.open();
    }
    const titles = () => palette.items().map((i) => i.title);

    it("leaves out a source turned off, with its tab", async () => {
      await load();
      settings["_settings"].set({
        ...DEFAULT_SETTINGS,
        palette: { scripts: false, skills: true, hidden: {} },
      });
      expect(titles()).toEqual(expect.arrayContaining(["Skill: deliver"]));
      expect(titles()).not.toContain("Script: build");
      expect(palette.sourceTabs().map((t) => t.id)).not.toContain("scripts");
      expect(palette.sourceTabs().map((t) => t.id)).toContain("skills");
    });

    it("hides a single entry for its repository root and writes it to the settings", async () => {
      await load();
      expect(project.root()).toBe("/repo");
      const item = palette.items().find((i) => i.title === "Script: build")!;
      await palette.hideDetected(item);
      expect(tauri.calls("set_palette")).toEqual([
        {
          palette: {
            sources: { scripts: true, skills: true },
            hidden: { "/repo": [{ source: "npm", name: "build" }] },
          },
        },
      ]);
      expect(titles()).not.toContain("Script: build");
      expect(titles()).toContain("Script: test");
    });

    it("keeps an entry hidden in another repository visible", async () => {
      await load();
      settings["_settings"].set({
        ...DEFAULT_SETTINGS,
        palette: {
          scripts: true,
          skills: true,
          hidden: { "/elsewhere": [{ source: "npm", name: "build" }] },
        },
      });
      expect(titles()).toContain("Script: build");
    });

    it("shows an entry again once it is removed from the hidden list", async () => {
      await load();
      const hidden = { "/repo": [{ source: "npm", name: "build" }] };
      settings["_settings"].set({
        ...DEFAULT_SETTINGS,
        palette: { scripts: true, skills: true, hidden },
      });
      expect(titles()).not.toContain("Script: build");
      settings["_settings"].set({ ...DEFAULT_SETTINGS });
      expect(titles()).toContain("Script: build");
    });
  });

  describe("project entries", () => {
    const list = (locked: boolean) => ({
      commands: [
        { name: "test", target: "terminal" },
        { name: "review", target: "agent" },
      ],
      presets: ["duo"],
      locked,
    });

    it("lists Project and Preset entries after the poimen commands, in their own group", async () => {
      tauri.answer("project_entries", () => list(false));
      project.setDir("/a");
      await project.reload();
      palette.open();
      const items = palette.items();
      expect(items.slice(-3).map((i) => i.title)).toEqual([
        "Project: test",
        "Project: review",
        "Preset: duo",
      ]);
      expect(items.at(-1)).toMatchObject({
        command: "projectEntry",
        entry: { kind: "preset", name: "duo" },
        locked: false,
      });
      const headings = palette.rows().flatMap((r) => (r.type === "heading" ? [r.label] : []));
      expect(headings).toEqual(["Poimen", "Project"]);
    });

    it("marks every entry locked while the file is untrusted", async () => {
      tauri.answer("project_entries", () => list(true));
      project.setDir("/a");
      await project.reload();
      palette.open();
      expect(
        palette
          .items()
          .filter((i) => i.entry)
          .every((i) => i.locked),
      ).toBe(true);
    });

    it("finds an entry by its name and offers none without a project file", async () => {
      tauri.answer("project_entries", () => list(false));
      project.setDir("/a");
      await project.reload();
      palette.open();
      palette.setQuery("duo");
      expect(palette.items()[0]).toMatchObject({ title: "Preset: duo" });
      project.setDir(undefined);
      await project.reload();
      palette.setQuery("duo");
      expect(palette.items().some((i) => i.entry)).toBe(false);
    });

    it("reads the file again when the palette opens and when the directory changes", async () => {
      tauri.answer("project_entries", () => list(false));
      project.setDir("/a");
      project.setDir("/b");
      await project.reload();
      palette.open();
      expect(tauri.calls("project_entries").map((a) => (a as { dir: string }).dir)).toEqual([
        "/a",
        "/b",
        "/b",
        "/b",
      ]);
    });
  });
});
