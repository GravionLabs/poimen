// @vitest-environment jsdom
import { Injector, signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import type { HxTreeNode } from "@gravionlabs/helix-ui";
import { beforeAll, describe, expect, it } from "vitest";
import { SpaceCard } from "../sidebar/space-card";
import { inlineSpaceCard } from "../sidebar/space-card.mock";
import type { SpaceData } from "../sidebar/space-nodes";
import { renderRow } from "../sidebar/spaces";
import { TabHead } from "../tab-head/tab-head";
import { inlineTabHead } from "../tab-head/tab-head.mock";
import { Icon, type IconName } from "../ui/icon/icon";
import { Attention } from "./attention";
import { type BoardLane, boardLanes } from "./agent-board";
import fixture from "./fixtures/view-consistency-snapshot.json";
import { withKindIcons } from "./editor-tabs";
import { JumpPalette } from "./jump-palette";
import { Machines } from "./machines";
import { paneKindIcon } from "./pane-kind";
import type { PaneRow, Snapshot, Terminal } from "./snapshot";
import { SpacesStore } from "./spaces-store";
import { UI_STORAGE, UiState } from "./ui-state";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

/** The icon id per kind of pane, written out: the one icon every view shows for it (#1707). */
const ICON: Record<string, IconName> = {
  claude: "agentClaude",
  copilot: "agentCopilot",
  codex: "agentCodex",
  shell: "terminal",
  program: "terminal",
};

/** The board lane of an agent pane per status; a shell has none (it is on no board). */
const LANE: Record<string, BoardLane> = {
  idle: "idle",
  working: "working",
  blocked: "needs",
  done: "done",
  error: "needs",
};

/** The kind of a fixture pane (`claude-idle` is `claude`), the status is the part after it. */
function kindOf(terminalId: string): string {
  return terminalId.split("-")[0];
}

function statusOf(terminalId: string): string {
  return terminalId.slice(terminalId.indexOf("-") + 1);
}

/** The markup of an icon without its title, so the label of a view does not count. */
function glyphOf(el: Element | null | undefined): string {
  expect(el).not.toBeNull();
  return el!.innerHTML.replace(/<title>[\s\S]*?<\/title>/, "");
}

function glyph(name: IconName): string {
  TestBed.resetTestingModule();
  const f = TestBed.createComponent(Icon);
  f.componentInstance.name = name;
  f.detectChanges();
  return glyphOf(f.nativeElement as HTMLElement);
}

/** The status token a view shows: the spinner while an agent works, else its dot's status class. */
function statusToken(el: Element, status: string): string {
  if (status === "working") return el.querySelector(".spinner") ? "working" : "";
  return el.querySelector(`.dot.status-${status}`) ? status : "";
}

const panes: Terminal[] = (fixture as Array<Partial<Terminal> & { terminal_id: string }>).map(
  (p) => ({ ...p, space_id: "s1", tab_id: "s1:t" }) as Terminal,
);

const snapshot: Snapshot = {
  spaces: [{ space_id: "s1", label: "api", number: 1, agent_status: "idle", cwd: "/src/api" }],
  tabs: [],
  terminals: panes,
};

function sidebarRow(pane: Terminal): HTMLElement {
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
  const row = {
    pane,
    name: pane.label,
    agent: pane.hook_agent ?? "",
    worktree: false,
  } as unknown as PaneRow;
  const lines = renderRow("agent", [[{ token: "state_icon" }, { token: "name" }]], row, {
    worktree: false,
  });
  const node: HxTreeNode<SpaceData> = {
    key: pane.terminal_id,
    label: pane.label ?? pane.terminal_id,
    data: { kind: "pane", row, lines },
    children: [],
  };
  const f = TestBed.createComponent(SpaceCard);
  f.componentInstance.node = {
    key: "workspace:s1",
    label: "api",
    children: [node],
    data: {
      kind: "workspace",
      status: "working",
      lines: [[{ kind: "name", text: "api" }]],
      workspace: { space_id: "s1", label: "api", number: 1, agent_status: "working" },
    },
  } as unknown as HxTreeNode<SpaceData>;
  f.detectChanges();
  return (f.nativeElement as HTMLElement).querySelector(
    `.row[data-nav="${pane.terminal_id}"]`,
  ) as HTMLElement;
}

function tabHead(pane: Terminal, icon: IconName): HTMLElement {
  TestBed.resetTestingModule();
  inlineTabHead();
  const f = TestBed.createComponent(TabHead);
  f.componentInstance.pane = pane;
  f.componentInstance.icon = icon;
  f.detectChanges();
  return f.nativeElement as HTMLElement;
}

// The palette, the board and the tab bar read the same snapshot once.
const lanes = boardLanes(snapshot);
const boardCards = new Map(
  Object.values(lanes)
    .flat()
    .map((c) => [c.paneId, c]),
);
const injector = Injector.create({
  providers: [
    {
      provide: SpacesStore,
      useValue: {
        all: signal(snapshot),
        snapshot: signal(snapshot),
        repos: signal(new Map()),
        pulls: signal(new Map()),
      },
    },
    { provide: UiState, useValue: { recentSpaces: signal({}) } },
    {
      provide: Attention,
      useValue: { unread: signal(new Set()), changedAt: signal(new Map()) },
    },
    { provide: Machines, useValue: { blockedReason: () => null } },
    JumpPalette,
  ],
});
const palette = injector.get(JumpPalette);
palette.open(null);

describe("one pane shows the same kind, icon and status in every view (#2137)", () => {
  it.each(panes.map((p) => [p.terminal_id, p] as const))(
    "%s: the sidebar, the tab head, the board and the palette agree",
    (id, pane) => {
      const kind = kindOf(id);
      const status = statusOf(id);
      const icon = ICON[kind];
      const markup = glyph(icon);

      // The shared function gives the literal icon.
      expect(paneKindIcon(pane)).toBe(icon);

      // Sidebar card: its kind icon and its status token.
      const row = sidebarRow(pane);
      expect(glyphOf(row.querySelector("app-icon.icon"))).toBe(markup);
      expect(statusToken(row, status)).toBe(status);

      // Tab head: the icon the tab bar gives it, and its status token.
      const tabs = new Map<number, { id: string; icon?: IconName }[]>([[0, [{ id }]]]);
      const tabIcon = withKindIcons(tabs, () => paneKindIcon(pane)).get(0)![0].icon;
      expect(tabIcon).toBe(icon);
      const head = tabHead(pane, tabIcon!);
      expect(
        glyphOf(head.querySelector("app-icon:not(.spinner):not(.remote):not(.kept):not(.lock)")),
      ).toBe(markup);
      expect(statusToken(head, status)).toBe(status);

      // Agent board: a shell is on no lane; an agent has the lane of its status and the same icon.
      const card = boardCards.get(id);
      if (kind === "shell" || kind === "program") {
        expect(card).toBeUndefined();
      } else {
        expect(card?.lane).toBe(LANE[status]);
        expect(card?.icon).toBe(icon);
      }

      // Jump palette: the entry of the pane has the same icon.
      palette.setQuery(pane.label ?? id);
      expect(palette.entries().find((e) => e.key === `pane:${id}`)?.icon).toBe(icon);
    },
  );
});
