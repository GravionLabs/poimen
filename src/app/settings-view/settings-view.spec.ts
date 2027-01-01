// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ColorSchemeService } from "../core/color-scheme-service";
import { DEFAULT_SETTINGS, parseHarnesses, SettingsStore } from "../core/settings";
import { tauri } from "../core/tauri.mock";
import { HooksOffer } from "../core/hooks-offer";
import { ServerRestart } from "../core/server-restart";
import { TauriBridge } from "../core/tauri";
import { UiState, UI_STORAGE, UI_STATE_KEY, type UiStorage } from "../core/ui-state";
import { SettingsView } from "./settings-view";
import { provideAppearanceSettings } from "./appearance-settings";
import { itemOf, overrideEditors, toggleOf } from "./settings-editors.mock";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

afterEach(() => {
  TestBed.resetTestingModule();
  document.documentElement.removeAttribute("style");
});

let storage: UiStorage | null = null;

function setup(
  colorSchema: string | { light: string; dark: string } | null = "dracula",
  explorerRoots: string[] = ["~"],
  page = "appearance",
) {
  tauri.reset();
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [{ provide: UI_STORAGE, useValue: storage }, provideAppearanceSettings()],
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
  store["_settings"].set({ ...DEFAULT_SETTINGS, colorSchema, explorerRoots });
  const schemes = TestBed.inject(ColorSchemeService);
  schemes.sync(typeof colorSchema === "string" ? colorSchema : null);
  const fixture = TestBed.createComponent(SettingsView);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  const option = (name: string) =>
    host.querySelector<HTMLElement>(`[role="option"][data-name="${name}"]`)!;
  return { fixture, host, store, schemes, option };
}

describe("SettingsView agents section", () => {
  beforeEach(() => vi.spyOn(console, "warn").mockImplementation(() => undefined));

  it("lists the harnesses with their availability", async () => {
    const { fixture, host, store } = setup(undefined, undefined, "agents");
    tauri.answer("get_harnesses", () => [
      {
        id: "claude",
        command: ["claude"],
        models: ["opus"],
        defaultModel: null,
        available: true,
      },
      {
        id: "copilot",
        command: ["copilot"],
        models: [],
        defaultModel: null,
        available: false,
      },
      {
        id: "gemini",
        command: ["gemini"],
        models: [],
        defaultModel: null,
        available: true,
      },
    ]);
    // A settings change (config.json edited) reads the harnesses again.
    store["_settings"].set({ ...DEFAULT_SETTINGS, warnings: ["x"] });
    fixture.detectChanges();
    await new Promise((resolve) => setTimeout(resolve));
    fixture.detectChanges();
    const rows = [...host.querySelectorAll(".harnesses tbody tr")].map((li) => li.textContent);
    expect(rows).toHaveLength(3);
    expect(rows[0]).toContain("claude");
    expect(rows[0]).toContain("available");
    expect(rows[1]).toContain("not found");
    expect(rows[2]).toContain("gemini");
    expect(rows[2]).toContain("available");
    const models = [...host.querySelectorAll(".models tbody tr")].map((li) => li.textContent);
    expect(models).toHaveLength(3);
    expect(models[0]).toContain("opus");
    expect(models[2]).toContain("gemini");
  });
});

describe("SettingsView classic renderer toggle", () => {
  const LABEL = "Claude Code: classic renderer (scrollbar in poimen; no focus view)";

  it("writes agents.claude.classicRenderer when switched", () => {
    const { fixture, host } = setup(undefined, undefined, "agents");
    tauri.answer("set_claude_classic_renderer", () => null);
    const box = toggleOf(host, LABEL);
    expect(box.checked).toBe(false);
    expect(box.disabled).toBe(false);
    expect(itemOf(host, LABEL).textContent).toContain("running terminals keep their environment");
    box.checked = true;
    box.dispatchEvent(new Event("change"));
    fixture.detectChanges();
    expect(tauri.calls("set_claude_classic_renderer")).toEqual([{ on: true }]);
  });
});

describe("SettingsView agent actions", () => {
  beforeEach(() => vi.spyOn(console, "warn").mockImplementation(() => undefined));

  it("lists the resolved actions with their source", async () => {
    const { fixture, host, store } = setup(undefined, undefined, "agents");
    tauri.answer("get_agent_actions", () => ({
      actions: [
        {
          id: "plan",
          label: "Plan",
          on: "issue",
          prompt: "Plan {nr}",
          source: "default",
        },
        {
          id: "refine",
          label: "Refine",
          on: "issue",
          prompt: "/x {nr}",
          source: "user",
        },
      ],
      note: null,
    }));
    store["_settings"].set({ ...DEFAULT_SETTINGS, warnings: ["x"] });
    fixture.detectChanges();
    await new Promise((resolve) => setTimeout(resolve));
    fixture.detectChanges();
    const rows = [...host.querySelectorAll(".agent-actions tbody tr")].map((li) => li.textContent);
    expect(rows).toHaveLength(2);
    expect(rows[0]).toContain("Plan");
    expect(rows[0]).toContain("default");
    expect(rows[1]).toContain("user");
    expect(tauri.calls("get_agent_actions")[0]).toEqual({ root: null });
  });
});

describe("parseHarnesses", () => {
  it("reads harnesses and skips malformed entries", () => {
    expect(
      parseHarnesses([
        {
          id: "a",
          command: ["a", "x"],
          models: ["m", 1],
          defaultModel: "m",
          exitInput: "/exit",
          resumeArgs: ["--resume", "{session}"],
          available: true,
          accountEnv: "CLAUDE_CONFIG_DIR",
        },
        { command: ["no-id"] },
        null,
        { id: "b" },
      ]),
    ).toMatchObject([
      {
        id: "a",
        command: ["a", "x"],
        models: ["m"],
        defaultModel: "m",
        exitInput: "/exit",
        resumeArgs: ["--resume", "{session}"],
        available: true,
        accountEnv: "CLAUDE_CONFIG_DIR",
      },
      {
        id: "b",
        command: [],
        models: [],
        defaultModel: null,
        exitInput: null,
        resumeArgs: [],
        available: false,
        accountEnv: null,
      },
    ]);
    expect(parseHarnesses("nope")).toEqual([]);
  });
});

function memoryStorage(
  initial: Record<string, string> = {},
): UiStorage & { data: Map<string, string> } {
  const data = new Map(Object.entries(initial));
  return {
    data,
    getItem: (k) => data.get(k) ?? null,
    setItem: (k, v) => void data.set(k, v),
  };
}

describe("SettingsView categories", () => {
  beforeEach(() => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    storage = null;
  });
  afterEach(() => {
    storage = null;
  });

  /** A node of the helix tree: `g:<group>` or `p:<page>`; a click goes to its row. */
  const item = (host: HTMLElement, node: string) =>
    host.querySelector<HTMLElement>(
      `[role="treeitem"][data-key="${node}"] > .hx-tree-node-content`,
    );
  const titles = (host: HTMLElement) =>
    [...host.querySelectorAll(".hx-tree-node-label")].map((e) => e.textContent!.trim());
  const search = (host: HTMLElement) =>
    host.querySelector<HTMLInputElement>('input[type="search"]')!;
  const type = (fixture: { detectChanges(): void }, host: HTMLElement, text: string) => {
    search(host).value = text;
    search(host).dispatchEvent(new Event("input"));
    fixture.detectChanges();
  };
  const crumb = (host: HTMLElement) =>
    host.querySelector("h1")!.textContent!.replace(/\s+/g, " ").trim();

  it("shows the groups and pages as a tree with a breadcrumb", () => {
    const { host } = setup(undefined, undefined, "explorer");
    expect(host.querySelector('[role="tree"]')).not.toBeNull();
    expect(titles(host)).toEqual([
      "Appearance & Behavior",
      "Appearance",
      "Workspace",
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
      "Backend",
      "Server",
      "Notifications",
      "Machines",
      "Phones",
      "Agents",
      "Accounts",
      "Sandbox",
      "Setup",
      "Profiles",
      "Hosts",
      "General",
      "Export & import",
      "Release notes",
      "Setup",
    ]);
    expect(crumb(host)).toBe("Workspace › Explorer");
    expect(item(host, "p:explorer")!.parentElement!.getAttribute("aria-selected")).toBe("true");
  });

  it("keeps the shared page width and widens the pages with tables or editors", () => {
    const { fixture, host } = setup(undefined, undefined, "explorer");
    const page = () => host.querySelector(".hx-settings-page")!;
    expect(page().classList).not.toContain("hx-settings-page-wide");
    TestBed.inject(UiState).selectSettingsPage("machines");
    fixture.detectChanges();
    expect(page().classList).toContain("hx-settings-page-wide");
  });

  it("falls back to the first page when the stored one no longer exists", () => {
    const { host } = setup(undefined, undefined, "gone");
    expect(crumb(host)).toBe("Appearance & Behavior › Appearance");
  });

  it("selects a page on click and persists it with the collapsed groups", () => {
    const mem = memoryStorage();
    storage = mem;
    const { fixture, host } = setup(undefined, undefined, "appearance");
    item(host, "p:server")!.click();
    fixture.detectChanges();
    item(host, "g:workspace")!.click();
    fixture.detectChanges();
    expect(crumb(host)).toBe("Backend › Server");
    expect(host.textContent).toContain("Agent hooks");
    expect(item(host, "p:explorer")).toBeNull();
    const saved = JSON.parse(mem.data.get(UI_STATE_KEY)!);
    expect(saved.settingsPage).toBe("server");
    expect(saved.settingsCollapsed).toEqual(["workspace"]);
  });

  describe("Server page", () => {
    const harnesses = (available: string[]) =>
      ["claude", "copilot", "gemini"].map((id) => ({
        id,
        command: [id],
        models: [],
        available: available.includes(id),
      }));

    async function server(
      statuses: unknown[],
      available = ["claude", "copilot", "gemini"],
    ): Promise<{
      fixture: ReturnType<typeof setup>["fixture"];
      host: HTMLElement;
    }> {
      const { fixture, host } = setup(undefined, undefined, "server");
      tauri.answer("hooks_status", () => statuses);
      tauri.answer("get_harnesses", () => harnesses(available));
      await TestBed.inject(HooksOffer).refresh();
      fixture.detectChanges();
      return { fixture, host };
    }

    const row = (host: HTMLElement, agent: string) =>
      host.querySelector(`tr[data-agent='${agent}']`)!;
    const cells = (host: HTMLElement, agent: string) =>
      [...row(host, agent).querySelectorAll("td")].map((td) =>
        td.textContent!.replace(/\s+/g, " ").trim(),
      );
    const action = (host: HTMLElement, agent: string) => row(host, agent).querySelector("button");
    const value = (host: HTMLElement, label: string) =>
      itemOf(host, label).querySelector(".hx-settings-value")!.textContent!.trim();

    it("shows a table with the states as tags and the action that names what it does", async () => {
      const { host } = await server([
        { agent: "claude", state: "missing", mcp: "missing" },
        { agent: "copilot", state: "installed", mcp: "installed" },
        { agent: "gemini", state: "partial", mcp: null },
      ]);
      expect(
        [...host.querySelectorAll("table.integrations th[scope='col']")].map((t) =>
          t.textContent!.trim(),
        ),
      ).toEqual(["Agent", "CLI", "Hooks", "MCP", "Action"]);
      expect(cells(host, "claude")).toEqual([
        "✓ found",
        "! missing",
        "! missing",
        "Install hooks and MCP",
      ]);
      expect(cells(host, "copilot")).toEqual(["✓ found", "✓ installed", "✓ installed", ""]);
      expect(action(host, "copilot")).toBeNull();
      expect(cells(host, "gemini")).toEqual(["✓ found", "! partial", "none", "Repair"]);
    });

    it("names the action after what is missing", async () => {
      const { host } = await server([
        { agent: "claude", state: "missing", mcp: null },
        { agent: "copilot", state: "installed", mcp: "missing" },
        { agent: "gemini", state: "unknown", mcp: "unknown" },
      ]);
      expect(action(host, "claude")!.textContent!.trim()).toBe("Install hooks");
      expect(action(host, "copilot")!.textContent!.trim()).toBe("Add MCP server");
      expect(action(host, "gemini")).toBeNull();
      expect(cells(host, "gemini")).toEqual(["✓ found", "? unknown", "? unknown", ""]);
      expect(action(host, "claude")!.classList).toContain("hx-button");
    });

    it("says CLI not found and offers no action for an agent without its CLI", async () => {
      const { host } = await server(
        [
          { agent: "claude", state: "missing", mcp: "missing" },
          { agent: "copilot", state: "installed", mcp: "installed" },
          { agent: "gemini", state: "missing", mcp: null },
        ],
        ["copilot", "gemini"],
      );
      expect(cells(host, "claude")).toEqual(["? CLI not found", "", "", ""]);
      expect(action(host, "claude")).toBeNull();
      expect(action(host, "gemini")).not.toBeNull();
    });

    it("installs one agent and shows its progress, then reads the states again", async () => {
      const { fixture, host } = await server([
        { agent: "claude", state: "missing", mcp: "missing" },
      ]);
      let finish!: () => void;
      tauri.answer(
        "hooks_install",
        () =>
          new Promise<void>((resolve) => {
            finish = resolve;
          }),
      );
      action(host, "claude")!.click();
      fixture.detectChanges();
      expect(tauri.calls("hooks_install")).toEqual([{ agent: "claude" }]);
      expect(row(host, "claude").textContent).toContain("Installing…");
      expect(action(host, "claude")).toBeNull();
      tauri.answer("hooks_status", () => [
        { agent: "claude", state: "installed", mcp: "installed" },
      ]);
      finish();
      await vi.waitFor(() => expect(TestBed.inject(HooksOffer).installing()).toBeNull());
      await fixture.whenStable();
      fixture.detectChanges();
      expect(cells(host, "claude")).toEqual(["✓ found", "✓ installed", "✓ installed", ""]);
    });

    it("lists each account directory after the agents and installs into it (#1602)", async () => {
      const { fixture, host } = await server([
        { agent: "claude", state: "installed", mcp: "installed" },
        { agent: "claude", account: "work", state: "missing", mcp: null },
      ]);
      const account = host.querySelector<HTMLElement>("tr[data-account='work']")!;
      expect(account.querySelector("th")!.textContent!.replace(/\s+/g, " ").trim()).toBe(
        "Claude Code · work",
      );
      tauri.answer("hooks_install", () => undefined);
      account.querySelector("button")!.click();
      await fixture.whenStable();
      expect(tauri.calls("hooks_install")).toEqual([{ agent: "claude", account: "work" }]);
    });

    it("shows an install error in the row of its agent as an alert", async () => {
      const { fixture, host } = await server([
        { agent: "claude", state: "missing", mcp: null },
        { agent: "copilot", state: "missing", mcp: null },
      ]);
      tauri.answer("hooks_install", () => Promise.reject("no write access"));
      action(host, "claude")!.click();
      await fixture.whenStable();
      fixture.detectChanges();
      const alert = row(host, "claude").querySelector("[role='alert']")!;
      expect(alert.textContent).toContain("no write access");
      expect(alert.classList).toContain("error");
      expect(row(host, "copilot").querySelector("[role='alert']")).toBeNull();
      expect(action(host, "claude")).not.toBeNull();
    });

    it("reads the states again on Refresh", async () => {
      const { fixture, host } = await server([{ agent: "claude", state: "missing", mcp: null }]);
      tauri.answer("hooks_status", () => [{ agent: "claude", state: "installed", mcp: null }]);
      (host.querySelector("button.refresh-hooks") as HTMLButtonElement).click();
      await fixture.whenStable();
      fixture.detectChanges();
      expect(cells(host, "claude")[1]).toBe("✓ installed");
    });

    it("shows the server version, state and socket and opens the restart confirmation", async () => {
      const { fixture, host } = setup(undefined, undefined, "server");
      tauri.answer("server_socket_path", () => "/run/user/1/poimen.sock");
      tauri.answer("server_log_path", () => "/run/user/1/server.log");
      item(host, "p:appearance")!.click();
      fixture.detectChanges();
      item(host, "p:server")!.click();
      fixture.detectChanges();
      await vi.waitFor(() => {
        fixture.detectChanges();
        expect(value(host, "Socket")).toBe("/run/user/1/poimen.sock");
      });
      expect(value(host, "Log")).toBe("/run/user/1/server.log");
      expect(value(host, "Version")).toBe("unknown");
      expect(value(host, "State")).toBe("unknown");
      itemOf(host, "poimen-server").querySelector("button")!.click();
      expect(TestBed.inject(ServerRestart).action()).toBe("restart");
    });
  });

  it("lists the supported agent kinds and what each gives on the Agents page", () => {
    const { host } = setup(undefined, undefined, "agents");
    const rows = [...host.querySelectorAll("table[aria-label='Supported agents'] tbody tr")].map(
      (li) => li.textContent!.replace(/\s+/g, " ").trim(),
    );
    expect(rows).toEqual([
      "Claude Codestatus, transcript",
      "GitHub Copilot CLIstatus, transcript",
      "Gemini CLIstatus",
      "Codex CLIstatus, transcript",
      "OpenCodestatus",
    ]);
    expect(host.textContent).toContain("show no status");
  });

  it("restores the collapsed groups from the stored state", () => {
    storage = memoryStorage({
      [UI_STATE_KEY]: JSON.stringify({
        settingsPage: "agents",
        settingsCollapsed: ["backend"],
      }),
    });
    const { host } = setup(undefined, undefined, "agents");
    expect(item(host, "g:backend")!.parentElement!.getAttribute("aria-expanded")).toBe("false");
    expect(item(host, "p:agents")).toBeNull();
    expect(crumb(host)).toBe("Backend › Agents");
  });

  it("persists a group opened again", () => {
    const mem = memoryStorage({
      [UI_STATE_KEY]: JSON.stringify({
        settingsCollapsed: ["backend", "workspace"],
      }),
    });
    storage = mem;
    const { fixture, host } = setup();
    item(host, "g:backend")!.click();
    fixture.detectChanges();
    expect(item(host, "p:server")).not.toBeNull();
    expect(JSON.parse(mem.data.get(UI_STATE_KEY)!).settingsCollapsed).toEqual(["workspace"]);
  });

  it("filters the tree by page title and by setting label, keeping the group", () => {
    const { fixture, host } = setup();
    type(fixture, host, "trusted");
    expect(titles(host)).toEqual(["Workspace", "Trusted projects"]);
    type(fixture, host, "hidden folders");
    expect(titles(host)).toEqual(["Workspace", "Explorer"]);
    // The label of a toggle item.
    type(fixture, host, "Keep terminal history");
    expect(titles(host)).toEqual(["Backend", "Server"]);
    type(fixture, host, "zzz");
    expect(titles(host)).toEqual([]);
    expect(host.textContent).toContain("No settings match.");
    type(fixture, host, "");
    expect(titles(host)).toHaveLength(29);
  });

  it("has a Notifications page with the system notification switches and the notify hooks", () => {
    const { host } = setup(undefined, undefined, "notifications");
    expect(crumb(host)).toBe("Backend › Notifications");
    const headings = [...host.querySelectorAll("hx-settings-section h2")];
    expect(headings.map((h) => h.textContent!.trim())).toEqual([
      "System notifications",
      "Command or URL",
    ]);
    expect(toggleOf(host, "Show system notifications").checked).toBe(true);
  });

  it.each([
    ["color-scheme", "Appearance & Behavior › Appearance"],
    ["herdr", "Backend › Server"],
    ["sandbox", "Sandbox › Setup"],
    ["space-layout", "Workspace › Layouts"],
  ])("opens the retired page %s as its replacement and keeps the stored id", (id, shown) => {
    const { host } = setup(undefined, undefined, id);
    expect(crumb(host)).toBe(shown);
    expect(TestBed.inject(UiState).settingsPage()).toBe(id);
  });

  it.each(["sandbox", "srt", "hosts", "profile"])("finds the Sandbox group by %s", (query) => {
    const { fixture, host } = setup();
    type(fixture, host, query);
    expect(titles(host)).toContain("Sandbox");
  });

  it("expands collapsed groups while searching", () => {
    storage = memoryStorage({
      [UI_STATE_KEY]: JSON.stringify({ settingsCollapsed: ["workspace"] }),
    });
    const { fixture, host } = setup();
    expect(item(host, "p:explorer")).toBeNull();
    type(fixture, host, "explorer");
    expect(item(host, "p:explorer")).not.toBeNull();
  });

  it("previews an import on the Export & import page and writes only on Import", async () => {
    const { fixture, host } = setup(undefined, undefined, "transfer");
    vi.spyOn(TestBed.inject(TauriBridge), "pickJsonFile").mockResolvedValue("/tmp/in.json");
    tauri.answer("settings_import_plan", (args) => ({
      added: [],
      changed: [{ path: "theme", before: "dark", after: "light" }],
      removed: args?.["mode"] === "replace" ? [{ path: "sidebar.layout", before: "split" }] : [],
      invalid: [
        {
          path: "terminal.fontSize",
          reason: "terminal.fontSize 1 must be a number",
        },
      ],
      skipped: [{ path: "trustedProjects", reason: "per machine, never imported" }],
    }));
    tauri.answer("settings_import_apply", () => ({
      added: [],
      changed: [{ path: "theme" }],
      removed: [{ path: "sidebar.layout" }],
      invalid: [],
      skipped: [],
    }));
    const settle = async () => {
      await fixture.whenStable();
      await new Promise((resolve) => setTimeout(resolve));
      fixture.detectChanges();
    };
    const button = (text: string) =>
      [...host.querySelectorAll<HTMLButtonElement>("button")].find(
        (b) => b.textContent!.trim() === text,
      )!;
    button("Import settings…").click();
    await settle();
    const preview = host.querySelector('[aria-label="Import preview"]')!;
    expect(preview.querySelector('[aria-label="Changed"]')!.textContent).toContain("theme");
    expect(preview.querySelector('[aria-label="Invalid"]')!.textContent).toContain(
      "terminal.fontSize",
    );
    expect(preview.querySelector('[aria-label="Skipped"]')!.textContent).toContain(
      "trustedProjects",
    );
    expect(preview.querySelector('[aria-label="Removed"]')).toBeNull();
    button("Replace").click();
    await settle();
    expect(preview.querySelector('[aria-label="Removed"]')!.textContent).toContain(
      "sidebar.layout",
    );
    expect(tauri.calls("settings_import_apply")).toEqual([]);
    button("Import").click();
    await settle();
    expect(tauri.calls("settings_import_apply")).toEqual([
      { path: "/tmp/in.json", mode: "replace", scope: "all" },
    ]);
    expect(host.querySelector('[aria-label="Import preview"]')).toBeNull();
    expect(host.querySelector('p[role="status"]')!.textContent).toContain(
      "0 added, 1 changed, 1 removed",
    );
  });

  it("exports the settings to the file chosen in the save dialog", async () => {
    const { fixture, host } = setup(undefined, undefined, "transfer");
    vi.spyOn(TestBed.inject(TauriBridge), "pickSaveFile").mockResolvedValue("/tmp/out.json");
    tauri.answer("settings_export", () => null);
    [...host.querySelectorAll<HTMLButtonElement>("button")]
      .find((b) => b.textContent!.trim() === "Export settings…")!
      .click();
    await fixture.whenStable();
    await new Promise((resolve) => setTimeout(resolve));
    expect(tauri.calls("settings_export")).toEqual([{ path: "/tmp/out.json", template: null }]);
  });

  it("follows a deep link made while the view is open", () => {
    const { fixture, host } = setup();
    TestBed.inject(UiState).selectSettingsPage("trusted-projects");
    fixture.detectChanges();
    expect(crumb(host)).toBe("Workspace › Trusted projects");
  });
});
