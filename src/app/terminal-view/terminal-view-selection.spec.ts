// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { Terminal } from "../core/snapshot";
import { SettingsStore, DEFAULT_SETTINGS } from "../core/settings";
import { SpaceActions } from "../core/space-actions";
import { TauriBridge } from "../core/tauri";
import { TerminalStreamService } from "../core/terminal-stream";

const fake = vi.hoisted(() => ({ options: {} as Record<string, unknown> }));

vi.mock("@xterm/xterm", () => ({
  Terminal: class {
    cols = 80;
    rows = 24;
    unicode = { activeVersion: "6" };
    parser = { registerOscHandler() {} };
    constructor(public options: Record<string, unknown>) {
      fake.options = options;
    }
    loadAddon() {}
    open() {}
    registerLinkProvider() {}
    onData() {}
    attachCustomKeyEventHandler() {}
    focus() {}
    dispose() {}
  },
}));
vi.mock("@xterm/addon-unicode11", () => ({ Unicode11Addon: class {} }));
vi.mock("@xterm/addon-fit", () => ({
  FitAddon: class {
    fit() {}
  },
}));
vi.mock("@xterm/addon-web-links", () => ({ WebLinksAddon: class {} }));
vi.mock("@xterm/addon-search", () => ({
  SearchAddon: class {
    onDidChangeResults() {
      return { dispose() {} };
    }
  },
}));
vi.mock("@xterm/addon-image", () => ({ ImageAddon: class {} }));
vi.mock("@xterm/addon-webgl", () => ({
  WebglAddon: class {
    onContextLoss() {}
  },
}));

import { TerminalView } from "./terminal-view";

const pane: Terminal = {
  terminal_id: "w1:p1",
  tab_id: "w1:t1",
  space_id: "w1",
  agent_status: "idle",
};

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
    errorOnUnknownElements: false,
  });
  globalThis.ResizeObserver = class {
    observe() {}
    disconnect() {}
  } as unknown as typeof ResizeObserver;
});

afterEach(() => TestBed.resetTestingModule());

async function setup() {
  const open = vi.fn(async () => ({ open: true, resize: vi.fn(), close: vi.fn() }));
  TestBed.configureTestingModule({
    providers: [
      { provide: SettingsStore, useValue: { settings: signal(DEFAULT_SETTINGS) } },
      { provide: TerminalStreamService, useValue: { open } },
      { provide: TauriBridge, useValue: { openUrl: vi.fn(), invokeRaw: vi.fn() } },
      { provide: SpaceActions, useValue: { notify: vi.fn() } },
    ],
  });
  TestBed.overrideComponent(TerminalView, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      imports: [],
      template: readFileSync("src/app/terminal-view/terminal-view.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(TerminalView);
  const body = document.createElement("div");
  Object.assign(fixture.componentInstance, {
    body: () => ({ nativeElement: body }),
    pane: signal(pane),
    wanted: signal("observe"),
  });
  fixture.detectChanges();
  await fixture.whenStable();
  await vi.waitFor(() => expect(open).toHaveBeenCalled());
}

describe("TerminalView selection (#2806)", () => {
  it("lets Option+drag select on macOS while the program uses the mouse", async () => {
    await setup();
    expect(fake.options["macOptionClickForcesSelection"]).toBe(true);
  });
});
