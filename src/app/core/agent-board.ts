import type { Glance } from "./agent-glance";
import { agentName } from "./backend";
import { paneKindIcon, paneKindLabel } from "./pane-kind";
import { plainText } from "./plain-text";
import {
  flowSession,
  rowName,
  type BranchPull,
  type RepoInfo,
  type SpaceNode,
  type Snapshot,
  type Terminal,
} from "./snapshot";
import type { IconName } from "../ui/icon/icon";

/** The lanes of the agent board (#1369), in the order they are shown. */
export const BOARD_LANES = ["needs", "working", "done", "idle"] as const;
export type BoardLane = (typeof BOARD_LANES)[number];

/** The title and the hint of an empty lane. */
export const LANE_TEXT: Readonly<Record<BoardLane, { title: string; empty: string }>> = {
  needs: { title: "Needs you", empty: "No agent waits for you." },
  working: { title: "Working", empty: "No agent is working." },
  done: { title: "Done", empty: "Finished agents you have not looked at show up here." },
  idle: { title: "Idle", empty: "Agents you have seen or that wait for a prompt." },
};

/** An agent that was acknowledged: `seen_at` of the server is after the last status change. */
export function agentSeen(pane: Pick<Terminal, "agent_seen_at" | "agent_status_since">): boolean {
  return pane.agent_seen_at !== undefined && pane.agent_seen_at > (pane.agent_status_since ?? 0);
}

/**
 * The lane of a pane, from the status snapshot of the server only (events just invalidate it);
 * undefined for a shell and for an agent whose status is not known (a machine that is not
 * connected). The Done lane holds a finished agent until the server's acknowledgement
 * (`terminal.mark_seen`), then it is Idle.
 */
export function laneOf(pane: Terminal): BoardLane | undefined {
  if (!pane.hook_agent?.trim()) return undefined;
  switch (pane.agent_status) {
    case "blocked":
    case "error":
      return "needs";
    case "working":
      return "working";
    case "done":
      return agentSeen(pane) ? "idle" : "done";
    case "idle":
      return "idle";
    default:
      return undefined;
  }
}

/** When the pane entered its lane (epoch ms): the acknowledgement for a seen `done`, else the status change. */
export function enteredAt(pane: Terminal): number {
  if (pane.agent_status === "done" && agentSeen(pane)) return pane.agent_seen_at ?? 0;
  return pane.agent_status_since ?? pane.agent_reported_at ?? 0;
}

/** One card of the board. */
export interface BoardCard {
  paneId: string;
  lane: BoardLane;
  /** The name of the pane. */
  name: string;
  /** The display name of the agent, e.g. `Claude Code`. */
  agent: string;
  /** The space, with its machine in front for a remote one. */
  space: string;
  /** The latest notification of the agent, plain text. */
  message: string;
  /** A `done` with a warning (#1152). */
  warning: boolean;
  enteredAt: number;
  /** The icon of the agent kind, as on the pane tabs (#1215), and its name. */
  icon: IconName;
  kindLabel: string;
  /** The agent changed its status and nobody looked yet: the name is bold. */
  unseen: boolean;
  /** The session whose transcript is read; `null` for an agent poimen does not read. */
  session: string | null;
  /** The last prompt and the last answer from the transcript, one line of text each. */
  prompt?: string;
  answer?: string;
  /** The text an agent waits on (blocked), in a box of its own. */
  question?: string;
  repository?: string;
  /** `local` or the name of the machine. */
  machine: string;
  branch?: string;
  /** The pane runs in a linked worktree. */
  worktree: boolean;
  pr?: BranchPull;
}

/** What the card shows of a pane besides its snapshot: the repository and the pull request. */
export interface CardDetail {
  branch?: string;
  worktree: boolean;
  pr?: BranchPull;
  repo?: RepoInfo;
}

/** The details of every pane row of the spaces, by terminal id. */
export function cardDetails(nodes: readonly SpaceNode[]): Map<string, CardDetail> {
  const out = new Map<string, CardDetail>();
  for (const node of nodes) {
    for (const row of node.rows) {
      out.set(row.pane.terminal_id, {
        ...(row.branch ? { branch: row.branch } : {}),
        worktree: row.worktree,
        ...(row.pr ? { pr: row.pr } : {}),
        ...(node.repo ? { repo: node.repo } : {}),
      });
    }
  }
  return out;
}

/** The repository name: the directory that holds the git common dir (`/src/poimen/.git` is `poimen`). */
export function repositoryName(commonDir: string | undefined): string | undefined {
  const parts = (commonDir ?? "").split(/[\\/]+/).filter(Boolean);
  if (parts.at(-1) === ".git") parts.pop();
  const name = parts.at(-1);
  return name ? name.replace(/\.git$/, "") : undefined;
}

/** One line of transcript text: whitespace collapsed, nothing invisible. */
function oneLine(text: string | undefined): string | undefined {
  return plainText(text?.replace(/\s+/g, " ")) || undefined;
}

/** The cards of every lane, newest entry first; every lane is present. */
export function boardLanes(
  snapshot: Snapshot,
  details: ReadonlyMap<string, CardDetail> = new Map(),
  glances: ReadonlyMap<string, Glance> = new Map(),
): Record<BoardLane, BoardCard[]> {
  const lanes: Record<BoardLane, BoardCard[]> = { needs: [], working: [], done: [], idle: [] };
  const spaces = new Map(snapshot.spaces.map((s) => [s.space_id, s.label]));
  const tabs = new Map(snapshot.tabs.map((t) => [t.tab_id, t.label]));
  for (const pane of snapshot.terminals) {
    const lane = laneOf(pane);
    if (!lane) continue;
    const space = spaces.get(pane.space_id) ?? pane.space_id;
    const detail = details.get(pane.terminal_id);
    const glance = glances.get(pane.terminal_id);
    const message = plainText(pane.agent_message);
    const asking = pane.agent_status === "blocked" && message !== "";
    lanes[lane].push({
      paneId: pane.terminal_id,
      lane,
      name: pane.label?.trim() ? rowName(pane, tabs.get(pane.tab_id)) : space,
      agent: agentName(pane.hook_agent!.trim()),
      space: pane.machine ? `${pane.machine}: ${space}` : space,
      message: asking ? "" : message,
      icon: paneKindIcon(pane),
      kindLabel: paneKindLabel(pane, false),
      unseen: !agentSeen(pane) && pane.agent_status !== "working" && pane.agent_status !== "idle",
      session: flowSession(pane),
      prompt: oneLine(glance?.prompt),
      answer: oneLine(glance?.answer),
      ...(asking ? { question: message } : {}),
      repository: repositoryName(detail?.repo?.common_dir),
      machine: pane.machine ?? "local",
      branch: detail?.branch,
      worktree: detail?.worktree ?? false,
      pr: detail?.pr,
      warning: pane.agent_status === "done" && pane.agent_tone === "warning",
      enteredAt: enteredAt(pane),
    });
  }
  for (const cards of Object.values(lanes)) cards.sort((a, b) => b.enteredAt - a.enteredAt);
  return lanes;
}

/** The count of each lane, for the tooltip of the activity bar entry. */
export function laneCounts(lanes: Record<BoardLane, readonly unknown[]>): string {
  return BOARD_LANES.map((l) => `${lanes[l].length} ${LANE_TEXT[l].title.toLowerCase()}`).join(
    " · ",
  );
}
