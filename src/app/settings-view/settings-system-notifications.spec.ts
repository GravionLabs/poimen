// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { HxTheme } from "@gravionlabs/helix-ui";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { type SystemNotificationSettings } from "../core/system-notification-settings";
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

const SWITCHES: readonly [keyof SystemNotificationSettings, string][] = [
  ["enabled", "Show system notifications"],
  ["blocked", "When an agent is blocked"],
  ["error", "When an agent failed"],
  ["done", "When an agent is done"],
  ["showQuestion", "Show the question of the agent"],
];

function page(systemNotifications: Partial<SystemNotificationSettings> = {}) {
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
  TestBed.inject(UiState).selectSettingsPage("notifications");
  TestBed.inject(SettingsStore)["_settings"].set({
    ...DEFAULT_SETTINGS,
    systemNotifications: { ...DEFAULT_SETTINGS.systemNotifications, ...systemNotifications },
  });
  const fixture = TestBed.createComponent(SettingsView);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  const box = (label: string) => toggleOf(host, label);
  const flip = (label: string) => {
    box(label).click();
    fixture.detectChanges();
  };
  return { fixture, host, box, flip };
}

describe("Notifications page system notification switches (#2589)", () => {
  it("shows the value of each setting and the two descriptions", () => {
    const { box, host } = page({ blocked: false, done: true, showQuestion: true });
    expect(SWITCHES.map(([, label]) => box(label).checked)).toEqual([
      true,
      false,
      true,
      true,
      true,
    ]);
    expect(itemOf(host, "Show system notifications").textContent).toContain(
      "A notification of your system while the poimen window is not focused. With poimen closed " +
        "nothing is shown; the command or URL below works then.",
    );
    expect(itemOf(host, "Show the question of the agent").textContent).toContain(
      "The text can show on a locked or shared screen.",
    );
  });

  it.each(SWITCHES)("writes only %s when its switch is flipped", (key, label) => {
    const { box, flip } = page();
    tauri.answer("set_system_notification", () => null);
    const on = !DEFAULT_SETTINGS.systemNotifications[key];
    flip(label);
    expect(tauri.calls("set_system_notification")).toEqual([{ key, on }]);
    expect(box(label).checked).toBe(on);
  });

  it("disables the other four while the first is off and keeps their values", () => {
    const { box, flip } = page({ done: true });
    tauri.answer("set_system_notification", () => null);
    const rest = () => SWITCHES.slice(1).map(([, label]) => box(label));
    expect(rest().map((b) => b.disabled)).toEqual([false, false, false, false]);
    flip("Show system notifications");
    expect(box("Show system notifications").disabled).toBe(false);
    expect(rest().map((b) => b.disabled)).toEqual([true, true, true, true]);
    expect(rest().map((b) => b.checked)).toEqual([true, true, true, false]);
  });

  it("puts the switch back and shows the error when the write fails", async () => {
    const { fixture, host, box, flip } = page();
    tauri.answer("set_system_notification", () => Promise.reject(new Error("read-only")));
    flip("When an agent is done");
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(host.querySelector('[role="alert"]')!.textContent).toContain("read-only");
      expect(box("When an agent is done").checked).toBe(false);
    });
  });
});
