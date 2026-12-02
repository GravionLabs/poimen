import { signal } from "@angular/core";
import type { HxTreeNode } from "@gravionlabs/helix-ui";
import type { Fixture } from "../../fixtures/fixture";
import { Machines } from "../core/machines";
import type { BranchPull } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { UI_STORAGE } from "../core/ui-state";
import { prChip, prText, prTooltip } from "./pr-chip";
import type { SpaceData } from "./space-nodes";
import { SpaceCard } from "./space-card";
import { issueChip, issueText, issueTooltip } from "./issue-chip";
import type { Segment } from "./spaces";

const seg = (over: Partial<Segment> & Pick<Segment, "kind" | "text">): Segment => ({
  status: "idle",
  bold: false,
  dim: false,
  sep: false,
  ...over,
});

function node(
  label: string,
  status: "idle" | "blocked" | "working" | "done",
  branch: string,
): HxTreeNode<SpaceData> {
  return {
    key: `workspace:${label}`,
    label,
    expanded: true,
    children: [],
    data: {
      kind: "workspace",
      status,
      member: false,
      lines: [
        [
          seg({ kind: "dot", text: "●", status }),
          seg({ kind: "name", text: label, bold: true }),
          seg({ kind: "state", text: status, status }),
        ],
        [
          seg({ kind: "text", text: branch, token: "branch" }),
          seg({ kind: "text", text: "~/src/poimen", token: "dir", tip: "~/src/poimen" }),
        ],
      ],
      workspace: { space_id: label, label, number: 1, agent_status: status },
    },
  } as unknown as HxTreeNode<SpaceData>;
}

/** A card with one pull request chip per state and check result. */
function pullNode(): HxTreeNode<SpaceData> {
  const base = node("api", "idle", "feat/1431-chips");
  const pulls: Partial<BranchPull>[] = [
    { number: 11, checks: { state: "passing", passed: 1, failed: 0, pending: 0 } },
    { number: 12, checks: { state: "failing", passed: 0, failed: 1, pending: 0 } },
    { number: 13, isDraft: true, checks: { state: "pending", passed: 0, failed: 0, pending: 1 } },
    { number: 14, state: "merged" },
    { number: 15, state: "closed" },
  ];
  base.data!.lines[1].push(
    ...pulls.map((over) => {
      const pr: BranchPull = {
        number: 0,
        title: "Add the thing",
        url: `https://github.com/o/r/pull/${over.number}`,
        state: "open",
        isDraft: false,
        checks: { state: "none", passed: 0, failed: 0, pending: 0 },
        ...over,
      };
      return seg({
        kind: "text",
        text: prText(pr),
        token: "pr",
        url: pr.url,
        tip: prTooltip(pr),
        pull: prChip(pr),
      });
    }),
  );
  return base;
}

/** A card with a pane row per known agent, one working, and one unknown agent (#1432). */
function agentsNode(): HxTreeNode<SpaceData> {
  const base = node("api", "working", "feat/1432-agent-glyphs");
  const agents = [
    ["claude", "working"],
    ["copilot", "blocked"],
    ["opencode", "done"],
    ["codex", "idle"],
    ["aider", "idle"],
  ] as const;
  base.children = agents.map(([kind, status]) => ({
    key: kind,
    label: kind,
    data: {
      kind: "pane",
      row: {
        pane: { terminal_id: kind, agent: kind, hook_agent: kind, agent_status: status },
        name: kind,
        worktree: false,
      },
      lines: [
        [
          seg({ kind: "dot", text: "", status }),
          seg({ kind: "name", text: kind }),
          seg({ kind: "state", text: status, status }),
        ],
      ],
    },
  })) as unknown as HxTreeNode<SpaceData>[];
  return base;
}

/** A card with a lead and two workers: a worker shows one line, its details are in the tooltip (#1575). */
function workersNode(): HxTreeNode<SpaceData> {
  const base = node("api", "working", "feat/1575-worker-row");
  const panes = [
    ["lead", "lead 1", "working", undefined],
    ["w1", "#23 review 1", "working", "lead"],
    ["w2", "#24 fix 1", "done", "lead"],
  ] as const;
  base.children = panes.map(([id, name, status, startedBy]) => ({
    key: id,
    label: name,
    data: {
      kind: "pane",
      row: {
        pane: {
          terminal_id: id,
          agent: "claude",
          hook_agent: "claude",
          agent_status: status,
          started_by: startedBy,
        },
        name,
        worktree: false,
      },
      lines: [
        [
          seg({ kind: "dot", text: "", status }),
          seg({ kind: "name", text: name }),
          seg({ kind: "state", text: status, status }),
        ],
        ...(startedBy
          ? []
          : [[seg({ kind: "text", text: "feat/1575-worker-row", token: "branch" })]]),
      ],
    },
  })) as unknown as HxTreeNode<SpaceData>[];
  return base;
}

/** A card of a space with a linked issue. */
function issueNode(): HxTreeNode<SpaceData> {
  const base = node("#1478 Linked issue", "idle", "feat/1478-space-linked-issue");
  const issue = { number: 1478, url: "https://github.com/o/r/issues/1478" };
  base.data!.lines[1].push(
    seg({
      kind: "text",
      text: issueText(issue),
      token: "issue",
      url: issue.url,
      tip: issueTooltip(issue),
      issue: issueChip(issue),
    }),
  );
  return base;
}

/** The services of the card, without a backend: no machines, no other spaces, nothing stored. */
const PROVIDERS = [
  { provide: Machines, useValue: { machines: signal([]) } },
  {
    provide: SpacesStore,
    useValue: { spaces: signal([]), remoteSpaces: () => [], pinnedSpaces: signal([]) },
  },
  { provide: UI_STORAGE, useValue: { getItem: () => null, setItem: () => undefined } },
];

const VIEWPORT = { width: 360, height: 160 };

export const SPACE_CARD_FIXTURES: Fixture[] = [
  {
    id: "space-card/idle",
    title: "Space card, idle agent",
    component: SpaceCard,
    inputs: { node: node("poimen", "idle", "main"), headerOnly: true },
    providers: PROVIDERS,
    viewport: VIEWPORT,
  },
  {
    id: "space-card/blocked",
    title: "Space card, agent waiting for the user",
    component: SpaceCard,
    inputs: { node: node("api", "blocked", "feat/1020-fixtures"), headerOnly: true },
    providers: PROVIDERS,
    viewport: VIEWPORT,
  },
  {
    id: "space-card/details",
    title: "Space card with branch and directory",
    component: SpaceCard,
    inputs: { node: node("api", "idle", "feat/1430-app-icon-state-icons") },
    providers: PROVIDERS,
    viewport: VIEWPORT,
  },
  {
    id: "space-card/agents",
    title: "Space card with agent pane rows",
    component: SpaceCard,
    inputs: { node: agentsNode() },
    providers: PROVIDERS,
    viewport: { width: 360, height: 320 },
  },
  {
    id: "space-card/workers",
    title: "Space card with a lead and worker rows of one line",
    component: SpaceCard,
    inputs: { node: workersNode() },
    providers: PROVIDERS,
    viewport: { width: 360, height: 240 },
  },
  {
    id: "space-card/linked-issue",
    title: "Space card with a linked issue chip",
    component: SpaceCard,
    inputs: { node: issueNode() },
    providers: PROVIDERS,
    viewport: VIEWPORT,
  },
  {
    id: "space-card/pull-requests",
    title: "Space card with pull request chips",
    component: SpaceCard,
    inputs: { node: pullNode() },
    providers: PROVIDERS,
    viewport: VIEWPORT,
  },
];
