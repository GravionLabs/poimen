import { describe, expect, it } from "vitest";
import type { BoardLane } from "./board-lanes";
import {
  addLane,
  moveLane,
  newLaneId,
  recolorLane,
  removeLane,
  renameLane,
  setStartLane,
  suggestLane,
} from "./board-lanes-edit";

const LANES: BoardLane[] = [
  { id: "todo", name: "Todo", color: "#111111" },
  { id: "doing", name: "Doing", start: true },
  { id: "done", name: "Done" },
];
const ids = (l: BoardLane[]) => l.map((x) => x.id);

describe("board lane edits", () => {
  it("rename and recolor change the entry only, never the id", () => {
    const named = renameLane(LANES, "todo", "Backlog");
    expect(named[0]).toEqual({ id: "todo", name: "Backlog", color: "#111111" });
    expect(ids(named)).toEqual(ids(LANES));
    expect(recolorLane(LANES, "done", "#222222")[2]).toEqual({
      id: "done",
      name: "Done",
      color: "#222222",
    });
    expect(recolorLane(LANES, "todo", null)[0]).toEqual({
      id: "todo",
      name: "Todo",
    });
  });

  it("reorder changes only the array and stops at the ends", () => {
    expect(ids(moveLane(LANES, "done", -1))).toEqual(["todo", "done", "doing"]);
    expect(ids(moveLane(LANES, "todo", -1))).toEqual(ids(LANES));
    expect(moveLane(LANES, "done", -1)[1]).toEqual(LANES[2]);
  });

  it("adds a lane with a new slug id of 1 to 32 characters", () => {
    expect(newLaneId("In Review!", [])).toBe("in-review");
    expect(newLaneId("Todo", ["todo"])).toBe("todo-2");
    expect(newLaneId("???", [])).toBe("lane");
    expect(newLaneId("x".repeat(60), [])).toHaveLength(29);
    const added = addLane(LANES, "Blocked");
    expect(added.at(-1)).toEqual({ id: "blocked", name: "Blocked" });
    for (const l of addLane(LANES, "é".repeat(50))) {
      expect(l.id).toMatch(/^[a-z0-9-]{1,32}$/);
    }
  });

  it("flags one start lane and sets or clears a hint", () => {
    const started = setStartLane(LANES, "done", true);
    expect(started.filter((l) => l.start).map((l) => l.id)).toEqual(["done"]);
    expect(setStartLane(LANES, "doing", false).some((l) => l.start)).toBe(false);
    expect(suggestLane(LANES, "done", "pr_merged")[2]!.suggest).toBe("pr_merged");
    expect(suggestLane(suggestLane(LANES, "done", "pr_open"), "done", null)[2]).toEqual(LANES[2]);
  });

  it("removes a lane but never the last one", () => {
    expect(ids(removeLane(LANES, "doing"))).toEqual(["todo", "done"]);
    expect(ids(removeLane([LANES[0]!], "todo"))).toEqual(["todo"]);
  });
});
