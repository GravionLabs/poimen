// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { SpaceNode, Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { UI_STORAGE } from "../core/ui-state";
import { SplitPane } from "../ui/helix-candidates/split-pane/split-pane";
import { SplitPaneStub } from "../ui/helix-candidates/split-pane/split-pane.testing";
import { Sidebar } from "./sidebar";
import { inlineSpaceCard } from "./space-card.mock";

const MB = 1024 * 1024;

const space = (panes: Partial<Terminal>[]): SpaceNode => ({
  workspace: {
    space_id: "w1",
    label: "One",
    number: 1,
    agent_status: "idle",
  },
  rows: panes.map((p, i) => ({
    pane: {
      terminal_id: `t${i}`,
      tab_id: `b${i}`,
      space_id: "w1",
      agent_status: "idle",
      ...p,
    } as Terminal,
    name: `t${i}`,
    worktree: false,
    tab: "t",
  })),
});

async function setup(panes: Partial<Terminal>[]) {
  TestBed.resetTestingModule();
  const openUrl = vi.fn(async () => undefined);
  const invoke = vi.fn(async (command: string) =>
    command === "terminal_processes"
      ? [
          {
            pid: 1,
            ppid: 0,
            command: "claude",
            memory_bytes: 3 * MB,
            memory_kind: "pss",
            cpu_percent: 1,
          },
        ]
      : { interval_ms: 1, capacity: 1, samples: [], memory_peak: null, cpu_peak: null },
  );
  TestBed.configureTestingModule({
    providers: [
      {
        provide: SpacesStore,
        useValue: {
          spaces: signal([space(panes)]),
          disconnected: signal<string | null>(null),
          ensureBackend: vi.fn(),
        },
      },
      {
        provide: SettingsStore,
        useValue: {
          settings: signal(DEFAULT_SETTINGS),
          writeError: signal(null),
        },
      },
      { provide: TauriBridge, useValue: { openUrl, invoke } },
      { provide: UI_STORAGE, useValue: null },
    ],
  });
  inlineSpaceCard();
  TestBed.overrideComponent(Sidebar, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/sidebar/sidebar.html", "utf8"),
    },
  });
  TestBed.overrideComponent(Sidebar, {
    remove: { imports: [SplitPane] },
    add: { imports: [SplitPaneStub] },
  });
  const fixture = TestBed.createComponent(Sidebar);
  for (let i = 0; i < 3; i++) {
    fixture.detectChanges();
    await fixture.whenStable();
  }
  return { root: fixture.nativeElement as HTMLElement, invoke, fixture };
}

const flush = async (fixture: { detectChanges(): void; whenStable(): Promise<unknown> }) => {
  for (let i = 0; i < 8; i++) {
    await Promise.resolve();
    fixture.detectChanges();
    await fixture.whenStable();
  }
};

const button = (root: HTMLElement) =>
  root.querySelector<HTMLButtonElement>("button.resources-toggle");

describe("process overview of a space (#1692)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  it("shows the button with resource data and not without", async () => {
    const { root } = await setup([{ memory_bytes: 10 * MB }]);
    const el = button(root);
    expect(el?.getAttribute("aria-label")).toBe("Processes of One");
    expect(el?.querySelector("app-icon")).not.toBeNull();
    const none = await setup([{}]);
    expect(button(none.root)).toBeNull();
  });

  it("opens one section per terminal with the space total, and Escape returns the focus", async () => {
    const { root, fixture, invoke } = await setup([
      { memory_bytes: 10 * MB },
      { memory_bytes: 20 * MB, cpu_percent: 5 },
    ]);
    const el = button(root)!;
    el.focus();
    el.click();
    await flush(fixture);
    expect(invoke).toHaveBeenCalledWith("terminal_processes", { terminalId: "t0" });
    expect(invoke).toHaveBeenCalledWith("terminal_processes", { terminalId: "t1" });
    const pop = document.body.textContent ?? "";
    expect(pop).toContain("30 MB");
    expect(
      document.querySelectorAll("section[aria-label='t0'], section[aria-label='t1']").length,
    ).toBe(2);
    document.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    document.activeElement?.dispatchEvent(
      new KeyboardEvent("keydown", { key: "Escape", bubbles: true }),
    );
    await flush(fixture);
    expect(document.querySelector("section[aria-label='t0']")).toBeNull();
    expect(document.activeElement).toBe(el);
  });

  it("opens the same overview from the memory chip of the details line on every click", async () => {
    const { root, fixture } = await setup([{ memory_bytes: 10 * MB }, { memory_bytes: 20 * MB }]);
    const chip = [...root.querySelectorAll<HTMLButtonElement>("button.res-link")].find((b) =>
      b.textContent?.includes("MB"),
    )!;
    expect(chip).toBeDefined();
    for (let i = 0; i < 2; i++) {
      chip.click();
      await flush(fixture);
      expect(document.querySelectorAll("section[aria-label='t0']").length).toBe(1);
      chip.click();
      await flush(fixture);
      expect(document.querySelector("section[aria-label='t0']")).toBeNull();
    }
  });

  it("orders the sections like the nested rows of the card", async () => {
    const { root, fixture } = await setup([
      { memory_bytes: 10 * MB },
      { memory_bytes: 20 * MB },
      { memory_bytes: 30 * MB, started_by: "t0" },
    ]);
    button(root)!.click();
    await flush(fixture);
    const order = [...document.querySelectorAll("section[aria-label^=t]")].map((e) =>
      e.getAttribute("aria-label"),
    );
    expect(order).toEqual(["t0", "t2", "t1"]);
  });
});
