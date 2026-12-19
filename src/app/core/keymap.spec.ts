// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { Keymap } from "./keymap";
import { TauriBridge } from "./tauri";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

describe("Keymap.match on macOS", () => {
  afterEach(() => {
    vi.restoreAllMocks();
    TestBed.resetTestingModule();
  });

  it.each([
    [true, null],
    [false, "commandPalette"],
  ])("with a native menu %s gives %s for Cmd+Shift+P", (nativeMenu, action) => {
    vi.spyOn(navigator, "platform", "get").mockReturnValue("MacIntel");
    TestBed.configureTestingModule({
      providers: [{ provide: TauriBridge, useValue: { nativeMenu, invoke: async () => null } }],
    });
    const event = new KeyboardEvent("keydown", { key: "p", metaKey: true, shiftKey: true });
    expect(TestBed.inject(Keymap).match(event, false)).toBe(action);
  });
});
