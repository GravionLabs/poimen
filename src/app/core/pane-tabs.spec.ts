// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { EditorTabs } from "./editor-tabs";
import { PaneTabs } from "./pane-tabs";
import type { Snapshot, Terminal } from "./snapshot";
import { SpacesStore } from "./spaces-store";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

const pane = (terminal_id: string, tab_id: string): Terminal => ({
  terminal_id,
  tab_id,
  space_id: "s",
  agent_status: "idle",
});

function setup() {
  const a = pane("a", "t1");
  const b = pane("b", "t2");
  const tab = (tab_id: string, number: number, terminal_id: string) => ({
    tab_id,
    space_id: "s",
    label: tab_id,
    number,
    agent_status: "idle" as const,
    root: { kind: "terminal" as const, terminal_id },
  });
  const snapshot: Snapshot = {
    spaces: [{ space_id: "s", label: "api", number: 1, agent_status: "idle" }],
    tabs: [
      tab("t1", 1, "a"),
      { ...tab("t2", 2, "b"), place: { of: "t1", direction: "right", ratio: 0.5 } },
    ],
    terminals: [a, b],
  };
  const panes = signal<ReadonlyMap<string, Terminal>>(
    new Map([
      ["a", a],
      ["b", b],
    ]),
  );
  const order: string[] = [];
  const open = vi.fn((id: string) => void order.push(`open ${id}`));
  const openAt = vi.fn((id: string) => void order.push(`openAt ${id}`));
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: SpacesStore, useValue: { panes, all: () => snapshot } },
      { provide: EditorTabs, useValue: { open, openAt, groupOf: () => undefined } },
    ],
  });
  return { tabs: TestBed.inject(PaneTabs), panes, order };
}

describe("PaneTabs", () => {
  it("opens the pane a placement is relative to first", () => {
    const t = setup();
    t.tabs.openById("b");
    expect(t.order).toEqual(["openAt a", "openAt b"]);
  });

  it("keeps the last state of an opened pane and ignores an unknown one", () => {
    const t = setup();
    t.tabs.openById("gone");
    expect(t.order).toEqual([]);
    t.tabs.openById("a");
    t.panes.set(new Map());
    expect(t.tabs.pane("a")?.tab_id).toBe("t1");
    expect(t.tabs.title("gone")).toBe("gone");
  });
});
