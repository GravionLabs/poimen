// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { HxTheme } from "@gravionlabs/helix-ui";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { tauri } from "../core/tauri.mock";
import { UiState, UI_STORAGE } from "../core/ui-state";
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
