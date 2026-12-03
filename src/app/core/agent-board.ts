import { agentName } from "./backend";
import { plainText } from "./plain-text";
import { rowName, type Snapshot, type Terminal } from "./snapshot";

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
}

/** The cards of every lane, newest entry first; every lane is present. */
export function boardLanes(snapshot: Snapshot): Record<BoardLane, BoardCard[]> {
  const lanes: Record<BoardLane, BoardCard[]> = { needs: [], working: [], done: [], idle: [] };
  const spaces = new Map(snapshot.spaces.map((s) => [s.space_id, s.label]));
  const tabs = new Map(snapshot.tabs.map((t) => [t.tab_id, t.label]));
  for (const pane of snapshot.terminals) {
    const lane = laneOf(pane);
    if (!lane) continue;
    const space = spaces.get(pane.space_id) ?? pane.space_id;
    lanes[lane].push({
      paneId: pane.terminal_id,
      lane,
      name: rowName(pane, tabs.get(pane.tab_id)),
      agent: agentName(pane.hook_agent!.trim()),
      space: pane.machine ? `${pane.machine}: ${space}` : space,
      message: plainText(pane.agent_message),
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
