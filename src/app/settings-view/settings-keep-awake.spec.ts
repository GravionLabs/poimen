// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { HxTheme } from "@gravionlabs/helix-ui";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { tauri } from "../core/tauri.mock";
import { UiState, UI_STORAGE } from "../core/ui-state";
import { WorktreeRuleSetting } from "../core/worktree-rule-setting";
import { SettingsView } from "./settings-view";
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

afterEach(() => TestBed.resetTestingModule());

/** The Agents page, with the templates of the components read from disk (jsdom has no loader). */
function agentsPage(keepAwake: boolean) {
  tauri.reset();
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: HxTheme, useValue: { setDark: vi.fn() } },
      { provide: UI_STORAGE, useValue: null },
    ],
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
  TestBed.inject(UiState).selectSettingsPage("agents");
  TestBed.inject(SettingsStore)["_settings"].set({
    ...DEFAULT_SETTINGS,
    keepAwake,
  });
  const fixture = TestBed.createComponent(SettingsView);
  fixture.detectChanges();
  return { fixture, host: fixture.nativeElement as HTMLElement };
}

describe("Agents page keep awake switch", () => {
  const LABEL = "Keep the machine awake while agents work";

  it("shows the setting with its hint and writes agents.keepAwake when switched", () => {
    const { fixture, host } = agentsPage(false);
    tauri.answer("set_keep_awake", () => null);
    expect(itemOf(host, LABEL).textContent).toContain("sleep inhibitor");
    const box = toggleOf(host, LABEL);
    expect(box.checked).toBe(false);
    box.checked = true;
    box.dispatchEvent(new Event("change"));
    fixture.detectChanges();
    expect(tauri.calls("set_keep_awake")).toEqual([{ on: true }]);
  });

  it("is on when the setting is", () => {
    expect(toggleOf(agentsPage(true).host, LABEL).checked).toBe(true);
  });
});

describe("Agents page worktree start rule", () => {
  const LABEL = "Start agents on new worktrees without asking";

  async function page(mode: string) {
    const made = agentsPage(false);
    tauri.answer("get_worktree_rule", () => ({ mode, limit: 3 }));
    tauri.answer("set_worktree_rule", (args) => ({
      mode: args?.["allow"] === false ? "ask" : "allow",
      limit: (args?.["limit"] as number | undefined) ?? 3,
    }));
    await TestBed.inject(WorktreeRuleSetting).load();
    made.fixture.detectChanges();
    return made;
  }

  const change = (input: HTMLInputElement, value: string) => {
    input.value = value;
    input.dispatchEvent(new Event("change"));
  };

  it("is on only after a yes and writes the choice when switched", async () => {
    expect(toggleOf((await page("unset")).host, LABEL).checked).toBe(false);
    const { fixture, host } = await page("allow");
    const box = toggleOf(host, LABEL);
    expect(box.checked).toBe(true);
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    fixture.detectChanges();
    expect(tauri.calls("set_worktree_rule")).toEqual([{ allow: false }]);
  });

  it("shows the limit, writes a new one and refuses one below 1", async () => {
    const { fixture, host } = await page("allow");
    const input = host.querySelector<HTMLInputElement>("input.worktree-limit")!;
    expect(input.value).toBe("3");
    change(input, "6");
    await fixture.whenStable();
    expect(tauri.calls("set_worktree_rule")).toEqual([{ limit: 6 }]);
    change(input, "0");
    await fixture.whenStable();
    fixture.detectChanges();
    expect(tauri.calls("set_worktree_rule")).toHaveLength(1);
    expect(host.textContent).toContain("at least 1");
    expect(input.value).toBe("6");
  });
});

describe("Agents page cross-space starts switch", () => {
  const LABEL = "Let agents start terminals and agents in other spaces without asking";

  async function page(crossSpace: boolean) {
    const made = agentsPage(false);
    tauri.answer("get_worktree_rule", () => ({
      mode: "ask",
      limit: 3,
      cross_space: crossSpace,
    }));
    tauri.answer("set_worktree_rule", (args) => ({
      mode: "ask",
      limit: 3,
      cross_space: args?.["crossSpace"] === true,
    }));
    await TestBed.inject(WorktreeRuleSetting).load();
    made.fixture.detectChanges();
    return made;
  }

  it("is off by default and writes only crossSpace when switched on", async () => {
    const { fixture, host } = await page(false);
    const box = toggleOf(host, LABEL);
    expect(box.checked).toBe(false);
    box.checked = true;
    box.dispatchEvent(new Event("change"));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(tauri.calls("set_worktree_rule")).toEqual([{ crossSpace: true }]);
    expect(toggleOf(host, LABEL).checked).toBe(true);
  });

  it("is on when the setting is", async () => {
    expect(toggleOf((await page(true)).host, LABEL).checked).toBe(true);
  });

  it("labels the shared limit", async () => {
    expect((await page(false)).host.textContent).toContain("Agents started without asking");
  });
});

describe("Agents page worktree cleanup switch", () => {
  const LABEL = "Remove the worktree of a finished worker";

  it("is on by default and writes agents.removeFinishedWorktrees when switched off", () => {
    const { fixture, host } = agentsPage(false);
    tauri.answer("set_remove_finished_worktrees", () => null);
    const box = toggleOf(host, LABEL);
    expect(box.checked).toBe(true);
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    fixture.detectChanges();
    expect(tauri.calls("set_remove_finished_worktrees")).toEqual([{ on: false }]);
  });
});

describe("Agents page Deliver switch", () => {
  const LABEL = "GravionLabs Deliver";

  it("shows the effective state and writes deliver.enabled when switched (#2080)", () => {
    const { fixture, host } = agentsPage(false);
    tauri.answer("set_deliver_enabled", () => null);
    const box = toggleOf(host, LABEL);
    expect(box.checked).toBe(true);
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    fixture.detectChanges();
    expect(tauri.calls("set_deliver_enabled")).toEqual([{ on: false }]);
    expect(toggleOf(host, LABEL).checked).toBe(false);
  });
});

describe("Agents page issue mirror switch", () => {
  const LABEL = "Read issues from the local pinax mirror";

  it("is on by default and writes github.issueMirror when switched off", () => {
    const { fixture, host } = agentsPage(false);
    tauri.answer("set_github_issue_mirror", () => null);
    expect(itemOf(host, LABEL).textContent).toContain("hides their age");
    const box = toggleOf(host, LABEL);
    expect(box.checked).toBe(true);
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    fixture.detectChanges();
    expect(tauri.calls("set_github_issue_mirror")).toEqual([{ on: false }]);
    expect(toggleOf(host, LABEL).checked).toBe(false);
  });

  it("is off when the setting is off", () => {
    const { fixture, host } = agentsPage(false);
    TestBed.inject(SettingsStore)["_settings"].update((s) => ({
      ...s,
      githubIssueMirror: false,
    }));
    fixture.detectChanges();
    expect(toggleOf(host, LABEL).checked).toBe(false);
  });
});

describe("Agents page GitHub hosts field", () => {
  it("shows the configured hosts and writes github.hosts from a comma-separated list", () => {
    const { fixture, host } = agentsPage(false);
    TestBed.inject(SettingsStore)["_settings"].update((s) => ({
      ...s,
      githubHosts: ["ghe.example.com"],
    }));
    tauri.answer("set_github_hosts", () => null);
    fixture.detectChanges();
    const input = host.querySelector<HTMLInputElement>("input.github-hosts");
    expect(input?.value).toBe("ghe.example.com");
    input!.value = "ghe.example.com, git.corp.example";
    input!.dispatchEvent(new Event("change"));
    fixture.detectChanges();
    expect(tauri.calls("set_github_hosts")).toEqual([
      { hosts: ["ghe.example.com", "git.corp.example"] },
    ]);
  });
});

describe("Agents page label icons", () => {
  it("warns about unknown icon names and invalid label entries only", async () => {
    const { fixture, host } = agentsPage(false);
    tauri.answer("github_configured_icons", () => [
      { at: "config.json: github.labelIcons", label: "docs", icon: "rocket" },
      { at: "config.json: github.labelIcons", label: "bug", icon: "bug" },
    ]);
    TestBed.inject(SettingsStore)["_settings"].update((s) => ({
      ...s,
      warnings: ["github.labelIcons[0] needs a label; skipped", "layouts: nope"],
    }));
    await vi.waitFor(() => {
      fixture.detectChanges();
      const items = [...host.querySelectorAll("[data-testid=label-icon-warnings] li")];
      expect(items.map((li) => li.textContent!.trim())).toEqual([
        "github.labelIcons[0] needs a label; skipped",
        'config.json: github.labelIcons: unknown icon "rocket" of docs; no icon is shown',
      ]);
    });
  });
});
