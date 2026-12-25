import type { Glance } from "./agent-glance";
import { openQuestion, type AgentQuestion } from "./agent-question";
import { agentName } from "./backend";
import { paneKindIcon, paneKindLabel } from "./pane-kind";
import { plainText } from "./plain-text";
import { verifyFailed, verifyPhrase } from "./verify-state";
import type { CloudRepo, CloudRun, CloudState } from "../deliver/cloud-runs";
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
 * connected). A terminal whose process ended is Idle, whatever its last status was (#1372). The Done lane holds a finished agent until the server's acknowledgement
 * (`terminal.mark_seen`), then it is Idle.
 */
export function laneOf(pane: Terminal): BoardLane | undefined {
  if (!pane.hook_agent?.trim()) return undefined;
  if (pane.ended) return "idle";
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
  /** Tells a card of a pane from a {@link CloudCard}. */
  cloud?: false;
  paneId: string;
  lane: BoardLane;
  /** The name of the pane. */
  name: string;
  /** The display name of the agent, e.g. `Claude Code`. */
  agent: string;
  /** The space, with its machine in front for a remote one. */
  space: string;
  /** The space without its machine. */
  spaceName: string;
  /** The latest notification of the agent, plain text. */
  message: string;
  /** A `done` with a warning (#1152). */
  warning: boolean;
  /** How the verify of a `done` agent stands, in words; `verifyFailed` when it did not pass. */
  verify?: string;
  verifyFailed?: boolean;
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
  /** The open question the card can answer; its text is `question`. */
  ask?: AgentQuestion;
  repository?: string;
  /** `local` or the name of the machine. */
  machine: string;
  branch?: string;
  /** The pane runs in a linked worktree. */
  worktree: boolean;
  pr?: BranchPull;
  /** Set when the server marked the agent silent (`agent_silent_since`); the card is stale. */
  silentSince?: number;
  /** The last report of the agent, from which the stale text counts (the mark comes `silentAfter` later). */
  reportedAt?: number;
}

/**
 * A gh-aw run on GitHub Actions (ADR 0038). It is no pane: it has no terminal and no seen state,
 * so it has a `key` of its own where a pane card has its `paneId`.
 */
export interface CloudCard {
  cloud: true;
  /** `cloud:<host>/<owner>/<repo>#<run-id>`. */
  key: string;
  lane: BoardLane;
  workflow: string;
  repository: string;
  /** `owner/name`, for the search. */
  fullName: string;
  /** The event that started the run, e.g. `schedule`. */
  trigger: string;
  actor: string;
  state: CloudState;
  machine: "local";
  url: string;
  enteredAt: number;
}

export type LaneCard = BoardCard | CloudCard;

/** How long a finished cloud run stays in Done. */
export const CLOUD_DONE_MS = 24 * 60 * 60_000;

/**
 * The lane of a cloud run: running is Working, failed is Needs you, any other finished run is Done
 * for 24 h after its end. A queued run and an older finished run have none.
 */
export function cloudLane(run: CloudRun, now: number): BoardLane | undefined {
  if (run.state === "running") return "working";
  if (run.state === "failure") return "needs";
  if (run.state === "queued") return undefined;
  return now - cloudEnteredAt(run) <= CLOUD_DONE_MS ? "done" : undefined;
}

/** When the run entered its lane (epoch ms): its start while running, else its end. */
export function cloudEnteredAt(run: CloudRun): number {
  const started = Date.parse(run.startedAt) || 0;
  return run.state === "running" ? started : started + (run.durationSecs ?? 0) * 1000;
}

/** The newest cloud runs per workflow the board considers; the Runs view keeps a longer history. */
export const BOARD_RUNS_PER_WORKFLOW = 10;

/**
 * The cards of the cloud runs. A repository is named like on the cards of its panes (the directory
 * of the clone, so one chip covers both); without a space at its root, by its name on GitHub. The
 * runs come newest first, and only the newest of each workflow reach the board.
 */
export function cloudCards(
  repos: readonly CloudRepo[],
  nodes: readonly SpaceNode[],
  now: number,
): CloudCard[] {
  return repos.flatMap((repo) => {
    const node = nodes.find((n) => n.workspace.cwd === repo.root);
    const repository =
      repositoryName(node?.repo?.common_dir) ?? repo.name.split("/").at(-1) ?? repo.name;
    const considered = new Map<string, number>();
    return repo.runs.flatMap((run): CloudCard[] => {
      const count = considered.get(run.workflow) ?? 0;
      if (count >= BOARD_RUNS_PER_WORKFLOW) return [];
      considered.set(run.workflow, count + 1);
      const lane = cloudLane(run, now);
      if (!lane) return [];
      return [
        {
          cloud: true,
          key: `cloud:${repo.key}#${run.id}`,
          lane,
          workflow: run.workflow,
          repository,
          fullName: repo.name,
          trigger: run.event,
          actor: run.actor,
          state: run.state,
          machine: "local",
          url: run.url,
          enteredAt: cloudEnteredAt(run),
        },
      ];
    });
  });
}

/** The lanes with the cloud cards among the pane cards, newest entry first. */
export function withCloudCards(
  lanes: Record<BoardLane, BoardCard[]>,
  cards: readonly CloudCard[],
): Record<BoardLane, LaneCard[]> {
  return Object.fromEntries(
    BOARD_LANES.map((l) => [
      l,
      [...lanes[l], ...cards.filter((c) => c.lane === l)].sort((a, b) => b.enteredAt - a.enteredAt),
    ]),
  ) as Record<BoardLane, LaneCard[]>;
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

/** The server marks silence only for a Working or Needs you agent; the board shows it there only. */
export function silentSinceOf(pane: Terminal, lane: BoardLane): number | undefined {
  return (lane === "working" || lane === "needs") && !pane.ended
    ? pane.agent_silent_since
    : undefined;
}

/**
 * "no update for 12 min" (from an hour on, in hours); empty for a card that is not stale.
 * The server sets `silentSince` when it detects the silence, `silentAfter` after the last
 * report, so the time counts from `reportedAt` (the mark when the report time is unknown).
 */
export function staleLabel(
  silentSince: number | undefined,
  reportedAt: number | undefined,
  now: number,
): string {
  if (silentSince === undefined) return "";
  const min = Math.max(1, Math.floor((now - (reportedAt ?? silentSince)) / 60_000));
  return min < 60 ? `no update for ${min} min` : `no update for ${Math.floor(min / 60)} h`;
}

/** The verify of a card: of a `done` agent only. */
function verifyMark(pane: Terminal): Pick<BoardCard, "verify" | "verifyFailed"> {
  const verify = pane.agent_status === "done" ? verifyPhrase(pane.verify) : undefined;
  return verify ? { verify, verifyFailed: verifyFailed(pane.verify) } : {};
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
    const ask = openQuestion(pane);
    const question = ask?.text ?? (pane.agent_status === "blocked" ? message : "");
    lanes[lane].push({
      paneId: pane.terminal_id,
      lane,
      name: pane.label?.trim() ? rowName(pane, tabs.get(pane.tab_id)) : space,
      agent: agentName(pane.hook_agent!.trim()),
      spaceName: space,
      space: pane.machine ? `${pane.machine}: ${space}` : space,
      message: question ? "" : message,
      icon: paneKindIcon(pane),
      kindLabel: paneKindLabel(pane, false),
      unseen: !agentSeen(pane) && pane.agent_status !== "working" && pane.agent_status !== "idle",
      session: flowSession(pane),
      prompt: oneLine(glance?.prompt),
      answer: oneLine(glance?.answer),
      ...(question ? { question } : {}),
      ...(ask ? { ask } : {}),
      repository: repositoryName(detail?.repo?.common_dir),
      machine: pane.machine ?? "local",
      branch: detail?.branch,
      worktree: detail?.worktree ?? false,
      pr: detail?.pr,
      ...(silentSinceOf(pane, lane) !== undefined
        ? {
            silentSince: silentSinceOf(pane, lane),
            ...(pane.agent_reported_at !== undefined ? { reportedAt: pane.agent_reported_at } : {}),
          }
        : {}),
      warning: pane.agent_status === "done" && pane.agent_tone === "warning",
      ...verifyMark(pane),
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

/** The search and the chips of the board (#1372). The chips persist per window, the query does not. */
export interface BoardFilter {
  query: string;
  spaces: readonly string[];
  repos: readonly string[];
  machines: readonly string[];
}

export const NO_FILTER: BoardFilter = { query: "", spaces: [], repos: [], machines: [] };

/** True when a card is hidden by something: a query or a chip. */
export function filtering(filter: BoardFilter): boolean {
  return (
    !!filter.query.trim() || !!(filter.spaces.length + filter.repos.length + filter.machines.length)
  );
}

/**
 * Whether `card` stays: every word of the query is found in the space, repository, agent, terminal
 * name, last prompt, last answer, last message, question or `#<pr>`, and the card is in one of the
 * chosen spaces, repositories and machines (a chip group that is empty does not filter).
 */
export function matchesFilter(card: LaneCard, filter: BoardFilter): boolean {
  // A cloud run is in no space, so a space chip hides it.
  if (filter.spaces.length && (card.cloud || !filter.spaces.includes(card.spaceName))) return false;
  if (filter.repos.length && !filter.repos.includes(card.repository ?? "")) return false;
  if (filter.machines.length && !filter.machines.includes(card.machine)) return false;
  const words = filter.query.toLowerCase().split(/\s+/).filter(Boolean);
  if (!words.length) return true;
  const hay = (
    card.cloud
      ? [card.fullName, card.repository, card.workflow, card.trigger, card.actor, card.state]
      : [
          card.spaceName,
          card.repository,
          card.agent,
          card.name,
          card.prompt,
          card.answer,
          card.message,
          card.question,
          card.pr ? `#${card.pr.number}` : "",
        ]
  )
    .join("\n")
    .toLowerCase();
  return words.every((w) => hay.includes(w));
}

/** The lanes with only the cards that pass `filter`. */
export function filterLanes<T extends LaneCard>(
  lanes: Record<BoardLane, T[]>,
  filter: BoardFilter,
): Record<BoardLane, T[]> {
  if (!filtering(filter)) return lanes;
  return Object.fromEntries(
    BOARD_LANES.map((l) => [l, lanes[l].filter((c) => matchesFilter(c, filter))]),
  ) as Record<BoardLane, T[]>;
}

/** The values a chip group offers: those of all cards plus the chosen ones, sorted. */
export function chipValues(
  lanes: Record<BoardLane, readonly LaneCard[]>,
  key: "spaceName" | "repository" | "machine",
  chosen: readonly string[],
): string[] {
  const values = new Set(chosen);
  for (const l of BOARD_LANES) {
    for (const card of lanes[l]) {
      const value = key === "spaceName" ? (card.cloud ? undefined : card.spaceName) : card[key];
      if (value) values.add(value);
    }
  }
  return [...values].sort((a, b) => a.localeCompare(b));
}
