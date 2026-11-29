// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import type { HxTreeNode } from "@gravionlabs/helix-ui";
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

function paneNode(id: string, kind: string, status: AgentStatus): HxTreeNode<SpaceData> {
  const row = {
    pane: { terminal_id: id, agent: kind, hook_agent: kind, agent_status: status },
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
  return (id: string) => el.querySelector(`.row[data-nav="${id}"]`)!;
}

describe("space card agent rows (#1432)", () => {
  it("shows the glyph of the agent with its name as tooltip and label", () => {
    const row = setup(paneNode("p1", "codex", "idle"), paneNode("p2", "claude", "idle"));
    const icon = row("p1").querySelector("app-icon.icon")!;
    expect(icon.getAttribute("aria-label")).toBe("Codex");
    expect(icon.getAttribute("title")).toBe("Codex");
    expect(icon.getAttribute("role")).toBe("img");
    expect(icon.querySelector("text")).toBeNull();
    const other = row("p2").querySelector("app-icon.icon")!;
    expect(other.getAttribute("aria-label")).toBe("Claude Code");
    expect(other.innerHTML).not.toBe(icon.innerHTML);
  });

  it("keeps the monogram of an unknown agent", () => {
    const row = setup(paneNode("p1", "aider", "idle"));
    expect(row("p1").querySelector("app-icon.icon text")?.textContent?.trim()).toBe("AI");
  });

  it("spins instead of the dot while the agent works", () => {
    const row = setup(paneNode("p1", "claude", "working"));
    expect(row("p1").querySelector("app-icon.spinner svg.spin")).not.toBeNull();
    expect(row("p1").querySelector(".dot")).toBeNull();
  });

  it.each(["idle", "blocked", "done", "error", "unknown"] as const)(
    "keeps the dot for %s",
    (status) => {
      const row = setup(paneNode("p1", "claude", status));
      expect(row("p1").querySelector(`.dot.status-${status}`)).not.toBeNull();
      expect(row("p1").querySelector(".spinner")).toBeNull();
    },
  );
});
