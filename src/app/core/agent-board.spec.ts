import { describe, expect, it } from "vitest";
import { agentSeen, boardLanes, enteredAt, laneCounts, laneOf } from "./agent-board";
import type { AgentStatus, Snapshot, Terminal } from "./snapshot";

function pane(id: string, status: AgentStatus, extra: Partial<Terminal> = {}): Terminal {
  return {
    terminal_id: id,
    tab_id: "tab1",
    space_id: "s1",
    agent: "claude",
    hook_agent: "claude",
    agent_status: status,
    ...extra,
  } as Terminal;
}

describe("laneOf", () => {
  it.each<[AgentStatus, BoardLaneName]>([
    ["blocked", "needs"],
    ["error", "needs"],
    ["working", "working"],
    ["done", "done"],
    ["idle", "idle"],
  ])("puts %s in %s", (status, lane) => {
    expect(laneOf(pane("t1", status))).toBe(lane);
  });

  it("moves a done agent to Idle once the server acknowledged it", () => {
    const done = { agent_status_since: 1000 };
    expect(laneOf(pane("t1", "done", done))).toBe("done");
    expect(laneOf(pane("t1", "done", { ...done, agent_seen_at: 1500 }))).toBe("idle");
  });

  it("counts an acknowledgement of an earlier turn as unseen", () => {
    const next = pane("t1", "done", { agent_status_since: 3000, agent_seen_at: 1500 });
    expect(agentSeen(next)).toBe(false);
    expect(laneOf(next)).toBe("done");
  });

  it("treats an acknowledgement at the very time of the change as unseen", () => {
    expect(laneOf(pane("t1", "done", { agent_status_since: 1000, agent_seen_at: 1000 }))).toBe(
      "done",
    );
  });

  it("keeps a done agent with a warning in Done", () => {
    expect(laneOf(pane("t1", "done", { agent_tone: "warning", agent_status_since: 1 }))).toBe(
      "done",
    );
  });

  it("has no lane for a shell, also one with a program status, nor for an unknown status", () => {
    expect(laneOf(pane("t1", "working", { hook_agent: undefined }))).toBeUndefined();
    expect(laneOf(pane("t1", "unknown"))).toBeUndefined();
  });
});

describe("enteredAt", () => {
  it("is the status change, or the acknowledgement of a seen done agent", () => {
    expect(enteredAt(pane("t1", "working", { agent_status_since: 500 }))).toBe(500);
    expect(enteredAt(pane("t1", "done", { agent_status_since: 500, agent_seen_at: 900 }))).toBe(
      900,
    );
    expect(enteredAt(pane("t1", "done", { agent_status_since: 500 }))).toBe(500);
  });

  it("falls back to the last report, then to zero", () => {
    expect(enteredAt(pane("t1", "idle", { agent_reported_at: 70 }))).toBe(70);
    expect(enteredAt(pane("t1", "idle"))).toBe(0);
  });
});

describe("boardLanes", () => {
  const snapshot: Snapshot = {
    spaces: [
      { space_id: "s1", label: "api", number: 1, agent_status: "idle" },
      { space_id: "m::s2", label: "web", number: 2, agent_status: "idle", machine: "m" },
    ],
    tabs: [{ tab_id: "tab1", space_id: "s1", label: "tab", number: 1, agent_status: "idle" }],
    terminals: [
      pane("t1", "working", { agent_status_since: 100, label: "old" }),
      pane("t2", "working", { agent_status_since: 300, label: "new" }),
      pane("t3", "working", { agent_status_since: 200, label: "mid" }),
      pane("t4", "blocked", { agent_status_since: 50, agent_message: "Allow Bash?" }),
      pane("t5", "idle", { hook_agent: undefined, agent: undefined }),
      pane("m::t6", "done", {
        space_id: "m::s2",
        machine: "m",
        agent_status_since: 10,
        agent_tone: "warning",
        hook_agent: "copilot",
        label: "remote",
      }),
    ],
  };

  it("sorts every lane by the time its cards entered it, newest first", () => {
    const lanes = boardLanes(snapshot);
    expect(lanes.working.map((c) => c.paneId)).toEqual(["t2", "t3", "t1"]);
  });

  it("fills the lanes from local and remote terminals and leaves shells out", () => {
    const lanes = boardLanes(snapshot);
    expect(lanes.needs.map((c) => c.paneId)).toEqual(["t4"]);
    expect(lanes.needs[0].message).toBe("Allow Bash?");
    expect(lanes.done.map((c) => c.paneId)).toEqual(["m::t6"]);
    expect(lanes.done[0]).toMatchObject({
      space: "m: web",
      agent: "GitHub Copilot CLI",
      warning: true,
    });
    expect(lanes.idle).toEqual([]);
  });

  it("returns every lane for an empty snapshot", () => {
    expect(boardLanes({ spaces: [], tabs: [], terminals: [] })).toEqual({
      needs: [],
      working: [],
      done: [],
      idle: [],
    });
  });
});

describe("laneCounts", () => {
  it("lists the count of each lane", () => {
    const lanes = boardLanes({
      spaces: [],
      tabs: [],
      terminals: [pane("t1", "blocked"), pane("t2", "idle"), pane("t3", "idle")],
    });
    expect(laneCounts(lanes)).toBe("1 needs you · 0 working · 0 done · 2 idle");
  });
});

type BoardLaneName = "needs" | "working" | "done" | "idle";
