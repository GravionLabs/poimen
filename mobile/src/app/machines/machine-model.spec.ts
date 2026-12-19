import { describe, expect, it } from "vitest";
import { MachineData } from "../bridge";
import { apply, EMPTY, lastSeenLabel, Snapshot, spaceViews, Terminal } from "./machine-model";

const answer = (method: string, result: unknown): MachineData => ({
  machineId: "m",
  kind: "answer",
  method,
  result,
});
const status = (data: Record<string, unknown>): MachineData => ({
  machineId: "m",
  kind: "event",
  event: "agent.status_changed",
  data,
});
const terminal = (id: string, space: string, agent?: Terminal["agent"]): Terminal => ({
  id,
  space_id: space,
  name: id,
  status: "running",
  agent,
});

describe("apply", () => {
  it("keeps the question of the list while the agent stays blocked, drops it once it moves on", () => {
    const question = {
      id: "q-1",
      kind: "question" as const,
      text: "Which color?",
      choices: ["Red", "Blue"],
      asked_at: 1,
    };
    let snapshot = apply(
      apply(EMPTY, answer("space.list", { spaces: [] })),
      answer("terminal.list", {
        terminals: [terminal("t1", "s1", { status: "blocked", question })],
      }),
    );
    // A blocked status carries no question: the one of the list stays.
    snapshot = apply(snapshot, status({ terminal_id: "t1", status: "blocked", message: "Hm" }));
    expect(snapshot.terminals![0].agent?.question).toEqual(question);
    snapshot = apply(snapshot, status({ terminal_id: "t1", status: "working" }));
    expect(snapshot.terminals![0].agent?.question).toBeUndefined();
    snapshot = apply(snapshot, status({ terminal_id: "t1", status: "blocked" }));
    expect(snapshot.terminals![0].agent?.question).toBeUndefined();
  });

  it("replaces each list with its answer and changes one agent with a status event", () => {
    let snapshot = apply(EMPTY, answer("space.list", { spaces: [{ id: "s1", name: "api" }] }));
    expect(snapshot).toEqual({ spaces: [{ id: "s1", name: "api" }], terminals: null });
    snapshot = apply(snapshot, answer("terminal.list", { terminals: [terminal("t1", "s1")] }));
    snapshot = apply(
      snapshot,
      status({ terminal_id: "t1", status: "blocked", agent: "claude", message: "May I?" }),
    );
    expect(snapshot.terminals![0].agent).toEqual({
      status: "blocked",
      agent: "claude",
      message: "May I?",
    });
    // The event carries the whole agent: a message it no longer has is gone.
    snapshot = apply(snapshot, status({ terminal_id: "t1", status: "working", agent: "claude" }));
    expect(snapshot.terminals![0].agent).toEqual({ status: "working", agent: "claude" });
    snapshot = apply(snapshot, status({ terminal_id: "t1", status: "gone" }));
    expect(snapshot.terminals![0].agent).toBeUndefined();
  });

  it("ignores a status event before the terminal list and one of an unknown terminal", () => {
    expect(apply(EMPTY, status({ terminal_id: "t1", status: "blocked" }))).toBe(EMPTY);
    const listed = apply(EMPTY, answer("terminal.list", { terminals: [terminal("t1", "s1")] }));
    const after = apply(listed, status({ terminal_id: "t9", status: "blocked" }));
    expect(after.terminals).toEqual(listed.terminals);
  });
});

describe("spaceViews", () => {
  it("lists blocked agents first, failed ones next, the rest in the machine's order", () => {
    const snapshot: Snapshot = {
      spaces: [
        { id: "s1", name: "web" },
        { id: "s2", name: "api" },
        { id: "s3", name: "docs" },
      ],
      terminals: [
        terminal("t1", "s1", { status: "working" }),
        terminal("t2", "s2", { status: "idle" }),
        terminal("t3", "s2", { status: "error" }),
        terminal("t4", "s2", { status: "blocked" }),
        terminal("t5", "s3"),
        terminal("t6", "s3", { status: "done" }),
      ],
    };
    const views = spaceViews(snapshot);
    expect(views.map((v) => v.space.name)).toEqual(["api", "web", "docs"]);
    expect(views[0].terminals.map((t) => t.id)).toEqual(["t4", "t3", "t2"]);
    expect(views[2].terminals.map((t) => t.id)).toEqual(["t5", "t6"]);
  });
});

describe("lastSeenLabel", () => {
  const now = Date.UTC(2026, 11, 19, 12);
  it("says when a machine was last seen", () => {
    expect(lastSeenLabel(null, now)).toBe("Never reached");
    expect(lastSeenLabel(now - 30_000, now)).toBe("Last seen just now");
    expect(lastSeenLabel(now - 5 * 60_000, now)).toBe("Last seen 5 min ago");
    expect(lastSeenLabel(now - 3 * 3_600_000, now)).toBe("Last seen 3 h ago");
    expect(lastSeenLabel(now - 3 * 86_400_000, now)).toMatch(/^Last seen \S/);
  });
});
