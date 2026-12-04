// The lanes of the space board from `spaces.board.lanes[]` (#1603, ADR 0028); no imports, so the
// settings can read them.

export type LaneSuggest = "pr_open" | "pr_draft" | "pr_merged";

/** A lane of `spaces.board.lanes[]`; the first one is the default lane. */
export interface BoardLane {
  id: string;
  name: string;
  color?: string;
  suggest?: LaneSuggest;
  /** The lane a started task goes to. */
  start?: boolean;
}

export const DEFAULT_BOARD_LANES: readonly BoardLane[] = [
  { id: "todo", name: "Todo" },
  { id: "in-progress", name: "In progress", start: true },
  { id: "in-review", name: "In review" },
  { id: "done", name: "Done" },
];

const SUGGESTS: readonly LaneSuggest[] = ["pr_open", "pr_draft", "pr_merged"];

/** The lanes as the backend resolved them; the defaults when there is none. */
export function parseBoardLanes(raw: unknown): BoardLane[] {
  const lanes: BoardLane[] = [];
  for (const entry of Array.isArray(raw) ? raw : []) {
    if (typeof entry !== "object" || entry === null) continue;
    const r = entry as Record<string, unknown>;
    if (typeof r["id"] !== "string" || typeof r["name"] !== "string") continue;
    const suggest = SUGGESTS.find((s) => s === r["suggest"]);
    lanes.push({
      id: r["id"],
      name: r["name"],
      ...(typeof r["color"] === "string" ? { color: r["color"] } : {}),
      ...(suggest ? { suggest } : {}),
      ...(r["start"] === true ? { start: true } : {}),
    });
  }
  return lanes.length > 0 ? lanes : DEFAULT_BOARD_LANES.map((l) => ({ ...l }));
}
