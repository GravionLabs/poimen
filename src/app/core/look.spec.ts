// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { Title } from "@angular/platform-browser";
import { HxTheme } from "@gravionlabs/helix-ui";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { ColorSchemeService } from "./color-scheme-service";
import { Look } from "./look";
import { SettingsStore } from "./settings";
import { SpacesStore } from "./spaces-store";
import { TerminalColorSync } from "./terminal-colors";
import { UserSchemes } from "./user-schemes";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

function setup() {
  const settings = signal({
    theme: "dark",
    colorSchema: null,
    colors: { foreground: "#111111" },
    uiFontFamily: null as string | null,
    uiFontSize: 13,
  });
  const waiting = signal(0);
  const setTitle = vi.fn();
  const update = vi.fn();
  const setMode = vi.fn();
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: SettingsStore, useValue: { settings } },
      { provide: SpacesStore, useValue: { appChannel: signal("stable"), waiting } },
      { provide: Title, useValue: { setTitle } },
      { provide: TerminalColorSync, useValue: { update } },
      { provide: ColorSchemeService, useValue: { previewing: () => false, sync: vi.fn() } },
      { provide: HxTheme, useValue: { setMode, dark: () => true } },
      { provide: UserSchemes, useValue: { registry: () => new Map() } },
    ],
  });
  const stop = TestBed.runInInjectionContext(() => TestBed.inject(Look).start());
  TestBed.tick();
  return { settings, waiting, setTitle, update, setMode, stop };
}

/** A change of the tokens on `<html>`, after the observer has had its turn. */
async function retheme(value: string): Promise<void> {
  document.documentElement.setAttribute("data-theme", value);
  await Promise.resolve();
}

describe("Look", () => {
  it("applies title, theme, terminal colors and font, and again on each change", async () => {
    const t = setup();
    expect(t.setMode).toHaveBeenLastCalledWith("dark");
    expect(document.documentElement.style.getPropertyValue("--font-size-ui")).toBe("13px");
    const title = t.setTitle.mock.lastCall?.[0];
    t.waiting.set(2);
    t.settings.update((s) => ({
      ...s,
      theme: "light",
      colors: { foreground: "#222222" },
      uiFontSize: 16,
    }));
    TestBed.tick();
    expect(t.setTitle.mock.lastCall?.[0]).not.toBe(title);
    expect(t.setMode).toHaveBeenLastCalledWith("light");
    expect(t.update).toHaveBeenLastCalledWith({ foreground: "#222222" });
    expect(document.documentElement.style.getPropertyValue("--font-size-ui")).toBe("16px");
    t.update.mockClear();
    await retheme("one");
    expect(t.update).toHaveBeenCalledExactlyOnceWith({ foreground: "#222222" });
  });

  it("does nothing after it is stopped", async () => {
    const t = setup();
    t.stop();
    t.setTitle.mockClear();
    t.setMode.mockClear();
    t.update.mockClear();
    t.waiting.set(3);
    t.settings.update((s) => ({ ...s, theme: "light", uiFontSize: 18 }));
    TestBed.tick();
    await retheme("two");
    expect(t.setTitle).not.toHaveBeenCalled();
    expect(t.setMode).not.toHaveBeenCalled();
    expect(t.update).not.toHaveBeenCalled();
    expect(document.documentElement.style.getPropertyValue("--font-size-ui")).toBe("13px");
  });
});
