// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import type { HxTreeNode } from "@gravionlabs/helix-ui";
import { beforeAll, describe, expect, it } from "vitest";
import { ClaudeLimits } from "../core/claude-limits";
import { Machines } from "../core/machines";
import type { SpaceNode, Terminal } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { UI_STORAGE } from "../core/ui-state";
import { SpaceCard } from "./space-card";
import { inlineSpaceCard } from "./space-card.mock";
import type { SpaceData } from "./space-nodes";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

const workspace = { space_id: "s1", label: "api", number: 1, agent_status: "working" as const };
const terminal = (id: string, paused?: Terminal["paused"]) =>
  ({ pane: { terminal_id: id, agent_status: "working", paused }, name: id }) as never;

function card(rows: SpaceNode["rows"]) {
  const spaces = signal<SpaceNode[]>([{ workspace, rows }]);
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: ClaudeLimits, useValue: { pausedText: () => "paused (Claude 5h 92 %)" } },
      { provide: Machines, useValue: { machines: signal([]) } },
      {
        provide: SpacesStore,
        useValue: { spaces, remoteSpaces: () => [], pinnedSpaces: signal([]) },
      },
      { provide: UI_STORAGE, useValue: { getItem: () => null, setItem: () => undefined } },
    ],
  });
  inlineSpaceCard();
  const fixture = TestBed.createComponent(SpaceCard);
  fixture.componentInstance.node = {
    key: "workspace:s1",
    label: "api",
    children: [],
    data: { kind: "workspace", status: "working", lines: [[]], workspace },
  } as unknown as HxTreeNode<SpaceData>;
  fixture.detectChanges();
  const mark = () =>
    (fixture.nativeElement as HTMLElement).querySelector(".head .space-paused app-icon");
  return { fixture, spaces, mark };
}

describe("space card of a paused agent (#1512)", () => {
  it("marks the space with a paused agent until the mark goes", () => {
    const { fixture, spaces, mark } = card([
      terminal("t1"),
      terminal("t2", { window: "five_hour" }),
    ]);
    expect(mark()!.getAttribute("aria-label")).toBe("paused (Claude 5h 92 %)");
    spaces.set([{ workspace, rows: [terminal("t1"), terminal("t2")] }]);
    fixture.detectChanges();
    expect(mark()).toBeNull();
  });

  it("marks nothing without one", () => {
    expect(card([terminal("t1")]).mark()).toBeNull();
  });
});
