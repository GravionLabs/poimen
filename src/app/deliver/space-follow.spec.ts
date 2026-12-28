// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { FlowFollow } from "../core/flow-follow";
import { Machines } from "../core/machines";
import type { Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { TokenTotalsService } from "../core/token-totals";
import { Subagents } from "../core/transcripts";
import { UiState } from "../core/ui-state";
import { Deliver } from "./deliver";
import { SpaceFollow } from "./space-follow";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

const agent = (terminal_id: string, session: string): Terminal => ({
  terminal_id,
  tab_id: "t",
  space_id: "s",
  agent_status: "working",
  hook_agent: "claude",
  agent_session: { value: session },
  cwd: `/repo/${terminal_id}`,
});

function setup() {
  const panes = signal<ReadonlyMap<string, Terminal>>(new Map());
  const snapshot = signal<{ terminals: Terminal[] }>({ terminals: [] });
  const paneStatus = signal<() => string>(() => "idle");
  const flowPane = signal<Terminal | undefined>(undefined);
  const panelOpen = signal(true);
  const setStatusOf = vi.fn();
  const follow = vi.fn();
  const stopDeliver = vi.fn();
  const start = vi.fn(() => stopDeliver);
  const watch = vi.fn();
  const subagents = vi.fn();
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: SpacesStore, useValue: { panes, snapshot, setStatusOf } },
      { provide: Deliver, useValue: { paneStatus, start, watch } },
      {
        provide: Machines,
        useValue: { blockedReason: (id: string) => (id.startsWith("m::") ? "offline" : null) },
      },
      { provide: TokenTotalsService, useValue: { follow } },
      { provide: UiState, useValue: { panelOpen } },
      { provide: FlowFollow, useValue: { pane: flowPane } },
      { provide: Subagents, useValue: { follow: subagents } },
    ],
  });
  const stop = TestBed.runInInjectionContext(() => TestBed.inject(SpaceFollow).start());
  TestBed.tick();
  const open = (...list: Terminal[]) => {
    panes.set(new Map(list.map((p) => [p.terminal_id, p])));
    snapshot.set({ terminals: list });
    TestBed.tick();
  };
  return {
    open,
    paneStatus,
    flowPane,
    panelOpen,
    setStatusOf,
    follow,
    start,
    stopDeliver,
    watch,
    subagents,
    stop,
  };
}

describe("SpaceFollow", () => {
  it("follows token totals, deliver loops and the subagents of the open spaces", () => {
    const t = setup();
    expect(t.start).toHaveBeenCalledTimes(1);
    t.open(agent("a", "s1"), agent("m::b", "s2"));
    // A machine that is not connected is not followed.
    expect(t.follow).toHaveBeenLastCalledWith(new Map([["a", "s1"]]));
    expect(t.watch).toHaveBeenLastCalledWith(["/repo/a", "/repo/m::b"]);
    const status = () => "working";
    t.paneStatus.set(status);
    t.flowPane.set(agent("a", "s1"));
    TestBed.tick();
    expect(t.setStatusOf).toHaveBeenLastCalledWith(status);
    expect(t.subagents).toHaveBeenLastCalledWith("a", "s1");
    t.panelOpen.set(false);
    TestBed.tick();
    expect(t.subagents).toHaveBeenLastCalledWith(null, null);
  });

  it("follows nothing after it is stopped", () => {
    const t = setup();
    t.stop();
    expect(t.stopDeliver).toHaveBeenCalledTimes(1);
    for (const fn of [t.setStatusOf, t.follow, t.watch, t.subagents]) fn.mockClear();
    t.open(agent("a", "s1"));
    t.paneStatus.set(() => "working");
    t.flowPane.set(agent("a", "s1"));
    TestBed.tick();
    for (const fn of [t.setStatusOf, t.follow, t.watch, t.subagents]) {
      expect(fn).not.toHaveBeenCalled();
    }
  });
});
