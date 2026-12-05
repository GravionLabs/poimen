// The model of the space board (#1603, ADR 0028): lanes from the user config, a card per space,
// and the placement of the cards in the lanes. Pure: the service and the view hold the state.
import type { BranchPull } from "./branch-pull";
import type { AgentStatus, Space, SpaceNode } from "./snapshot";
import { prState, type PrState } from "../sidebar/pr-chip";
import { repositoryName } from "./agent-board";
import type { BoardLane, LaneSuggest } from "./board-lanes";

/** A space with the board fields of the server (#1374, ADR 0028): both absent until placed. */
type PlacedSpace = Space & { status?: string; status_order?: number };

export interface CardAgent {
  /** The pane id, qualified like the snapshot's. */
  paneId: string;
  name: string;
  /** The agent status from the hooks: a different thing than the status of the space. */
  status: AgentStatus;
}

export interface SpaceCard {
  /** `(machine, space_id)`: the only key of selection, drag and focus. */
  key: string;
  /** The space id as the backend commands take it (qualified for a machine). */
  spaceId: string;
  machine?: string;
  name: string;
  repository?: string;
  branch?: string;
  /** The status the server stored; absent for a space that was never placed. */
  status?: string;
  order?: number;
  agents: CardAgent[];
  pr?: BranchPull;
}

/** The key of a card: the machine and the bare id of the space on it. */
export function cardKey(machine: string | undefined, bareId: string): string {
  return `${machine ?? ""}\u0000${bareId}`;
}

/** The cards of the spaces of this Mac and of the machines. */
export function spaceCards(nodes: readonly SpaceNode[]): SpaceCard[] {
  return nodes.map((node) => {
    const space: PlacedSpace = node.workspace;
    const machine = space.machine;
    const bare = machine ? space.space_id.slice(machine.length + 2) : space.space_id;
    const pr = node.rows.find((r) => r.pr)?.pr;
    const branch = node.repo?.branch ?? undefined;
    const repository = repositoryName(node.repo?.common_dir);
    return {
      key: cardKey(machine, bare),
      spaceId: space.space_id,
      ...(machine ? { machine } : {}),
      name: space.label,
      ...(repository ? { repository } : {}),
      ...(branch ? { branch } : {}),
      ...(space.status ? { status: space.status } : {}),
      ...(space.status_order !== undefined ? { order: space.status_order } : {}),
      agents: node.rows
        .filter((r) => r.pane.hook_agent)
        .map((r) => ({ paneId: r.pane.terminal_id, name: r.name, status: r.pane.agent_status })),
      ...(pr ? { pr } : {}),
    };
  });
}

/** A write in flight: the card shows in `status`, before the card `before` (the end without). */
export interface BoardOverride {
  status: string;
  before?: string;
}

export interface BoardPlacement {
  lanes: readonly BoardLane[];
  /** Machines whose server does not know `space.set_status`: their cards stay in the first lane. */
  readOnly: ReadonlySet<string>;
  overrides: ReadonlyMap<string, BoardOverride>;
  /** Machine names in the order of the sidebar's machines. */
  machines: readonly string[];
}

/** The lane a card shows in: an unknown id, no status, or a read-only machine give the first lane. */
export function laneOf(card: SpaceCard, p: BoardPlacement): string {
  const first = p.lanes[0]!.id;
  if (card.machine && p.readOnly.has(card.machine)) return first;
  const status = p.overrides.get(card.key)?.status ?? card.status;
  return p.lanes.some((l) => l.id === status) ? status! : first;
}

/** Local spaces first, then each machine's spaces, each group by rank; a write in flight applied. */
export function orderedCards(cards: readonly SpaceCard[], p: BoardPlacement): SpaceCard[] {
  const groupOf = (c: SpaceCard) => (c.machine ? 1 + p.machines.indexOf(c.machine) : 0);
  const byRank = (a: SpaceCard, b: SpaceCard) =>
    groupOf(a) - groupOf(b) || (a.order ?? Infinity) - (b.order ?? Infinity);
  const list = [...cards].sort(byRank);
  for (const [key, override] of p.overrides) {
    const from = list.findIndex((c) => c.key === key);
    if (from < 0) continue;
    const [card] = list.splice(from, 1);
    const before = override.before ? list.findIndex((c) => c.key === override.before) : -1;
    if (before >= 0) {
      list.splice(before, 0, card!);
      continue;
    }
    let end = list.length;
    while (end > 0 && groupOf(list[end - 1]!) > groupOf(card!)) end--;
    list.splice(end, 0, card!);
  }
  return list;
}

/** Whether the filter text is in a card's name, repository, branch, machine or agents. */
export function cardMatches(card: SpaceCard, query: string): boolean {
  const q = query.trim().toLowerCase();
  if (!q) return true;
  const hay = [
    card.name,
    card.repository,
    card.branch,
    card.machine,
    ...card.agents.map((a) => a.name),
  ];
  return hay.some((h) => h?.toLowerCase().includes(q));
}

/**
 * The cards of every lane. The filter hides cards, never lanes; the card that is dragged
 * (`held`) stays shown until the drag ends, so a drop never makes it vanish.
 */
export function laneCards(
  cards: readonly SpaceCard[],
  p: BoardPlacement,
  query = "",
  held: string | null = null,
): Map<string, SpaceCard[]> {
  const out = new Map(p.lanes.map((l) => [l.id, [] as SpaceCard[]]));
  for (const card of orderedCards(cards, p)) {
    if (card.key !== held && !cardMatches(card, query)) continue;
    out.get(laneOf(card, p))!.push(card);
  }
  return out;
}

/** The card of the same server that a drop before position `index` ranks before; none: the end. */
export function beforeOf(
  inLane: readonly SpaceCard[],
  index: number,
  moved: SpaceCard,
): SpaceCard | undefined {
  return inLane.slice(index).find((c) => c.machine === moved.machine && c.key !== moved.key);
}

const SUGGEST_STATE: Record<LaneSuggest, PrState> = {
  pr_open: "open",
  pr_draft: "draft",
  pr_merged: "merged",
};

/** The lane whose hint matches the pull request of the card, when the card is in another lane. */
export function suggestedLane(card: SpaceCard, current: string, lanes: readonly BoardLane[]) {
  if (!card.pr) return undefined;
  const state = prState(card.pr);
  return lanes.find((l) => l.suggest && SUGGEST_STATE[l.suggest] === state && l.id !== current);
}
