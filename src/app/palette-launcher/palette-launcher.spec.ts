// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { By } from "@angular/platform-browser";
import { HxPaletteButton } from "@gravionlabs/helix-app";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
import { CommandPalette } from "../core/command-palette";
import { Keymap } from "../core/keymap";
import { APP_ICON, APP_ICON_SVG } from "./app-icon";
import { PaletteLauncher } from "./palette-launcher";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

function render() {
  const open = signal(false);
  const palette = { isOpen: open.asReadonly(), toggle: () => open.update((o) => !o) };
  const keymap = {
    keys: (action: string) => (action === "commandPalette" ? ["Ctrl", "Shift", "P"] : []),
    aria: (action: string) => (action === "commandPalette" ? "Control+Shift+P" : ""),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    imports: [PaletteLauncher],
    providers: [
      { provide: CommandPalette, useValue: palette },
      { provide: Keymap, useValue: keymap },
    ],
  });
  const fixture = TestBed.createComponent(PaletteLauncher);
  fixture.detectChanges();
  const button = (fixture.nativeElement as HTMLElement).querySelector("button")!;
  return { fixture, button, open };
}

describe("palette launcher (#2384)", () => {
  it("opens the palette on a click and closes it on a second one, like the shortcut", () => {
    const { button, open } = render();
    button.click();
    expect(open()).toBe(true);
    button.click();
    expect(open()).toBe(false);
  });

  it("has an accessible name and the keymap's shortcut of the commandPalette action", () => {
    const { fixture, button } = render();
    const hx = fixture.debugElement.query(By.directive(HxPaletteButton)).componentInstance;
    expect(hx.shortcut()).toEqual(["Ctrl", "Shift", "P"]);
    expect(button.getAttribute("aria-label")).toBe("Command palette");
    expect(button.getAttribute("aria-keyshortcuts")).toBe("Control+Shift+P");
  });

  it("shows the app icon", () => {
    const { button } = render();
    expect(button.querySelector("img")?.getAttribute("src")).toBe(APP_ICON);
    expect(APP_ICON_SVG).toBe(readFileSync("src-tauri/icons/source/icon.svg", "utf8").trim());
  });
});
