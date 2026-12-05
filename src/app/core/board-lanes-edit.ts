// Pure edits of the lanes of the space board (#1604, ADR 0028): each returns a new list.
import type { BoardLane, LaneSuggest } from "./board-lanes";

const ID_MAX = 32;

/** A lane id (`[a-z0-9-]`, 1 to 32 characters) from a name, not in `taken`. */
export function newLaneId(name: string, taken: readonly string[]): string {
  const base =
    name
      .toLowerCase()
      .replace(/[^a-z0-9]+/g, "-")
      .replace(/^-+|-+$/g, "")
      .slice(0, ID_MAX - 3)
      .replace(/-+$/, "") || "lane";
  if (!taken.includes(base)) return base;
  for (let n = 2; ; n++) {
    const id = `${base}-${n}`;
    if (!taken.includes(id)) return id;
  }
}

function patch(lanes: readonly BoardLane[], id: string, change: (l: BoardLane) => BoardLane) {
  return lanes.map((l) => (l.id === id ? change(l) : { ...l }));
}

/** Changes the name only; the id stays. */
export function renameLane(lanes: readonly BoardLane[], id: string, name: string): BoardLane[] {
  return patch(lanes, id, (l) => ({ ...l, name }));
}

/** Sets the color; `null` removes it. */
export function recolorLane(
  lanes: readonly BoardLane[],
  id: string,
  color: string | null,
): BoardLane[] {
  return patch(lanes, id, ({ color: _old, ...l }) => (color ? { ...l, color } : l));
}

/** Moves a lane by `delta` places; the lanes themselves are unchanged. */
export function moveLane(lanes: readonly BoardLane[], id: string, delta: number): BoardLane[] {
  const list = lanes.map((l) => ({ ...l }));
  const from = list.findIndex((l) => l.id === id);
  const to = from + delta;
  if (from < 0 || to < 0 || to >= list.length) return list;
  const [lane] = list.splice(from, 1);
  list.splice(to, 0, lane!);
  return list;
}

/** Flags `id` as the lane a started task goes to (one lane at a time), or clears the flag. */
export function setStartLane(lanes: readonly BoardLane[], id: string, on: boolean): BoardLane[] {
  return lanes.map(({ start: _s, ...l }) => (on && l.id === id ? { ...l, start: true } : l));
}

/** Sets the pull request hint of a lane; `null` removes it. */
export function suggestLane(
  lanes: readonly BoardLane[],
  id: string,
  suggest: LaneSuggest | null,
): BoardLane[] {
  return patch(lanes, id, ({ suggest: _old, ...l }) => (suggest ? { ...l, suggest } : l));
}

/** Appends a lane with a new id made from its name. */
export function addLane(lanes: readonly BoardLane[], name: string): BoardLane[] {
  const id = newLaneId(
    name,
    lanes.map((l) => l.id),
  );
  return [...lanes.map((l) => ({ ...l })), { id, name: name.trim() || id }];
}

/** Drops a lane; the last one cannot go. */
export function removeLane(lanes: readonly BoardLane[], id: string): BoardLane[] {
  const rest = lanes.filter((l) => l.id !== id).map((l) => ({ ...l }));
  return rest.length === 0 ? lanes.map((l) => ({ ...l })) : rest;
}
