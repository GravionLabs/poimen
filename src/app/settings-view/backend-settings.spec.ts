// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { type HxCustomSettingItem, HxSettingsRegistry } from "@gravionlabs/helix-app";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { tauri } from "../core/tauri.mock";
import { UiState, UI_STORAGE } from "../core/ui-state";
import { provideAppearanceSettings } from "./appearance-settings";
import { backendPages, type BackendTemplates, type BackendValues } from "./backend-settings";
import { itemOf, overrideEditors } from "./settings-editors.mock";
import { SettingsView } from "./settings-view";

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
afterEach(() => TestBed.resetTestingModule());

function setup(page: string) {
  tauri.reset();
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
  store["_settings"].set({ ...DEFAULT_SETTINGS });
  const fixture = TestBed.createComponent(SettingsView);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  /** Renders until `expected` passes: deferred components finish later. */
  const until = (expected: () => void) =>
    vi.waitFor(() => {
      fixture.detectChanges();
      expected();
    });
  return { fixture, host, store, until };
}

const headings = (host: HTMLElement) =>
  [...host.querySelectorAll("hx-settings-section h2")].map((h) => h.textContent!.trim());

describe("registered Backend pages", () => {
  const backend = () =>
    TestBed.inject(HxSettingsRegistry)
      .groups()
      .find((g) => g.id === "backend");

  it("registers the pages in order, Machines wide, while the view exists", () => {
    const { fixture } = setup("server");
    expect(backend()!.pages.map((p) => [p.title, !!p.wide])).toEqual([
      ["Server", false],
      ["Notifications", false],
      ["Machines", true],
      ["Phones", false],
      ["Agents", false],
      ["Accounts", false],
    ]);
    fixture.destroy();
    expect(backend()).toBeUndefined();
  });

  it("splits each page into sections of declarative and custom items", () => {
    setup("server");
    const shape = (id: string) =>
      TestBed.inject(HxSettingsRegistry)
        .resolve(id)!
        .sections()
        .map((s) => [s.title ?? "", s.items.map((i) => `${i.kind}:${i.id}`)]);
    expect(shape("server")).toEqual([
      [
        "Server",
        [
          "readonly:server-version",
          "readonly:server-state",
          "readonly:server-socket",
          "readonly:server-log",
          "action:restart-server",
        ],
      ],
      ["Terminals", ["toggle:low-priority"]],
      [
        "Terminal history",
        ["toggle:keep-history", "custom:history-per-terminal", "custom:history-total"],
      ],
      ["Agent hooks and MCP", ["custom:hooks"]],
    ]);
    expect(shape("agents")).toEqual([
      ["Harnesses", ["custom:harnesses"]],
      ["Models", ["custom:models"]],
      [
        "",
        [
          "toggle:classic-renderer",
          "toggle:keep-awake",
          "toggle:worktree-starts",
          "toggle:cross-space-starts",
          "custom:worktree-limit",
          "custom:needs-you-labels",
          "custom:cloud-poll",
          "toggle:remove-worktrees",
          "toggle:deliver",
        ],
      ],
      ["Agent actions", ["custom:agent-actions"]],
      ["", ["toggle:issue-mirror"]],
      ["GitHub Enterprise Server", ["custom:github-hosts"]],
      ["Label icons", ["custom:label-icons"]],
      ["Supported agents", ["custom:agent-kinds"]],
    ]);
    expect(shape("notifications")).toEqual([
      [
        "System notifications",
        [
          "toggle:system-notifications",
          "toggle:system-notification-blocked",
          "toggle:system-notification-error",
          "toggle:system-notification-done",
          "toggle:system-notification-question",
        ],
      ],
      ["Command or URL", ["custom:notifications"]],
    ]);
    expect(shape("machines")).toEqual([["", ["custom:machines"]]]);
  });

  it("has every keyword of a custom item in the sources it renders", () => {
    const read = (...paths: string[]) =>
      paths
        .map((path) => readFileSync(`src/app/${path}`, "utf8"))
        .join()
        .toLowerCase();
    const own = "settings-view/backend-settings.html";
    const sources: Record<string, string> = {
      // The install button names its action in hooks-offer.ts.
      server: read(own, "settings-view/backend-settings.ts", "core/hooks-offer.ts"),
      agents: read(own),
      notifications: read("settings-view/notifications-page.html"),
      machines: read("machines-page/machines-page.html", "machines-page/machines-page.ts"),
      accounts: read("settings-view/accounts-editor.html"),
      phones: read("settings-view/devices-settings.html"),
    };
    const pages = backendPages(() => ({}) as BackendTemplates, {
      writeError: () => null,
    } as unknown as BackendValues);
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
    ["Limit in total", "server", "Server"],
    ["classic renderer", "agents", "Agents"],
    ["Keep the machine awake", "agents", "Agents"],
    ["Check machine", "machines", "Machines"],
    ["Restart server", "server", "Server"],
    ["Keep terminal history", "server", "Server"],
    ["Supported agents", "agents", "Agents"],
    ["Notifications", "notifications", "Notifications"],
  ])("finds %s on its page", (query, page, title) => {
    const { fixture, host } = setup(page);
    const search = host.querySelector<HTMLInputElement>('input[type="search"]')!;
    search.value = query;
    search.dispatchEvent(new Event("input"));
    fixture.detectChanges();
    const found = [...host.querySelectorAll(".hx-tree-node-label")].map((e) =>
      e.textContent!.trim(),
    );
    expect(found).toEqual(["Backend", title]);
  });

  it("renders the sections of the Server and Agents pages with their headings", () => {
    const { fixture, host } = setup("server");
    expect(headings(host)).toEqual([
      "Server",
      "Terminals",
      "Terminal history",
      "Agent hooks and MCP",
    ]);
    TestBed.inject(UiState).selectSettingsPage("agents");
    fixture.detectChanges();
    expect(headings(host)).toEqual([
      "Harnesses",
      "Models",
      "Agent actions",
      "GitHub Enterprise Server",
      "Label icons",
      "Supported agents",
    ]);
  });

  it("renders the Notifications and Machines components in their pages", async () => {
    const { host, until } = setup("notifications");
    await until(() => expect(host.querySelector("app-notifications-page")).not.toBeNull());
    TestBed.inject(UiState).selectSettingsPage("machines");
    await until(() => expect(host.querySelector("app-machines-page")).not.toBeNull());
  });

  it("shows the needs-you labels comma-separated and writes the edited list", async () => {
    const { host, until } = setup("agents");
    const input = () => host.querySelector<HTMLInputElement>("input.needs-you-labels")!;
    expect(input().value).toBe("needs-decision");
    const calls: unknown[] = [];
    tauri.answer("set_needs_you_labels", (args) => {
      calls.push(args);
      return null;
    });
    input().value = "ask, review,";
    input().dispatchEvent(new Event("change"));
    await until(() => expect(calls).toEqual([{ labels: ["ask", "review"] }]));
  });

  it("writes the cloud run interval, raised to the minimum of 30 s", async () => {
    const { host, until } = setup("agents");
    const input = () => host.querySelector<HTMLInputElement>("input.cloud-poll")!;
    expect(input().value).toBe("60");
    const calls: unknown[] = [];
    tauri.answer("set_cloud_poll_seconds", (args) => {
      calls.push(args);
      return null;
    });
    input().value = "5";
    input().dispatchEvent(new Event("change"));
    await until(() => expect(calls).toEqual([{ seconds: 30 }]));
  });

  it("shows a write error above the page and takes it away after a successful write", async () => {
    const { host, store, until } = setup("agents");
    const LABEL = "Keep the machine awake while agents work";
    const box = () => itemOf(host, LABEL).querySelector<HTMLInputElement>("input")!;
    const flip = () => {
      box().checked = true;
      box().dispatchEvent(new Event("change"));
    };
    tauri.answer("set_keep_awake", () => Promise.reject(new Error("read-only")));
    flip();
    await until(() => {
      expect(host.querySelector('[role="alert"]')!.textContent).toContain("read-only");
      expect(box().checked).toBe(false);
    });
    tauri.answer("set_keep_awake", () => null);
    flip();
    await until(() => expect(host.querySelector('[role="alert"]')).toBeNull());
    expect(store.settings().keepAwake).toBe(true);
  });
});
