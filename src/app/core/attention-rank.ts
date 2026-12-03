import { NO_AGENT_RANK, agentKind, type Terminal } from "./snapshot";

/** Rank for `sidebar.sort: attention`: blocked 0, done and unread 1, working 2, idle or read 3, none 4. */
export function attentionRank(terminal: Terminal, unread: ReadonlySet<string>): number {
  switch (terminal.agent_status) {
    case "blocked":
    case "error":
      return 0;
    case "done":
      return unread.has(terminal.terminal_id) ? 1 : 3;
    case "working":
      return 2;
    case "idle":
      return 3;
    default:
      return agentKind(terminal) ? 3 : NO_AGENT_RANK;
  }
}

/** The rank of each space: its most urgent terminal (`attentionRank`). */
export function spaceAttentionRanks(
  terminals: readonly Terminal[],
  unread: ReadonlySet<string>,
): Map<string, number> {
  const ranks = new Map<string, number>();
  for (const t of terminals) {
    const rank = attentionRank(t, unread);
    ranks.set(t.space_id, Math.min(ranks.get(t.space_id) ?? NO_AGENT_RANK, rank));
  }
  return ranks;
}
