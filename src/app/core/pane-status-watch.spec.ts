// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { AgentSeen } from "./agent-seen";
import { Attention, type StatusChange } from "./attention";
import { DockBadge } from "./dock-badge";
import { EditorTabs } from "./editor-tabs";
import { NotificationCenter } from "./notification-center";
import { PaneStatusWatch } from "./pane-status-watch";
import { Presence } from "./presence";
import type { Terminal } from "./snapshot";
import { SpacesStore } from "./spaces-store";
import { StatusAlerts } from "./status-alerts";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

const pane = (terminal_id: string, agent_status: Terminal["agent_status"]): Terminal => ({
  terminal_id,
  tab_id: "t",
  space_id: "s",
  agent_status,
});

function setup() {
  const panes = signal<ReadonlyMap<string, Terminal>>(new Map([["a", pane("a", "working")]]));
  const changes: StatusChange[] = [{ paneId: "a", status: "blocked" }];
  const observe = vi.fn((..._args: unknown[]) => changes);
  const seen = vi.fn();
  const record = vi.fn();
  const observeSilent = vi.fn();
  const report = vi.fn();
  const hooks = {
    observeRuns: vi.fn(),
    title: vi.fn((id: string) => `title ${id}`),
    open: vi.fn(),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: SpacesStore, useValue: { panes } },
      { provide: EditorTabs, useValue: { groups: signal([{ id: 1, activeId: "a" }]) } },
      { provide: Presence, useValue: { whenPresent: (ids: string[]) => new Set(ids) } },
      { provide: Attention, useValue: { observe } },
      { provide: AgentSeen, useValue: { observe: seen } },
      { provide: NotificationCenter, useValue: { record, observeSilent } },
      { provide: StatusAlerts, useValue: { report } },
      { provide: DockBadge, useValue: {} },
    ],
  });
  const stop = TestBed.runInInjectionContext(() => TestBed.inject(PaneStatusWatch).start(hooks));
  TestBed.tick();
  return { panes, changes, observe, seen, record, observeSilent, report, hooks, stop };
}

describe("PaneStatusWatch", () => {
  it("passes a change of the panes to marks, runs, notifications and alerts", () => {
    const t = setup();
    t.panes.set(new Map([["a", pane("a", "blocked")]]));
    TestBed.tick();
    const statuses = new Map([["a", "blocked"]]);
    expect(t.observe.mock.lastCall?.[0]).toEqual(statuses);
    expect(t.observe.mock.lastCall?.[1]).toEqual(new Set(["a"]));
    expect(t.hooks.observeRuns).toHaveBeenLastCalledWith(statuses);
    expect(t.seen).toHaveBeenLastCalledWith(t.panes(), new Set(["a"]));
    expect(t.record.mock.lastCall?.[0]).toBe(t.changes);
    expect(t.record.mock.lastCall?.[1]("a")).toBe("title a");
    expect(t.observeSilent.mock.lastCall?.[0]).toEqual(new Map([["a", undefined]]));
    expect(t.report.mock.lastCall?.[0]).toBe(t.changes);
    t.report.mock.lastCall?.[2]("a");
    expect(t.hooks.open).toHaveBeenCalledExactlyOnceWith("a");
  });

  it("observes nothing after it is stopped", () => {
    const t = setup();
    t.stop();
    t.observe.mockClear();
    t.panes.set(new Map());
    TestBed.tick();
    expect(t.observe).not.toHaveBeenCalled();
  });
});
