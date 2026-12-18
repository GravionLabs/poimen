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

/** The Server page, with the templates of the components read from disk (jsdom has no loader). */
function serverPage() {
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
  TestBed.inject(UiState).selectSettingsPage("server");
  TestBed.inject(SettingsStore)["_settings"].set({ ...DEFAULT_SETTINGS });
  const fixture = TestBed.createComponent(SettingsView);
  fixture.detectChanges();
  return { fixture, host: fixture.nativeElement as HTMLElement };
}

const KEEP = "Keep terminal history on disk";
const limit = (host: HTMLElement, label: string) =>
  itemOf(host, label).querySelector<HTMLInputElement>('input[type="number"]')!;
const perTerminal = (host: HTMLElement) => limit(host, "Limit per terminal (MiB)");
const total = (host: HTMLElement) => limit(host, "Limit in total (MiB)");

function change(input: HTMLInputElement, value: string): void {
  input.value = value;
  input.dispatchEvent(new Event("change"));
}

describe("Server page terminal history", () => {
  it("shows the defaults and the privacy note", () => {
    const { host } = serverPage();
    expect(itemOf(host, KEEP).textContent).toContain("stored in files");
    expect(toggleOf(host, KEEP).checked).toBe(true);
    expect(perTerminal(host).value).toBe("8");
    expect(total(host).value).toBe("256");
    expect(perTerminal(host).labels![0].textContent!.trim()).toBe("Limit per terminal (MiB)");
    expect([perTerminal(host).min, perTerminal(host).step]).toEqual(["1", "1"]);
  });

  it("writes the setting when the switch and a limit change", () => {
    const { fixture, host } = serverPage();
    tauri.answer("set_terminal_history", () => null);
    const box = toggleOf(host, KEEP);
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    fixture.detectChanges();
    // The limits stay usable while history is off.
    expect(total(host).disabled).toBe(false);
    change(total(host), "64");
    fixture.detectChanges();
    change(perTerminal(host), "4");
    fixture.detectChanges();
    expect(tauri.calls("set_terminal_history")).toEqual([
      { enabled: false, perTerminalMib: 8, totalMib: 256 },
      { enabled: false, perTerminalMib: 8, totalMib: 64 },
      { enabled: false, perTerminalMib: 4, totalMib: 64 },
    ]);
  });

  it("writes nothing while a limit is typed, only on change", () => {
    const { fixture, host } = serverPage();
    tauri.answer("set_terminal_history", () => null);
    const input = total(host);
    for (const typed of ["1", "12", "128"]) {
      input.value = typed;
      input.dispatchEvent(new Event("input"));
      fixture.detectChanges();
    }
    expect(tauri.calls("set_terminal_history")).toEqual([]);
  });

  it.each(["0", "-3", "1.5", ""])(
    "refuses the limit %j, shows why and restores the field",
    async (value) => {
      const { fixture, host } = serverPage();
      tauri.answer("set_terminal_history", () => null);
      change(perTerminal(host), value);
      await fixture.whenStable();
      fixture.detectChanges();
      expect(tauri.calls("set_terminal_history")).toEqual([]);
      expect(perTerminal(host).value).toBe("8");
      expect(host.querySelector('[role="alert"]')!.textContent).toContain("at least 1");
    },
  );

  it("restores the field and the switch when the backend refuses the write", async () => {
    const { fixture, host } = serverPage();
    tauri.answer("set_terminal_history", () => Promise.reject(new Error("read-only")));
    change(total(host), "64");
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(host.querySelector('[role="alert"]')!.textContent).toContain("read-only");
    });
    expect(total(host).value).toBe("256");
    const box = toggleOf(host, KEEP);
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    await vi.waitFor(() => expect(toggleOf(host, KEEP).checked).toBe(true));
  });
});

describe("Server page low CPU share switch", () => {
  const LABEL = "Run terminals at a low CPU share";

  it("is on by default, or off when the setting is", () => {
    const { fixture, host } = serverPage();
    expect(itemOf(host, LABEL).textContent).toContain("new terminals");
    expect(toggleOf(host, LABEL).checked).toBe(true);
    TestBed.inject(SettingsStore)["_settings"].set({
      ...DEFAULT_SETTINGS,
      lowTerminalPriority: false,
    });
    fixture.detectChanges();
    expect(toggleOf(host, LABEL).checked).toBe(false);
  });

  it("writes the setting when switched", () => {
    const { fixture, host } = serverPage();
    tauri.answer("set_terminal_priority", () => null);
    const box = toggleOf(host, LABEL);
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    fixture.detectChanges();
    expect(tauri.calls("set_terminal_priority")).toEqual([{ low: false }]);
  });

  it("puts the switch back and shows the error when the write fails", async () => {
    const { fixture, host } = serverPage();
    tauri.answer("set_terminal_priority", () => Promise.reject(new Error("read-only")));
    const box = toggleOf(host, LABEL);
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(host.querySelector('[role="alert"]')!.textContent).toContain("read-only");
      expect(toggleOf(host, LABEL).checked).toBe(true);
    });
  });
});
