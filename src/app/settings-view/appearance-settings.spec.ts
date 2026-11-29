// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { HxSettingsRegistry, type HxSettingItem } from "@gravionlabs/helix-desktop";
import { HxTheme } from "@gravionlabs/helix-ui";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { followAppearance } from "../core/appearance-sync";
import { bundled } from "../core/color-scheme";
import { ColorSchemeService } from "../core/color-scheme-service";
import {
  DEFAULT_SETTINGS,
  defaultTerminalFontSize,
  SettingsStore,
  type Settings,
} from "../core/settings";
import { tauri } from "../core/tauri.mock";
import { UiState, UI_STORAGE } from "../core/ui-state";
import {
  APPEARANCE_FIXED_HINT,
  appearanceStore,
  chosen,
  groupSchemes,
  pairOf,
  provideAppearanceSettings,
  selectedIn,
} from "./appearance-settings";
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
  document.documentElement.removeAttribute("class");
});

describe("scheme helpers", () => {
  it("groups the registry by appearance, sorted by label", () => {
    const { dark, light } = groupSchemes(bundled);
    expect(dark.map((s) => s.name)).toContain("dracula");
    expect(light.map((s) => s.name)).toContain("one-light");
    expect(dark.map((s) => s.name)).not.toContain("one-light");
    const labels = dark.map((s) => s.label);
    expect(labels).toEqual([...labels].sort((a, b) => a.localeCompare(b)));
  });

  it("selects a single scheme only in the list of its appearance", () => {
    expect(selectedIn("dracula", "dark", bundled)).toBe("dracula");
    expect(selectedIn("dracula", "light", bundled)).toBeNull();
    expect(selectedIn("unknown", "dark", bundled)).toBeNull();
    expect(selectedIn(null, "dark", bundled)).toBeNull();
  });

  it("selects each side of a pair", () => {
    const pair = { light: "one-light", dark: "one-dark" };
    expect(selectedIn(pair, "light", bundled)).toBe("one-light");
    expect(selectedIn(pair, "dark", bundled)).toBe("one-dark");
  });

  it("builds a pair that keeps a single scheme on its side", () => {
    expect(pairOf("dracula", "dark")).toEqual({
      light: "poimen-light",
      dark: "dracula",
    });
    expect(pairOf("one-light", "light")).toEqual({
      light: "one-light",
      dark: "poimen-dark",
    });
    expect(pairOf(null, "dark")).toEqual({
      light: "poimen-light",
      dark: "poimen-dark",
    });
  });

  it("changes one side of a pair and replaces a single scheme", () => {
    const pair = { light: "one-light", dark: "one-dark" };
    expect(chosen(pair, "pair", "dark", "dracula")).toEqual({
      light: "one-light",
      dark: "dracula",
    });
    expect(chosen("dracula", "single", "light", "one-light")).toBe("one-light");
    expect(chosen(null, "pair", "light", "gruvbox-light")).toEqual({
      light: "gruvbox-light",
      dark: "poimen-dark",
    });
  });
});

type ColorSchema = Settings["colorSchema"];

/** The Appearance page as helix registered it, with poimen's sections once the view is rendered. */
const appearancePage = () => TestBed.inject(HxSettingsRegistry).resolve("appearance")!;

/** The app's providers for the Appearance page, with `settings` as the loaded config.json. */
function configure(settings: Partial<Settings> = {}) {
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
  const store = TestBed.inject(SettingsStore);
  store["_settings"].set({ ...DEFAULT_SETTINGS, ...settings });
  return {
    store,
    theme: TestBed.inject(HxTheme),
    schemes: TestBed.inject(ColorSchemeService),
  };
}

/** The settings view on `page`, rendered with the app's providers. */
function render(colorSchema: ColorSchema = "dracula", page = "appearance") {
  const { store, theme, schemes } = configure({ colorSchema });
  const setDark = vi.spyOn(theme, "setDark");
  TestBed.inject(UiState).selectSettingsPage(page);
  schemes.sync(typeof colorSchema === "string" ? colorSchema : null);
  const fixture = TestBed.createComponent(SettingsView);
  fixture.detectChanges();
  const host = fixture.nativeElement as HTMLElement;
  const option = (name: string) =>
    host.querySelector<HTMLElement>(`[role="option"][data-name="${name}"]`)!;
  /** The input of the field labelled `label`. */
  const control = (label: string) =>
    [...host.querySelectorAll<HTMLElement>(".hx-settings-item hx-field")]
      .find((field) => field.querySelector("label")?.textContent?.trim() === label)!
      .querySelector("input")!;
  const radio = (text: string) =>
    [...host.querySelectorAll<HTMLElement>("hx-select-button button[aria-pressed]")].find(
      (b) => b.textContent?.trim() === text,
    )!;
  const sectionTitles = () => [...host.querySelectorAll("h2")].map((h) => h.textContent!.trim());
  return {
    fixture,
    host,
    store,
    theme,
    schemes,
    setDark,
    option,
    control,
    radio,
    sectionTitles,
  };
}

const bg = () => document.documentElement.style.getPropertyValue("--term-bg");

describe("appearanceStore", () => {
  it("reads and writes the theme and the UI font of config.json", async () => {
    const { store } = configure({
      theme: "dark",
      uiFontFamily: "Inter",
      uiFontSize: 14,
    });
    const bridge = appearanceStore(() => store);
    expect([bridge.mode(), bridge.uiFontFamily(), bridge.uiFontSize()]).toEqual([
      "dark",
      "Inter",
      14,
    ]);
    await bridge.setMode("light");
    await bridge.setUiFontFamily(" Fira Sans ");
    await bridge.setUiFontSize(15);
    expect(tauri.calls("set_theme")).toEqual([{ theme: "light" }]);
    expect(tauri.calls("set_ui_font_family")).toEqual([{ family: "Fira Sans" }]);
    expect(tauri.calls("set_ui_font_size")).toEqual([{ size: 15 }]);
    expect([bridge.mode(), bridge.uiFontFamily(), bridge.uiFontSize()]).toEqual([
      "light",
      "Fira Sans",
      15,
    ]);
  });

  it("gives the default UI font as an empty family", () => {
    const { store } = configure({ uiFontFamily: null });
    expect(appearanceStore(() => store).uiFontFamily()).toBe("");
  });

  it("writes nothing for a bad UI font size and keeps the message", async () => {
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
    const { store } = configure();
    await appearanceStore(() => store).setUiFontSize(22);
    expect(tauri.calls("set_ui_font_size")).toEqual([]);
    expect(store.writeError()).toContain("from 10 to 20");
  });
});

describe("the Appearance page", () => {
  beforeEach(() => vi.spyOn(console, "warn").mockImplementation(() => undefined));

  it("is helix's page: Theme and Fonts, then Color scheme, Terminal font and Sounds", () => {
    render();
    const page = appearancePage();
    expect(page.group).toBe("appearance-behavior");
    const sections = page.sections();
    expect(sections.map((s) => s.id)).toEqual([
      "theme",
      "fonts",
      "color-scheme",
      "terminal-font",
      "sounds",
    ]);
    const items = sections.flatMap((s) => s.items.map((i: HxSettingItem) => i.id));
    expect(items).not.toContain("density");
    expect(items).toEqual(["theme", "ui-font", "schemes", "terminal-font", "sounds"]);
  });

  it("keeps the theme and the UI font in config.json, not in HxTheme", async () => {
    const { store, theme } = configure({ theme: "light" });
    const remember = vi.spyOn(Storage.prototype, "setItem");
    const page = appearancePage();
    const item = page.sections()[0].items[0] as Extract<HxSettingItem, { kind: "segmented" }>;
    expect(item.get()).toBe("light");
    await item.set("dark");
    expect(tauri.calls("set_theme")).toEqual([{ theme: "dark" }]);
    TestBed.tick();
    expect(theme.mode()).toBe("dark");
    expect(store.settings().theme).toBe("dark");
    expect(remember).not.toHaveBeenCalled();
  });

  it("follows an external edit of config.json on the page and in the app theme", () => {
    const { fixture, store, theme, radio } = render(null);
    TestBed.runInInjectionContext(() => followAppearance());
    store["_settings"].set({ ...store.settings(), theme: "dark" });
    TestBed.tick();
    fixture.detectChanges();
    expect(theme.mode()).toBe("dark");
    expect(theme.dark()).toBe(true);
    expect(document.documentElement.classList.contains("app-dark")).toBe(true);
    expect(radio("Dark").getAttribute("aria-pressed")).toBe("true");
    store["_settings"].set({ ...store.settings(), theme: "system" });
    TestBed.tick();
    expect(theme.mode()).toBe("system");
  });

  it("renders the sections in order and shows the hint of a scheme that fixes light or dark", () => {
    const { fixture, host, store, sectionTitles } = render("dracula");
    // The theme control has no heading, as on the former page.
    expect(sectionTitles()).toEqual(["Fonts", "Color scheme", "Terminal font", "Sounds"]);
    expect(host.textContent).toContain(APPEARANCE_FIXED_HINT);
    store["_settings"].set({
      ...store.settings(),
      colorSchema: { light: "one-light", dark: "dracula" },
    });
    fixture.detectChanges();
    expect(host.textContent).not.toContain(APPEARANCE_FIXED_HINT);
  });

  it("opens a retired color-scheme page as Appearance, with the scheme picker", () => {
    const { host } = render(undefined, "color-scheme");
    expect(host.querySelector("h1")!.textContent!.replace(/\s+/g, " ").trim()).toBe(
      "Appearance & Behavior › Appearance",
    );
    expect(host.querySelectorAll('[role="listbox"]')).toHaveLength(2);
  });
});

describe("following the theme and the color scheme", () => {
  /** The app's effect with `settings`; the page is not needed. */
  function follow(settings: Partial<Settings>) {
    const env = configure(settings);
    TestBed.runInInjectionContext(() => followAppearance());
    TestBed.tick();
    const set = (next: Partial<Settings>) => {
      env.store["_settings"].set({ ...env.store.settings(), ...next });
      TestBed.tick();
    };
    return { ...env, set };
  }

  it("lets a single scheme fix light or dark without changing the stored theme", () => {
    const { theme, store, set } = follow({
      theme: "light",
      colorSchema: "dracula",
    });
    expect(theme.dark()).toBe(true);
    set({ theme: "system" });
    expect(theme.dark()).toBe(true);
    expect(store.settings().theme).toBe("system");
    expect(tauri.calls("set_theme")).toEqual([]);
  });

  it("gives light or dark back to the theme when the scheme goes", () => {
    const { theme, set } = follow({ theme: "light", colorSchema: "dracula" });
    set({ colorSchema: null });
    expect(theme.mode()).toBe("light");
    expect(theme.dark()).toBe(false);
  });

  it("shows the side of a pair that the theme picks and keeps system following the OS", () => {
    const { theme, set } = follow({
      theme: "dark",
      colorSchema: { light: "one-light", dark: "dracula" },
    });
    expect(bg()).toBe("#282a36");
    set({ theme: "system" });
    // jsdom has no matchMedia: the OS is light.
    expect(theme.mode()).toBe("system");
    expect(bg()).toBe("#fafafa");
  });

  it("leaves a preview alone and applies the saved scheme when it ends", () => {
    const { theme, schemes } = follow({ theme: "dark", colorSchema: null });
    schemes.preview("one-light");
    TestBed.tick();
    expect(theme.dark()).toBe(false);
    expect(bg()).toBe("#fafafa");
    schemes.revert();
    TestBed.tick();
    expect(theme.mode()).toBe("dark");
    expect(bg()).toBe("");
  });
});

describe("the Color scheme section", () => {
  beforeEach(() => vi.spyOn(console, "warn").mockImplementation(() => undefined));

  it("lists the schemes in a dark and a light listbox with swatches", () => {
    const { host, option } = render();
    const lists = host.querySelectorAll('[role="listbox"]');
    expect(lists).toHaveLength(2);
    expect(lists[0].contains(option("dracula"))).toBe(true);
    expect(lists[1].contains(option("one-light"))).toBe(true);
    expect(lists[0].getAttribute("aria-labelledby")).toBe("list-dark");
    expect(option("dracula").querySelectorAll(".sw")).toHaveLength(2 + 16 + 1);
    expect(option("dracula").getAttribute("aria-selected")).toBe("true");
    expect(option("one-light").getAttribute("aria-selected")).toBe("false");
  });

  it("previews a scheme on focus and restores the saved one when focus leaves the list", () => {
    const { fixture, host, schemes, setDark, option } = render("dracula");
    const revert = vi.spyOn(schemes, "revert");
    option("one-light").focus();
    expect(bg()).toBe("#fafafa");
    expect(setDark).toHaveBeenLastCalledWith(false);
    option("one-light").dispatchEvent(
      new FocusEvent("focusout", { bubbles: true, relatedTarget: null }),
    );
    fixture.detectChanges();
    expect(revert).toHaveBeenCalledOnce();
    expect(
      host.querySelector('[role="option"][aria-selected="true"]')!.getAttribute("data-name"),
    ).toBe("dracula");
    expect(tauri.calls("set_color_schema")).toEqual([]);
  });

  it("keeps the preview while focus moves inside the list", () => {
    const { schemes, option } = render();
    const revert = vi.spyOn(schemes, "revert");
    option("dracula").dispatchEvent(
      new FocusEvent("focusout", {
        bubbles: true,
        relatedTarget: option("catppuccin"),
      }),
    );
    expect(revert).not.toHaveBeenCalled();
  });

  it("previews on hover and reverts when the mouse leaves", () => {
    const { schemes, option } = render("dracula");
    const revert = vi.spyOn(schemes, "revert");
    option("one-light").dispatchEvent(new MouseEvent("mouseenter"));
    expect(bg()).toBe("#fafafa");
    option("one-light").parentElement!.dispatchEvent(new MouseEvent("mouseleave"));
    expect(revert).toHaveBeenCalledOnce();
  });

  it("ends a preview when the page goes away", () => {
    const { fixture, schemes, option } = render("dracula");
    option("one-light").dispatchEvent(new MouseEvent("mouseenter"));
    expect(schemes.previewing()).toBe(true);
    fixture.destroy();
    expect(schemes.previewing()).toBe(false);
  });

  it("saves on click", () => {
    const { option } = render();
    option("vesper").click();
    expect(tauri.calls("set_color_schema")).toEqual([{ schema: "vesper" }]);
  });

  it("saves on Enter and Space but not on other keys", () => {
    const { option } = render();
    option("vesper").dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    option("vesper").dispatchEvent(new KeyboardEvent("keydown", { key: " ", bubbles: true }));
    option("vesper").dispatchEvent(new KeyboardEvent("keydown", { key: "a", bubbles: true }));
    expect(tauri.calls("set_color_schema")).toEqual([{ schema: "vesper" }, { schema: "vesper" }]);
  });

  it("moves between options with the arrow keys, Home and End", () => {
    const { host, option } = render();
    const options = [
      ...host.querySelector('[role="listbox"]')!.querySelectorAll<HTMLElement>('[role="option"]'),
    ];
    const first = options[0];
    first.focus();
    first.dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    expect(document.activeElement).toBe(options[1]);
    options[1].dispatchEvent(new KeyboardEvent("keydown", { key: "End", bubbles: true }));
    expect(document.activeElement).toBe(options.at(-1));
    options
      .at(-1)!
      .dispatchEvent(new KeyboardEvent("keydown", { key: "ArrowDown", bubbles: true }));
    expect(document.activeElement).toBe(options.at(-1));
    options.at(-1)!.dispatchEvent(new KeyboardEvent("keydown", { key: "Home", bubbles: true }));
    expect(document.activeElement).toBe(first);
    expect(option("dracula").getAttribute("tabindex")).toBe("0");
  });

  it("saves one side of a pair", () => {
    const { option } = render({ light: "one-light", dark: "one-dark" });
    option("dracula").click();
    expect(tauri.calls("set_color_schema")).toEqual([
      { schema: { light: "one-light", dark: "dracula" } },
    ]);
  });

  it("switches to a pair that keeps the current scheme, and back", () => {
    const { fixture, store, radio } = render("dracula");
    radio("Light/dark pair").click();
    expect(tauri.calls("set_color_schema")).toEqual([
      { schema: { light: "poimen-light", dark: "dracula" } },
    ]);
    store["_settings"].set({
      ...DEFAULT_SETTINGS,
      theme: "dark",
      colorSchema: { light: "one-light", dark: "dracula" },
    });
    TestBed.tick();
    fixture.detectChanges();
    radio("Single scheme").click();
    expect(tauri.calls("set_color_schema")[1]).toEqual({ schema: "dracula" });
  });

  it("saves the theme from helix's Theme item", () => {
    const { radio } = render(null);
    radio("Light").click();
    expect(tauri.calls("set_theme")).toEqual([{ theme: "light" }]);
  });

  it("is found by the labels of its lists", () => {
    render();
    const page = appearancePage();
    const schemes = page.sections().find((s) => s.id === "color-scheme")!.items[0];
    expect(schemes.keywords).toEqual(
      expect.arrayContaining(["Single scheme", "Light/dark pair", "Dark schemes", "Light schemes"]),
    );
  });
});

describe("the font items", () => {
  beforeEach(() => vi.spyOn(console, "warn").mockImplementation(() => undefined));

  const type = (input: HTMLInputElement, value: string, event: "change" | "input") => {
    input.value = value;
    input.dispatchEvent(new Event(event));
  };

  it("writes the terminal and UI font family and size on change", async () => {
    const { control } = render();
    type(control("Terminal font family"), "Fira Code", "change");
    type(control("UI font family"), "Inter", "change");
    type(control("Terminal font size"), "15", "change");
    type(control("UI font size"), "14", "change");
    await vi.waitFor(() => {
      expect(tauri.calls("set_terminal_font_family")).toEqual([{ family: "Fira Code" }]);
      expect(tauri.calls("set_ui_font_family")).toEqual([{ family: "Inter" }]);
      expect(tauri.calls("set_terminal_font_size")).toEqual([{ size: 15 }]);
      expect(tauri.calls("set_ui_font_size")).toEqual([{ size: 14 }]);
    });
  });

  it("writes nothing while a size is typed", () => {
    const { control } = render();
    type(control("Terminal font size"), "1", "input");
    type(control("UI font size"), "1", "input");
    expect(tauri.calls("set_terminal_font_size")).toEqual([]);
    expect(tauri.calls("set_ui_font_size")).toEqual([]);
  });

  it.each([
    ["UI font size", "5", "from 10 to 20"],
    ["UI font size", "100", "from 10 to 20"],
    ["UI font size", "22", "from 10 to 20"],
    ["Terminal font size", "5", "from 6 to 72"],
    ["Terminal font size", "100", "from 6 to 72"],
  ])("shows the message and writes nothing for %s %s", async (label, value, message) => {
    const { fixture, host, control } = render();
    const input = control(label);
    type(input, value, "change");
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(host.querySelector(".error")?.textContent).toContain(message);
    });
    expect(tauri.calls("set_ui_font_size")).toEqual([]);
    expect(tauri.calls("set_terminal_font_size")).toEqual([]);
    const settings = TestBed.inject(SettingsStore).settings();
    expect([settings.uiFontSize, settings.fontSize]).toEqual([
      DEFAULT_SETTINGS.uiFontSize,
      DEFAULT_SETTINGS.fontSize,
    ]);
    await vi.waitFor(() =>
      expect(input.value).toBe(
        String(label.startsWith("UI") ? settings.uiFontSize : settings.fontSize),
      ),
    );
  });

  it("clears the terminal font size to the platform default", async () => {
    const { control } = render();
    type(control("Terminal font size"), " ", "change");
    await vi.waitFor(() => expect(tauri.calls("clear_terminal_font_size")).toEqual([{}]));
    expect(tauri.calls("set_terminal_font_size")).toEqual([]);
  });

  it("offers the font lists and shows the default terminal font and size as placeholders", () => {
    const { host, control } = render();
    const family = control("Terminal font family");
    expect(family.getAttribute("list")).toBe("mono-fonts");
    expect(control("UI font family").getAttribute("list")).toBe("ui-fonts");
    expect(host.querySelectorAll("#mono-fonts option").length).toBeGreaterThan(0);
    expect(host.querySelectorAll("#ui-fonts option").length).toBeGreaterThan(0);
    expect(family.placeholder).not.toBe("");
    const size = control("Terminal font size");
    expect([size.min, size.max, size.placeholder]).toEqual([
      "6",
      "72",
      String(defaultTerminalFontSize()),
    ]);
  });

  it("shows each font family and size side by side, as on the former page", () => {
    const { host } = render();
    const rows = [...host.querySelectorAll(".fields.aligned")];
    expect(
      rows.map((row) => [...row.querySelectorAll("label")].map((l) => l.textContent!.trim())),
    ).toEqual([
      ["UI font family", "UI font size"],
      ["Terminal font family", "Terminal font size"],
    ]);
    expect(host.querySelector("hx-input-number")).toBeNull();
  });

  it("keeps the font items searchable", () => {
    render();
    const sections = appearancePage().sections();
    const words = (id: string) =>
      sections.find((s) => s.id === id)!.items.flatMap((i) => i.keywords ?? []);
    expect(words("fonts")).toEqual(expect.arrayContaining(["UI font family", "UI font size"]));
    expect(words("terminal-font")).toEqual(
      expect.arrayContaining(["Terminal font family", "Terminal font size"]),
    );
    expect(words("theme")).toEqual(expect.arrayContaining(["Theme", "Light", "Dark", "System"]));
  });
});

describe("the Sounds section", () => {
  beforeEach(() => vi.spyOn(console, "warn").mockImplementation(() => undefined));

  it("writes the sound switches and files and offers a Test button per sound", () => {
    const { fixture, host } = render();
    tauri.answer("set_sound", () => null);
    const boxes = host.querySelectorAll<HTMLInputElement>('.sound-row input[role="switch"]');
    expect(boxes).toHaveLength(2);
    boxes[0].checked = true;
    boxes[0].dispatchEvent(new Event("change"));
    const files = host.querySelectorAll<HTMLInputElement>('input[placeholder="Built-in tone"]');
    files[1].value = " ~/done.wav ";
    files[1].dispatchEvent(new Event("change"));
    fixture.detectChanges();
    expect(tauri.calls("set_sound")).toEqual([
      { kind: "blocked", value: true },
      { kind: "done", value: "~/done.wav" },
    ]);
    const tests = [...host.querySelectorAll("button")].filter(
      (b) => b.textContent!.trim() === "Test",
    );
    expect(tests).toHaveLength(2);
    expect(host.querySelectorAll(".fields.sound-row")).toHaveLength(2);
  });
});
