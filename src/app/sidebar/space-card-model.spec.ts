// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { By } from "@angular/platform-browser";
import { HxTooltip, type HxTreeNode } from "@gravionlabs/helix-ui";
import { beforeAll, describe, expect, it } from "vitest";
import { Machines } from "../core/machines";
import type { AgentStatus, PaneRow } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { UI_STORAGE } from "../core/ui-state";
import { SpaceCard } from "./space-card";
import { inlineSpaceCard } from "./space-card.mock";
import type { SpaceData } from "./space-nodes";
import { renderRow } from "./spaces";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

function paneNode(
  id: string,
  kind: string,
  status: AgentStatus,
  model?: string,
): HxTreeNode<SpaceData> {
  const row = {
    pane: { terminal_id: id, agent: kind, hook_agent: kind, agent_status: status, model },
    name: id,
    agent: kind,
    worktree: false,
  } as unknown as PaneRow;
  const lines = renderRow("agent", [[{ token: "state_icon" }, { token: "name" }]], row, {
    worktree: false,
  });
  return { key: id, label: id, data: { kind: "pane", row, lines }, children: [] };
}

function setup(...children: HxTreeNode<SpaceData>[]) {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: Machines, useValue: { machines: signal([]) } },
      {
        provide: SpacesStore,
        useValue: { spaces: signal([]), remoteSpaces: () => [], pinnedSpaces: signal([]) },
      },
      { provide: UI_STORAGE, useValue: { getItem: () => null, setItem: () => undefined } },
    ],
  });
  inlineSpaceCard();
  const fixture = TestBed.createComponent(SpaceCard);
  fixture.componentInstance.node = {
    key: "workspace:s1",
    label: "api",
    children,
    data: {
      kind: "workspace",
      status: "working",
      lines: [[{ kind: "name", text: "api" }]],
      workspace: { space_id: "s1", label: "api", number: 1, agent_status: "working" },
    },
  } as unknown as HxTreeNode<SpaceData>;
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  const row = (id: string) => el.querySelector(`.row[data-nav="${id}"]`)!;
  rowTooltip = (id) => {
    const bars = fixture.debugElement.queryAll(By.directive(HxTooltip));
    const host = bars.find(
      (d) => row(id).contains(d.nativeElement) && d.nativeElement.localName === "app-model-bars",
    );
    return host?.injector.get(HxTooltip).text();
  };
  return row;
}

let rowTooltip: (id: string) => string | null | undefined;
const tooltipOf = (id: string) => rowTooltip(id);

describe("space card model tier (#1397)", () => {
  it("shows the bars of the tier with agent, model and tier as tooltip", () => {
    const row = setup(
      paneNode("p1", "claude", "idle", "claude-opus-5-5"),
      paneNode("p2", "claude", "idle", "claude-sonnet-5-5"),
      paneNode("p3", "claude", "idle", "claude-haiku-5-5"),
    );
    const filled = (id: string) =>
      row(id).querySelectorAll("app-model-bars rect[fill='currentColor']").length;
    expect([filled("p1"), filled("p2"), filled("p3")]).toEqual([3, 2, 1]);
    expect(tooltipOf("p1")).toBe("Claude Code · Opus 5.5 · large");
    expect(row("p1").querySelector("app-icon.icon")!.getAttribute("aria-label")).toBe(
      "Claude Code · Opus 5.5 · large",
    );
  });

  it("shows no bars without a model or with an unknown one", () => {
    const row = setup(paneNode("p1", "claude", "idle"), paneNode("p2", "codex", "idle", "gpt-5"));
    expect(row("p1").querySelector("app-model-bars")).toBeNull();
    expect(row("p2").querySelector("app-model-bars")).toBeNull();
  });
});
