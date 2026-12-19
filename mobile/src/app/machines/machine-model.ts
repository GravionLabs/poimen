import { MachineData } from "../bridge";

/** An agent status of the protocol (`docs/protocol.md`, Agent status). */
export type AgentStatus = "idle" | "working" | "blocked" | "done" | "error";

/** The dialog a blocked agent waits on, with the choices `agent.answer` accepts (`docs/protocol.md`,
 * Agent questions). A `permission` request needs the device's `allow_approvals`. */
export interface Question {
  id: string;
  kind: "question" | "permission";
  text: string;
  choices: readonly string[];
  asked_at: number;
}

/** The `agent` of a terminal, as far as the phone shows it. */
export interface Agent {
  status: AgentStatus;
  agent?: string;
  message?: string;
  message_at?: number;
  /** Only in `terminal.list`: `agent.status_changed` does not carry it. */
  question?: Question;
}

/** A terminal of `terminal.list`, as far as the phone shows it. */
export interface Terminal {
  id: string;
  space_id: string;
  name: string;
  status: "running" | "exited";
  agent?: Agent;
}

/** A space of `space.list`, as far as the phone shows it. */
export interface Space {
  id: string;
  name: string;
}

/** What the phone knows of one machine: the last lists, kept current by the status events. */
export interface Snapshot {
  /** `null` until the first `space.list` arrived. */
  spaces: readonly Space[] | null;
  /** `null` until the first `terminal.list` arrived. */
  terminals: readonly Terminal[] | null;
}

export const EMPTY: Snapshot = { spaces: null, terminals: null };

/** The snapshot after `data`: a list replaces the old one, a status event changes one agent. */
export function apply(snapshot: Snapshot, data: MachineData): Snapshot {
  if (data.kind === "answer") {
    const result = data.result as { spaces?: Space[]; terminals?: Terminal[] };
    if (data.method === "space.list") return { ...snapshot, spaces: result.spaces ?? [] };
    if (data.method === "terminal.list") return { ...snapshot, terminals: result.terminals ?? [] };
    return snapshot;
  }
  if (data.event !== "agent.status_changed" || snapshot.terminals === null) return snapshot;
  const changed = data.data as Omit<Agent, "status"> & {
    terminal_id: string;
    status: AgentStatus | "gone";
  };
  const terminals = snapshot.terminals.map((terminal) => {
    if (terminal.id !== changed.terminal_id) return terminal;
    // The event carries the whole agent but its question; `gone` means the agent ended.
    if (changed.status === "gone") return { ...terminal, agent: undefined };
    const { terminal_id: _, status, ...rest } = changed;
    // The server keeps the question while the agent stays blocked; the core asks the terminal list
    // again on every blocked status, which brings a new or closed question.
    const question = status === "blocked" ? terminal.agent?.question : undefined;
    return { ...terminal, agent: { ...rest, status, ...(question ? { question } : {}) } };
  });
  return { ...snapshot, terminals };
}

/** Where a terminal goes in a list: a blocked agent waits for the user and comes first, a failed
 * one next; everything else keeps the machine's order, so a list does not jump with every turn. */
export function rank(terminal: Terminal): number {
  if (terminal.agent?.status === "blocked") return 0;
  return terminal.agent?.status === "error" ? 1 : 2;
}

/** A space with its terminals, the most urgent first. */
export interface SpaceView {
  space: Space;
  terminals: readonly Terminal[];
  /** The rank of its first terminal. */
  rank: number;
}

/** The spaces of a machine with their terminals, ordered by `rank`. */
export function spaceViews(snapshot: Snapshot): readonly SpaceView[] {
  const terminals = snapshot.terminals ?? [];
  const views = (snapshot.spaces ?? []).map((space) => {
    const own = terminals
      .filter((t) => t.space_id === space.id)
      .map((terminal, index) => ({ terminal, index }))
      .sort((a, b) => rank(a.terminal) - rank(b.terminal) || a.index - b.index)
      .map((t) => t.terminal);
    return { space, terminals: own, rank: Math.min(2, ...own.map(rank)) };
  });
  return views
    .map((view, index) => ({ view, index }))
    .sort((a, b) => a.view.rank - b.view.rank || a.index - b.index)
    .map((v) => v.view);
}

/** When a machine was last seen, in words: relative up to a day, then the date. */
export function lastSeenLabel(lastSeen: number | null, now: number): string {
  if (lastSeen === null) return "Never reached";
  const minutes = Math.floor(Math.max(0, now - lastSeen) / 60_000);
  if (minutes < 1) return "Last seen just now";
  if (minutes < 60) return `Last seen ${minutes} min ago`;
  const hours = Math.floor(minutes / 60);
  if (hours < 24) return `Last seen ${hours} h ago`;
  return `Last seen ${new Date(lastSeen).toLocaleDateString()}`;
}
