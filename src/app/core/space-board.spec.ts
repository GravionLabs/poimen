import { describe, expect, it } from "vitest";
import {
  beforeOf,
  laneCards,
  laneOf,
  spaceCards,
  suggestedLane,
  type BoardPlacement,
  type SpaceCard,
} from "./space-board";
import { DEFAULT_BOARD_LANES, parseBoardLanes } from "./board-lanes";
import { boardNode } from "./space-board.fixtures";
import type { BranchPull } from "./branch-pull";

const placement = (extra: Partial<BoardPlacement> = {}): BoardPlacement => ({
  lanes: DEFAULT_BOARD_LANES,
  readOnly: new Set(),
  overrides: new Map(),
  machines: ["box", "nas"],
  ...extra,
});

const cards = (...nodes: ReturnType<typeof boardNode>[]) => spaceCards(nodes);
const names = (lane: SpaceCard[] | undefined) => lane?.map((c) => c.name);

describe("parseBoardLanes", () => {
  it("falls back to the default lanes without a usable list", () => {
    expect(parseBoardLanes(undefined).map((l) => l.id)).toEqual([
      "todo",
      "in-progress",
      "in-review",
      "done",
    ]);
    expect(parseBoardLanes([{ id: 3 }, null])).toEqual(DEFAULT_BOARD_LANES);
  });

  it("reads name, color, start and a known suggest hint", () => {
    const lanes = parseBoardLanes([
      { id: "a", name: "A", color: "#123456", start: true },
      { id: "b", name: "B", suggest: "pr_merged" },
      { id: "c", name: "C", suggest: "nope" },
    ]);
    expect(lanes[0]).toEqual({ id: "a", name: "A", color: "#123456", start: true });
    expect(lanes[1]!.suggest).toBe("pr_merged");
    expect(lanes[2]!.suggest).toBeUndefined();
  });
});

describe("the lanes of the cards", () => {
  it("shows a space without status or with an unknown lane id in the first lane", () => {
    const [none, unknown, placed] = cards(
      boardNode("a"),
      boardNode("b", { status: "gone" }),
      boardNode("c", { status: "done" }),
    );
    const p = placement();
    expect([laneOf(none!, p), laneOf(unknown!, p), laneOf(placed!, p)]).toEqual([
      "todo",
      "todo",
      "done",
    ]);
  });

  it("lists local spaces first, then each machine's by the sidebar order, each by rank", () => {
    const all = cards(
      boardNode("n1", { machine: "nas", status: "todo", status_order: 1 }),
      boardNode("b2", { machine: "box", status: "todo", status_order: 2 }),
      boardNode("b1", { machine: "box", status: "todo", status_order: 1 }),
      boardNode("l2", { status: "todo", status_order: 9 }),
      boardNode("l1", { status: "todo", status_order: 3 }),
    );
    expect(names(laneCards(all, placement()).get("todo"))).toEqual(["l1", "l2", "b1", "b2", "n1"]);
  });

  it("keys a card by machine and bare id, so two machines' equal ids do not collide", () => {
    const [a, b, local] = cards(
      boardNode("s1", { machine: "box" }),
      boardNode("s1", { machine: "nas" }),
      boardNode("s1"),
    );
    expect(new Set([a!.key, b!.key, local!.key]).size).toBe(3);
  });

  it("puts the cards of a read-only machine in the first lane", () => {
    const all = cards(boardNode("x", { machine: "box", status: "done" }));
    const lanes = laneCards(all, placement({ readOnly: new Set(["box"]) }));
    expect(names(lanes.get("todo"))).toEqual(["x"]);
    expect(names(lanes.get("done"))).toEqual([]);
  });

  it("applies a write in flight: the card shows in the new lane before the given neighbor", () => {
    const all = cards(
      boardNode("a", { status: "todo", status_order: 1 }),
      boardNode("b", { status: "todo", status_order: 2 }),
      boardNode("c", { status: "done", status_order: 1 }),
    );
    const [, b, c] = all;
    const lanes = laneCards(
      all,
      placement({ overrides: new Map([[b!.key, { status: "done", before: c!.key }]]) }),
    );
    expect(names(lanes.get("todo"))).toEqual(["a"]);
    expect(names(lanes.get("done"))).toEqual(["b", "c"]);
  });

  it("carries the agents with their status apart from the space status", () => {
    const [card] = cards(boardNode("a", { status: "done", agents: ["working", "blocked"] }));
    expect(card!.status).toBe("done");
    expect(card!.agents.map((x) => x.status)).toEqual(["working", "blocked"]);
  });
});

describe("the filter", () => {
  const all = cards(
    boardNode("api", { status: "todo", branch: "main" }),
    boardNode("web", { status: "done" }),
  );

  it("hides cards but never a lane", () => {
    const lanes = laneCards(all, placement(), "web");
    expect([...lanes.keys()]).toEqual(["todo", "in-progress", "in-review", "done"]);
    expect(names(lanes.get("todo"))).toEqual([]);
    expect(names(lanes.get("done"))).toEqual(["web"]);
  });

  it("matches the repository and the branch", () => {
    expect(names(laneCards(all, placement(), "poimen").get("todo"))).toEqual(["api"]);
    expect(names(laneCards(all, placement(), "main").get("todo"))).toEqual(["api"]);
  });

  it("keeps the card that is dragged until the drag ends", () => {
    const api = all[0]!;
    expect(names(laneCards(all, placement(), "web", api.key).get("todo"))).toEqual(["api"]);
    expect(names(laneCards(all, placement(), "web", null).get("todo"))).toEqual([]);
  });
});

describe("where a drop ranks", () => {
  it("ranks before the next card of the same server, else at the end", () => {
    const [moved, other, same] = cards(
      boardNode("m", { machine: "box" }),
      boardNode("o"),
      boardNode("s", { machine: "box" }),
    );
    const lane = [other!, same!];
    expect(beforeOf(lane, 0, moved!)?.name).toBe("s");
    expect(beforeOf(lane, 2, moved!)).toBeUndefined();
  });
});

describe("the suggested lane", () => {
  const lanes = parseBoardLanes([
    { id: "todo", name: "Todo" },
    { id: "review", name: "Review", suggest: "pr_open" },
    { id: "done", name: "Done", suggest: "pr_merged" },
  ]);
  const pull = (state: BranchPull["state"], isDraft = false) =>
    ({ number: 1, title: "t", url: "u", state, isDraft, checks: { state: "none" } }) as BranchPull;
  const card = (pr?: BranchPull): SpaceCard => ({
    ...cards(boardNode("a"))[0]!,
    ...(pr ? { pr } : {}),
  });

  it("names the lane whose hint matches the pull request, when the card is elsewhere", () => {
    expect(suggestedLane(card(pull("open")), "todo", lanes)?.id).toBe("review");
    expect(suggestedLane(card(pull("merged")), "review", lanes)?.id).toBe("done");
  });

  it("suggests nothing in that lane, for a draft without a hint or without a pull request", () => {
    expect(suggestedLane(card(pull("open")), "review", lanes)).toBeUndefined();
    expect(suggestedLane(card(pull("open", true)), "todo", lanes)).toBeUndefined();
    expect(suggestedLane(card(), "todo", lanes)).toBeUndefined();
  });
});
