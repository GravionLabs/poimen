import { describe, expect, it } from "vitest";
import {
  cloudCards,
  cloudLane,
  NO_FILTER,
  agentSeen,
  boardLanes,
  chipValues,
  enteredAt,
  filterLanes,
  laneCounts,
  laneOf,
  matchesFilter,
  repositoryName,
  staleLabel,
  type BoardCard,
} from "./agent-board";
import type { AgentStatus, SpaceNode, Snapshot, Terminal } from "./snapshot";
import type { CloudState } from "../deliver/cloud-runs";

function pane(
  id: string,
  status: AgentStatus,
  extra: Partial<Terminal> = {},
): Terminal {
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
    expect(laneOf(pane("t1", "done", { ...done, agent_seen_at: 1500 }))).toBe(
      "idle",
    );
  });

  it("counts an acknowledgement of an earlier turn as unseen", () => {
    const next = pane("t1", "done", {
      agent_status_since: 3000,
      agent_seen_at: 1500,
    });
    expect(agentSeen(next)).toBe(false);
    expect(laneOf(next)).toBe("done");
  });

  it("treats an acknowledgement at the very time of the change as unseen", () => {
    expect(
      laneOf(
        pane("t1", "done", { agent_status_since: 1000, agent_seen_at: 1000 }),
      ),
    ).toBe("done");
  });

  it("keeps a done agent with a warning in Done", () => {
    expect(
      laneOf(
        pane("t1", "done", { agent_tone: "warning", agent_status_since: 1 }),
      ),
    ).toBe("done");
  });

  it("has no lane for a shell, also one with a program status, nor for an unknown status", () => {
    expect(
      laneOf(pane("t1", "working", { hook_agent: undefined })),
    ).toBeUndefined();
    expect(laneOf(pane("t1", "unknown"))).toBeUndefined();
  });
});

describe("enteredAt", () => {
  it("is the status change, or the acknowledgement of a seen done agent", () => {
    expect(enteredAt(pane("t1", "working", { agent_status_since: 500 }))).toBe(
      500,
    );
    expect(
      enteredAt(
        pane("t1", "done", { agent_status_since: 500, agent_seen_at: 900 }),
      ),
    ).toBe(900);
    expect(enteredAt(pane("t1", "done", { agent_status_since: 500 }))).toBe(
      500,
    );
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
      {
        space_id: "m::s2",
        label: "web",
        number: 2,
        agent_status: "idle",
        machine: "m",
      },
    ],
    tabs: [
      {
        tab_id: "tab1",
        space_id: "s1",
        label: "tab",
        number: 1,
        agent_status: "idle",
      },
    ],
    terminals: [
      pane("t1", "working", { agent_status_since: 100, label: "old" }),
      pane("t2", "working", { agent_status_since: 300, label: "new" }),
      pane("t3", "working", { agent_status_since: 200, label: "mid" }),
      pane("t4", "blocked", {
        agent_status_since: 50,
        agent_message: "Allow Bash?",
      }),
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
    expect(lanes.needs[0].question).toBe("Allow Bash?");
    expect(lanes.done.map((c) => c.paneId)).toEqual(["m::t6"]);
    expect(lanes.done[0]).toMatchObject({
      space: "m: web",
      agent: "GitHub Copilot CLI",
      warning: true,
    });
    expect(lanes.idle).toEqual([]);
  });

  it("gives a known agent its sidebar glyph and an unknown harness its badge (#1707)", () => {
    const lanes = boardLanes(snapshot);
    expect(lanes.working[0].icon).toBe("agentClaude");
    expect(lanes.done[0].icon).toBe("agentCopilot");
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

describe("boardLanes cards", () => {
  const one = (
    p: Terminal,
    ...rest: [Map<string, never>?, Map<string, never>?]
  ) =>
    boardLanes(
      {
        spaces: [
          { space_id: "s1", label: "api", number: 1, agent_status: "idle" },
        ],
        tabs: [],
        terminals: [p],
      },
      ...rest,
    );

  it("takes prompt and answer from the transcript and the session from the pane", () => {
    const p = pane("t1", "working", { agent_session: { value: "s" } });
    const glances = new Map([["t1", { prompt: "a\n b", answer: "c" }]]);
    const [card] = boardLanes(
      { spaces: [], tabs: [], terminals: [p] },
      new Map(),
      glances,
    ).working;
    expect(card).toMatchObject({ prompt: "a b", answer: "c", session: "s" });
  });

  it("shows the last prompt and answer of a Codex CLI session", () => {
    const p = pane("t1", "working", {
      agent: "codex",
      hook_agent: "codex",
      agent_session: { value: "s" },
    });
    const glances = new Map([["t1", { prompt: "a", answer: "c" }]]);
    const [card] = boardLanes(
      { spaces: [], tabs: [], terminals: [p] },
      new Map(),
      glances,
    ).working;
    expect(card).toMatchObject({ prompt: "a", answer: "c", session: "s" });
  });

  it("has no transcript text and no session without a transcript", () => {
    const [card] = one(
      pane("t1", "working", { agent: "gemini", hook_agent: "gemini" }),
    ).working;
    expect(card.session).toBeNull();
    expect(card.prompt).toBeUndefined();
    expect(card.answer).toBeUndefined();
  });

  it("moves a blocked text to the question", () => {
    const [card] = one(
      pane("t1", "blocked", { agent_message: "Allow?" }),
    ).needs;
    expect(card).toMatchObject({ question: "Allow?", message: "" });
  });

  it("names a remote card by its machine and an unnamed one by its space", () => {
    const [card] = one(pane("t1", "working", { machine: "box" })).working;
    expect(card).toMatchObject({ machine: "box", name: "api" });
    expect(one(pane("t2", "working")).working[0].machine).toBe("local");
  });

  it("is unseen until acknowledged", () => {
    expect(
      one(pane("t1", "done", { agent_status_since: 5 })).done[0].unseen,
    ).toBe(true);
    expect(one(pane("t1", "blocked")).needs[0].unseen).toBe(true);
    expect(one(pane("t1", "working")).working[0].unseen).toBe(false);
  });
});

describe("repositoryName", () => {
  it("names the directory of the common dir", () => {
    expect(repositoryName("/src/poimen/.git")).toBe("poimen");
    expect(repositoryName("/src/poimen.git")).toBe("poimen");
    expect(repositoryName(undefined)).toBeUndefined();
  });
});

describe("laneCounts", () => {
  it("lists the count of each lane", () => {
    const lanes = boardLanes({
      spaces: [],
      tabs: [],
      terminals: [
        pane("t1", "blocked"),
        pane("t2", "idle"),
        pane("t3", "idle"),
      ],
    });
    expect(laneCounts(lanes)).toBe("1 needs you · 0 working · 0 done · 2 idle");
  });
});

type BoardLaneName = "needs" | "working" | "done" | "idle";

describe("a terminal whose process ended (#1372)", () => {
  it.each<AgentStatus>(["working", "blocked", "done", "unknown"])(
    "puts %s in Idle",
    (status) => {
      expect(laneOf(pane("t1", status, { ended: true }))).toBe("idle");
    },
  );

  it("still gives a shell no lane", () => {
    expect(
      laneOf(pane("t1", "idle", { ended: true, hook_agent: undefined })),
    ).toBeUndefined();
  });
});

describe("stale cards (#1372)", () => {
  const stale = (status: AgentStatus, extra: Partial<Terminal> = {}) => {
    const lanes = boardLanes({
      spaces: [],
      tabs: [],
      terminals: [pane("t1", status, { agent_silent_since: 1000, ...extra })],
    });
    return Object.values(lanes).flat()[0]?.silentSince;
  };

  it("marks a Working and a Needs you card with the silence mark of the server", () => {
    expect(stale("working")).toBe(1000);
    expect(stale("blocked")).toBe(1000);
    expect(stale("error")).toBe(1000);
  });

  it("marks no Done or Idle card, nor a card whose process ended", () => {
    expect(stale("done")).toBeUndefined();
    expect(stale("idle")).toBeUndefined();
    expect(stale("working", { ended: true })).toBeUndefined();
  });

  it("marks a card the server did not call silent as fresh", () => {
    expect(stale("working", { agent_silent_since: undefined })).toBeUndefined();
  });

  it("says the minutes, then the hours", () => {
    expect(staleLabel(undefined, 0, 9e6)).toBe("");
    expect(staleLabel(0, 0, 5 * 60_000 + 30_000)).toBe("no update for 5 min");
    expect(staleLabel(0, 0, 1000)).toBe("no update for 1 min");
    expect(staleLabel(0, 0, 3 * 3_600_000)).toBe("no update for 3 h");
  });

  it("counts from the last report, not from the server's mark", () => {
    const now = 20 * 60_000;
    expect(staleLabel(now - 60_000, now - 11 * 60_000, now)).toBe(
      "no update for 11 min",
    );
    expect(staleLabel(now - 60_000, undefined, now)).toBe(
      "no update for 1 min",
    );
  });

  it("carries the last report on the card", () => {
    const lanes = boardLanes({
      spaces: [],
      tabs: [],
      terminals: [
        pane("t1", "working", {
          agent_silent_since: 1000,
          agent_reported_at: 400,
        }),
      ],
    });
    expect(lanes.working[0]?.reportedAt).toBe(400);
  });
});

describe("the verify on a card", () => {
  const cardOf = (status: AgentStatus, verify?: Terminal["verify"]) => {
    const lanes = boardLanes({
      spaces: [],
      tabs: [],
      terminals: [pane("t1", status, verify ? { verify } : {})],
    });
    return Object.values(lanes).flat()[0]!;
  };

  it("is the phrase of a done agent, marked when it failed", () => {
    expect(cardOf("done", { status: "passed" })).toMatchObject({
      verify: "verify passed",
      verifyFailed: false,
      warning: false,
    });
    expect(cardOf("done", { status: "timed_out" })).toMatchObject({
      verify: "verify timed out",
      verifyFailed: true,
    });
  });

  it("is left out without a verify and for another status", () => {
    expect(cardOf("done").verify).toBeUndefined();
    expect(cardOf("working", { status: "failed" }).verify).toBeUndefined();
  });
});

describe("the filter of the board (#1372)", () => {
  const card = (extra: Partial<BoardCard>): BoardCard =>
    ({
      paneId: "t",
      lane: "working",
      name: "worker",
      agent: "Claude Code",
      space: "api",
      spaceName: "api",
      message: "",
      warning: false,
      enteredAt: 0,
      repository: "poimen",
      machine: "local",
      ...extra,
    }) as BoardCard;
  const q = (query: string) => ({ ...NO_FILTER, query });

  it("keeps every card without a query and chips", () => {
    expect(matchesFilter(card({}), NO_FILTER)).toBe(true);
  });

  it.each([
    ["space", "API"],
    ["repository", "poimen"],
    ["agent", "claude"],
    ["terminal name", "work"],
    ["message", "which file"],
    ["question", "allow bash"],
    ["last prompt", "fix the build"],
    ["last answer", "all green"],
    ["pull request", "#42"],
  ])("finds a card by its %s", (_, query) => {
    const c = card({
      message: "Which file should I change?",
      question: "Allow Bash?",
      prompt: "Fix the build",
      answer: "Done. All green.",
      pr: { number: 42, state: "open" } as BoardCard["pr"],
    });
    expect(matchesFilter(c, q(query))).toBe(true);
  });

  it("needs every word, and finds nothing for an unknown one", () => {
    const c = card({ pr: { number: 42, state: "open" } as BoardCard["pr"] });
    expect(matchesFilter(c, q("api #42"))).toBe(true);
    expect(matchesFilter(c, q("api #43"))).toBe(false);
    expect(matchesFilter(c, q("nope"))).toBe(false);
  });

  it("filters by the chips of a group, any value of it, and all groups together", () => {
    const c = card({ machine: "box" });
    expect(matchesFilter(c, { ...NO_FILTER, spaces: ["web", "api"] })).toBe(
      true,
    );
    expect(matchesFilter(c, { ...NO_FILTER, spaces: ["web"] })).toBe(false);
    expect(
      matchesFilter(c, { ...NO_FILTER, repos: ["poimen"], machines: ["box"] }),
    ).toBe(true);
    expect(
      matchesFilter(c, {
        ...NO_FILTER,
        repos: ["poimen"],
        machines: ["other"],
      }),
    ).toBe(false);
  });

  it("filters the lanes and offers the chip values of every card", () => {
    const lanes = {
      needs: [card({ paneId: "a", spaceName: "web" })],
      working: [card({ paneId: "b", machine: "box" })],
      done: [],
      idle: [],
    };
    expect(
      filterLanes(lanes, { ...NO_FILTER, spaces: ["web"] }).working,
    ).toEqual([]);
    expect(
      filterLanes(lanes, { ...NO_FILTER, spaces: ["web"] }).needs,
    ).toHaveLength(1);
    expect(filterLanes(lanes, NO_FILTER)).toBe(lanes);
    expect(chipValues(lanes, "spaceName", ["gone"])).toEqual([
      "api",
      "gone",
      "web",
    ]);
    expect(chipValues(lanes, "machine", [])).toEqual(["box", "local"]);
  });
});

describe("cloud runs on the board", () => {
  const now = Date.parse("2026-12-17T12:00:00Z");
  const run = (
    state: CloudState,
    startedAt: string,
    durationSecs: number | null = null,
  ) => ({
    id: 4,
    attempt: 1,
    workflow: "triage",
    engine: null,
    event: "schedule",
    actor: "octocat",
    state,
    startedAt,
    durationSecs,
    url: "https://github.com/o/r/actions/runs/4",
    detail: null,
  });

  it.each([
    ["running", "working"],
    ["failure", "needs"],
    ["success", "done"],
    ["cancelled", "done"],
    ["queued", undefined],
  ] as const)("puts a %s run in the lane %s", (state, lane) => {
    expect(cloudLane(run(state, "2026-12-17T11:00:00Z", 60), now)).toBe(lane);
  });

  it("keeps a finished run in Done for 24 h after its end, a failed one in Needs you", () => {
    // Ended exactly 24 h ago, and one second earlier.
    expect(cloudLane(run("success", "2026-12-16T11:00:00Z", 3600), now)).toBe(
      "done",
    );
    expect(
      cloudLane(run("success", "2026-12-16T11:00:00Z", 3599), now),
    ).toBeUndefined();
    expect(cloudLane(run("failure", "2026-12-01T11:00:00Z", 60), now)).toBe(
      "needs",
    );
  });

  it("keys a card by repository and run id and names the repository like the pane cards", () => {
    const repo = {
      key: "github.com/o/r",
      name: "o/r",
      root: "/src/clone",
      error: null,
      runs: [run("success", "2026-12-17T11:00:00Z", 60)],
    };
    const node = {
      workspace: {
        space_id: "s",
        label: "s",
        number: 1,
        agent_status: "idle",
        cwd: "/src/clone",
      },
      repo: { branch: "main", worktree: false, common_dir: "/src/clone/.git" },
      rows: [],
    } as unknown as SpaceNode;
    expect(cloudCards([repo], [], now)).toMatchObject([
      {
        key: "cloud:github.com/o/r#4",
        repository: "r",
        enteredAt: Date.parse("2026-12-17T11:01:00Z"),
      },
    ]);
    expect(cloudCards([repo], [node], now)[0]!.repository).toBe("clone");
  });

  it("shows only the newest runs of each workflow on the board, whatever their state", () => {
    // Eleven failed runs of one workflow, newest first, and one failed run of another workflow.
    const failed = (id: number, day: number) => ({
      ...run(
        "failure",
        `2026-12-${String(day).padStart(2, "0")}T11:00:00Z`,
        60,
      ),
      id,
    });
    const other = { ...failed(99, 1), workflow: "report" };
    const repo = {
      key: "github.com/o/r",
      name: "o/r",
      root: "/src/clone",
      error: null,
      runs: [
        ...Array.from({ length: 11 }, (_, i) => failed(i + 1, 16 - i)),
        other,
      ],
    };
    const cards = cloudCards([repo], [], now);
    expect(cards.filter((c) => c.workflow === "triage")).toHaveLength(10);
    expect(cards.filter((c) => c.workflow === "report")).toHaveLength(1);
    // The oldest of the eleven (id 11, the 6th) is left out, the newest (id 1) is shown.
    expect(cards.map((c) => c.key)).not.toContain("cloud:github.com/o/r#11");
    expect(cards.map((c) => c.key)).toContain("cloud:github.com/o/r#1");
  });
});
