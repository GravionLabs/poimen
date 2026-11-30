// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import type { TemplateRef } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import {
  HxSettingsRegistry,
  hxFilterSettings,
  type HxActionSettingItem,
  type HxCustomSettingItem,
} from "@gravionlabs/helix-desktop";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { TauriBridge } from "../core/tauri";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE, UiState } from "../core/ui-state";
import { provideAppearanceSettings } from "./appearance-settings";
import { generalPages } from "./general-settings";
import { overrideEditors } from "./settings-editors.mock";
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

afterEach(() => {
  TestBed.resetTestingModule();
  document.documentElement.removeAttribute("style");
});

describe("generalPages", () => {
  const template = {} as TemplateRef<unknown>;
  const values = {
    busy: vi.fn(() => false),
    exportSettings: vi.fn(() => Promise.resolve()),
    importSettings: vi.fn(() => Promise.resolve()),
    openSetup: vi.fn(),
  };
  let registry: HxSettingsRegistry;

  beforeEach(() => {
    TestBed.resetTestingModule();
    registry = TestBed.inject(HxSettingsRegistry);
    for (const page of generalPages(() => template, values)) registry.registerPage(page);
  });

  it("adds the Export & import page to helix's General group, the last of the tree", () => {
    registry.registerGroup({ id: "backend", title: "Backend", order: 200 });
    expect(registry.groups().map((g) => g.title)).toEqual([
      "Appearance & Behavior",
      "Backend",
      "General",
    ]);
    expect(
      registry
        .groups()
        .at(-1)!
        .pages.map((p) => p.id),
    ).toEqual(["transfer", "setup"]);
  });

  it("opens the first-run setup from its page (#1443)", () => {
    const [item] = registry.resolve("setup")!.sections()[0].items;
    expect((item as HxActionSettingItem).buttonLabel).toBe("Open Setup");
    void (item as HxActionSettingItem).run();
    expect(values.openSetup).toHaveBeenCalledOnce();
  });

  it("has two actions and a custom item for the import preview in one section", () => {
    const sections = registry.resolve("transfer")!.sections();
    expect(sections.map((s) => s.title)).toEqual(["Export & import"]);
    const [exporting, importing, plan] = sections[0].items;
    expect((exporting as HxActionSettingItem).buttonLabel).toBe("Export settings…");
    expect((importing as HxActionSettingItem).buttonLabel).toBe("Import settings…");
    expect((plan as HxCustomSettingItem).template).toBe(template);

    void (exporting as HxActionSettingItem).run();
    expect(values.exportSettings).toHaveBeenCalledOnce();
    expect(values.importSettings).not.toHaveBeenCalled();
    void (importing as HxActionSettingItem).run();
    expect(values.importSettings).toHaveBeenCalledOnce();
  });

  it("disables both actions while a transfer runs", () => {
    const [exporting, importing] = registry.resolve("transfer")!.sections()[0].items;
    expect(exporting.disabled!()).toBe(false);
    values.busy.mockReturnValue(true);
    expect(exporting.disabled!()).toBe(true);
    expect(importing.disabled!()).toBe(true);
    values.busy.mockReturnValue(false);
  });

  it.each(["Export settings", "Import settings", "Replace"])(
    "is found by the search for %s",
    (query) => {
      const found = hxFilterSettings(registry.groups(), query);
      expect(found.flatMap((g) => g.pages.map((p) => p.id))).toContain("transfer");
    },
  );
});

describe("General page in hx-settings-view", () => {
  function setup() {
    tauri.reset();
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
    TestBed.inject(UiState).selectSettingsPage("transfer");
    const fixture = TestBed.createComponent(SettingsView);
    fixture.detectChanges();
    const host = fixture.nativeElement as HTMLElement;
    const button = (text: string) =>
      [...host.querySelectorAll<HTMLButtonElement>("button")].find(
        (b) => b.textContent!.trim() === text,
      )!;
    return { fixture, host, button };
  }

  it("shows the section with its two actions under General", () => {
    const { host, button } = setup();
    expect(host.querySelector("h1")!.textContent!.replace(/\s+/g, " ").trim()).toBe(
      "General › Export & import",
    );
    expect(host.querySelector("h2")!.textContent!.trim()).toBe("Export & import");
    expect(button("Export settings…").classList).toContain("hx-button");
    expect(button("Import settings…").classList).toContain("hx-button");
  });

  it("shows why an export failed", async () => {
    const { fixture, host, button } = setup();
    vi.spyOn(TestBed.inject(TauriBridge), "pickSaveFile").mockResolvedValue("/tmp/out.json");
    tauri.answer("settings_export", () => Promise.reject("no write access"));
    button("Export settings…").click();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(host.querySelector(".page-content hx-message")?.textContent).toContain(
        "no write access",
      );
    });
  });
});
