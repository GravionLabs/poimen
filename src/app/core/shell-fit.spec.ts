// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { ShellWidth, shellFit } from "./shell-fit";
import { UI_STORAGE, UiState } from "./ui-state";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const sidebar = (width: number, collapsed = false) => ({ width, collapsed });

describe("shellFit", () => {
  it("keeps the panel and the saved sidebar while all of them fit", () => {
    expect(shellFit(1280, sidebar(340), true)).toEqual({ panelFits: true, sidebarMax: 480 });
    expect(shellFit(988, sidebar(340), true)).toEqual({ panelFits: true, sidebarMax: 480 });
  });

  it("collapses the panel first and leaves the sidebar while the editor keeps 320px", () => {
    expect(shellFit(987, sidebar(340), true).panelFits).toBe(false);
    expect(shellFit(800, sidebar(340), true)).toEqual({ panelFits: false, sidebarMax: 376 });
  });

  it("then shrinks the sidebar, never below its minimum", () => {
    expect(shellFit(720, sidebar(340), true).sidebarMax).toBe(296);
    expect(shellFit(500, sidebar(340), true).sidebarMax).toBe(180);
  });

  it("has room for the panel at the minimum window width while the sidebar is collapsed", () => {
    expect(shellFit(720, sidebar(480, true), true).panelFits).toBe(true);
  });

  it("leaves the sidebar alone while the panel is closed", () => {
    expect(shellFit(720, sidebar(480), false).sidebarMax).toBe(480);
  });
});

describe("ShellWidth", () => {
  it("keeps the saved width when the sidebar is pushed against a narrow window", () => {
    vi.stubGlobal("innerWidth", 720);
    TestBed.configureTestingModule({
      providers: [{ provide: UI_STORAGE, useValue: { getItem: () => null, setItem: () => {} } }],
    });
    const ui = TestBed.inject(UiState);
    ui.setSidebarWidth(340);
    ui.spacePanel.show("files");
    const shell = TestBed.inject(ShellWidth);

    shell.resizeSidebar(shell.sidebarWidth());
    expect([shell.sidebarWidth(), ui.sidebarWidth()]).toEqual([296, 340]);
    shell.resizeSidebar(200);
    expect(ui.sidebarWidth()).toBe(200);
    vi.unstubAllGlobals();
  });
});
