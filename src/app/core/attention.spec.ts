import { describe, expect, it } from "vitest";
import { Attention, canMarkUnread, paneMarks, workspaceUnread } from "./attention";
import { qualifySnapshot, type AgentStatus, type SpaceNode, type Terminal } from "./snapshot";

const st = (o: Record<string, AgentStatus>) => new Map(Object.entries(o));
const none = new Set<string>();

describe("Attention", () => {
  it("rings a pane that turns blocked while not viewed", () => {
    const a = new Attention();
    a.observe(st({ p1: "working" }), none);
    a.observe(st({ p1: "blocked" }), none);
    expect([...a.attention()]).toEqual(["p1"]);
  });

  it("marks done as unread, not as attention", () => {
    const a = new Attention();
    a.observe(st({ p1: "working" }), none);
    a.observe(st({ p1: "done" }), none);
    expect([...a.unread()]).toEqual(["p1"]);
    expect(a.attention().size).toBe(0);
  });

  it("treats each finished turn of the poimen backend (idle, working, done, working, done) as done", () => {
    const a = new Attention();
    a.observe(st({ p1: "idle" }), none);
    expect(a.observe(st({ p1: "working" }), none)).toEqual([]);
    expect(a.observe(st({ p1: "done" }), none)).toEqual([{ paneId: "p1", status: "done" }]);
    expect([...a.unread()]).toEqual(["p1"]);
    a.observe(st({ p1: "done" }), new Set(["p1"]));
    expect(a.unread().size).toBe(0);
    a.observe(st({ p1: "working" }), none);
    a.observe(st({ p1: "done" }), none);
    expect([...a.unread()]).toEqual(["p1"]);
    expect(a.count()).toBe(1);
    expect(a.lastChanges()).toEqual([{ paneId: "p1", status: "done" }]);
  });

  it("does not mark an agent that only goes working to idle (what the poimen backend reported before #406)", () => {
    const a = new Attention();
    a.observe(st({ p1: "working" }), none);
    expect(a.observe(st({ p1: "idle" }), none)).toEqual([]);
    expect(a.unread().size).toBe(0);
  });

  it("does not mark panes that were already done when the real snapshot arrives", () => {
    const a = new Attention();
    a.observe(st({}), none);
    a.observe(st({ p1: "done" }), none);
    expect(a.unread().size).toBe(0);
  });

  it("clears both marks when the tab is viewed", () => {
    const a = new Attention();
    a.observe(st({ p1: "working", p2: "working" }), none);
    a.observe(st({ p1: "blocked", p2: "done" }), none);
    a.observe(st({ p1: "blocked", p2: "done" }), new Set(["p1", "p2"]));
    expect(a.attention().size).toBe(0);
    expect(a.unread().size).toBe(0);
  });

  it("does not mark a pane that changes while viewed", () => {
    const a = new Attention();
    a.observe(st({ p1: "working" }), new Set(["p1"]));
    a.observe(st({ p1: "done" }), new Set(["p1"]));
    expect(a.unread().size).toBe(0);
  });

  it("drops the ring when the pane is no longer blocked, and marks of gone panes", () => {
    const a = new Attention();
    a.observe(st({ p1: "working", p2: "working" }), none);
    a.observe(st({ p1: "blocked", p2: "done" }), none);
    a.observe(st({ p1: "working" }), none);
    expect(a.attention().size).toBe(0);
    expect(a.unread().size).toBe(0);
  });

  it("rings a pane already blocked at start but ignores an old done", () => {
    const a = new Attention();
    a.observe(st({ p1: "blocked", p2: "done" }), none);
    expect([...a.attention()]).toEqual(["p1"]);
    expect(a.unread().size).toBe(0);
  });

  it("sums unread panes per workspace", () => {
    const row = (id: string) => ({ pane: { terminal_id: id } }) as SpaceNode["rows"][number];
    const space = { workspace: {}, rows: [row("a"), row("b"), row("c")] } as SpaceNode;
    expect(workspaceUnread(space, new Set(["a", "c", "z"]))).toBe(2);
    expect(workspaceUnread(space, none)).toBe(0);
  });
});

describe("Attention changes", () => {
  it("returns panes that turned blocked or done, not first sightings or repeats", () => {
    const a = new Attention();
    expect(a.observe(st({}), none)).toEqual([]);
    expect(a.observe(st({ p1: "blocked", p2: "working" }), none)).toEqual([]);
    expect(a.observe(st({ p1: "blocked", p2: "done" }), none)).toEqual([
      { paneId: "p2", status: "done" },
    ]);
    expect(a.observe(st({ p1: "working", p2: "done" }), none)).toEqual([]);
    expect(a.observe(st({ p1: "blocked", p2: "done" }), new Set(["p1"]))).toEqual([
      { paneId: "p1", status: "blocked" },
    ]);
  });

  it("keeps the latest changes for observers, replaced only by a snapshot that has some", () => {
    const a = new Attention();
    a.observe(st({ p1: "working" }), none);
    a.observe(st({ p1: "done" }), none);
    const first = a.lastChanges();
    expect(first).toEqual([{ paneId: "p1", status: "done" }]);
    a.observe(st({ p1: "done" }), none);
    expect(a.lastChanges()).toBe(first);
    a.observe(st({ p1: "working" }), none);
    a.observe(st({ p1: "done" }), none);
    expect(a.lastChanges()).not.toBe(first);
  });

  it("does not notify done while a linked run keeps the pane working, then once it ends", () => {
    const a = new Attention();
    a.observe(st({ p1: "working" }), none);
    // Stop reports done, but the run it started still runs: the effective status stays working.
    expect(a.observe(st({ p1: "working" }), none)).toEqual([]);
    expect(a.unread().size).toBe(0);
    expect(a.observe(st({ p1: "done" }), none)).toEqual([{ paneId: "p1", status: "done" }]);
    expect([...a.unread()]).toEqual(["p1"]);
  });
});

describe("Attention error (#682)", () => {
  it("rings like blocked until viewed and reports the change", () => {
    const a = new Attention();
    a.observe(st({ p1: "working" }), none);
    expect(a.observe(st({ p1: "error" }), none)).toEqual([{ paneId: "p1", status: "error" }]);
    expect([...a.attention()]).toEqual(["p1"]);
    expect(a.count()).toBe(1);
    a.observe(st({ p1: "error" }), new Set(["p1"]));
    expect(a.attention().size).toBe(0);
    a.observe(st({ p1: "error" }), none);
    a.observe(st({ p1: "working" }), none);
    expect(a.attention().size).toBe(0);
  });
});

describe("Attention.markUnread (#725)", () => {
  const p1 = new Set(["p1"]);

  it("marks a viewed pane and counts it, and keeps the mark while it stays viewed", () => {
    const a = new Attention();
    a.observe(st({ p1: "done" }), p1);
    a.markUnread("p1");
    expect([...a.unread()]).toEqual(["p1"]);
    expect(a.count()).toBe(1);
    a.observe(st({ p1: "done" }), p1);
    expect([...a.unread()]).toEqual(["p1"]);
  });

  it("clears when the pane is viewed again after not being viewed", () => {
    const a = new Attention();
    a.observe(st({ p1: "done" }), p1);
    a.markUnread("p1");
    a.observe(st({ p1: "done" }), none);
    expect([...a.unread()]).toEqual(["p1"]);
    a.observe(st({ p1: "done" }), p1);
    expect(a.unread().size).toBe(0);
    a.observe(st({ p1: "done" }), p1);
    expect(a.unread().size).toBe(0);
  });

  it("clears when the pane turns working or blocked", () => {
    for (const next of ["working", "blocked"] as const) {
      const a = new Attention();
      a.observe(st({ p1: "done" }), p1);
      a.markUnread("p1");
      a.observe(st({ p1: next }), p1);
      expect(a.unread().size).toBe(0);
      a.observe(st({ p1: "done" }), p1);
      expect(a.unread().size).toBe(0);
    }
  });

  it("clears when the pane is gone", () => {
    const a = new Attention();
    a.observe(st({ p1: "done" }), p1);
    a.markUnread("p1");
    a.observe(st({}), p1);
    expect(a.unread().size).toBe(0);
    a.observe(st({ p1: "done" }), p1);
    expect(a.unread().size).toBe(0);
  });

  it("works for a qualified remote id", () => {
    const a = new Attention();
    a.observe(st({ "m::p1": "idle" }), new Set(["m::p1"]));
    a.markUnread("m::p1");
    expect(a.count()).toBe(1);
  });
});

describe("canMarkUnread", () => {
  const pane = (o: Partial<Terminal>) =>
    ({ terminal_id: "p1", agent: "claude", agent_status: "done", ...o }) as Terminal;
  it("is true for a done or idle agent that is not unread", () => {
    expect(canMarkUnread(pane({}), none)).toBe(true);
    expect(canMarkUnread(pane({ agent_status: "idle" }), none)).toBe(true);
  });
  it("is false for working, blocked, plain terminals, unread and missing panes", () => {
    expect(canMarkUnread(pane({ agent_status: "working" }), none)).toBe(false);
    expect(canMarkUnread(pane({ agent_status: "blocked" }), none)).toBe(false);
    expect(canMarkUnread(pane({ agent: undefined }), none)).toBe(false);
    expect(canMarkUnread(pane({}), new Set(["p1"]))).toBe(false);
    expect(canMarkUnread(undefined, none)).toBe(false);
  });
});

describe("Attention.changedAt (#722)", () => {
  it("counts a pane first seen from the snapshot that showed it", () => {
    const a = new Attention();
    a.observe(st({ p1: "working", p2: "idle" }), none, 1000);
    expect(Object.fromEntries(a.changedAt())).toEqual({ p1: 1000, p2: 1000 });
  });

  it("moves the time only when the status changes", () => {
    const a = new Attention();
    a.observe(st({ p1: "working", p2: "idle" }), none, 1000);
    a.observe(st({ p1: "working", p2: "working" }), none, 2000);
    a.observe(st({ p1: "working", p2: "working" }), none, 3000);
    expect(Object.fromEntries(a.changedAt())).toEqual({ p1: 1000, p2: 2000 });
  });

  it("starts a new pane at its first snapshot and forgets a gone pane", () => {
    const a = new Attention();
    a.observe(st({ p1: "working" }), none, 1000);
    a.observe(st({ p2: "idle" }), none, 2000);
    expect(Object.fromEntries(a.changedAt())).toEqual({ p2: 2000 });
  });

  it("is empty before the first snapshot", () => {
    expect(new Attention().changedAt().size).toBe(0);
  });
});

describe("Attention with presence (#1030)", () => {
  // App passes the tabs on screen as `viewed` only while the user is present, else an empty set.
  const tab = new Set(["p1"]);

  it("marks a pane that finishes in an on-screen tab while the window is unfocused", () => {
    const a = new Attention();
    a.observe(st({ p1: "working" }), tab);
    a.observe(st({ p1: "done" }), none);
    expect([...a.unread()]).toEqual(["p1"]);
    expect(a.count()).toBe(1);
  });

  it("rings a pane that turns blocked while focused but idle", () => {
    const a = new Attention();
    a.observe(st({ p1: "working" }), tab);
    a.observe(st({ p1: "blocked" }), none);
    expect([...a.attention()]).toEqual(["p1"]);
  });

  it("keeps the marks on return with focus only and clears them on the first input", () => {
    const a = new Attention();
    a.observe(st({ p1: "working" }), tab);
    a.observe(st({ p1: "done" }), none);
    a.observe(st({ p1: "done" }), none); // focus came back, no input yet
    expect([...a.unread()]).toEqual(["p1"]);
    a.observe(st({ p1: "done" }), tab); // first input
    expect(a.unread().size).toBe(0);
  });

  it("keeps a manual mark while the pane is away and viewed afterwards (#725)", () => {
    const a = new Attention();
    a.observe(st({ p1: "done" }), tab);
    a.markUnread("p1");
    a.observe(st({ p1: "done" }), none);
    expect([...a.unread()]).toEqual(["p1"]);
  });

  it("clears a manual mark on the first input after the pane was away, as for a tab switch (#725)", () => {
    const a = new Attention();
    a.observe(st({ p1: "done" }), tab);
    a.markUnread("p1");
    a.observe(st({ p1: "done" }), tab);
    expect([...a.unread()]).toEqual(["p1"]);
    a.observe(st({ p1: "done" }), none);
    a.observe(st({ p1: "done" }), tab);
    expect(a.unread().size).toBe(0);
  });
});

describe("Attention over a connection break (#2660)", () => {
  const id = "box::p1";
  /** One snapshot of the machine `box`, fed to `a` the way the app does it. */
  const observe = (
    a: Attention,
    status: AgentStatus,
    { offline = false, viewed = none, tone = undefined as string | undefined } = {},
  ) => {
    const terminal = {
      terminal_id: "p1",
      tab_id: "t1",
      space_id: "s1",
      agent_status: status,
      agent_tone: tone,
    } as Terminal;
    const q = qualifySnapshot("box", { spaces: [], tabs: [], terminals: [terminal] }, offline);
    const panes = new Map(q.terminals.map((p) => [p.terminal_id, p]));
    const statuses = new Map([...panes].map(([key, p]) => [key, p.agent_status] as const));
    return a.observe(statuses, viewed, Date.now(), ...paneMarks(panes));
  };

  it.each(["blocked", "done", "error"] as const)(
    "does not report %s again after the machine was away",
    (status) => {
      const a = new Attention();
      observe(a, "working");
      expect(observe(a, status)).toEqual([{ paneId: id, status }]);
      expect(observe(a, status, { offline: true })).toEqual([]);
      expect(observe(a, status, { offline: true })).toEqual([]);
      expect(observe(a, status)).toEqual([]);
    },
  );

  it("reports a status that changed while the machine was away once", () => {
    const a = new Attention();
    observe(a, "working");
    expect(observe(a, "working", { offline: true })).toEqual([]);
    // The last known snapshot shows first, then the one read after the reconnect.
    expect(observe(a, "working")).toEqual([]);
    expect(observe(a, "blocked")).toEqual([{ paneId: id, status: "blocked" }]);
    expect(observe(a, "blocked")).toEqual([]);
  });

  it.each([false, true])(
    "is silent for the first snapshot of a machine (offline at first: %s)",
    (offline) => {
      const a = new Attention();
      a.observe(st({ local: "working" }), none);
      if (offline) expect(observe(a, "blocked", { offline })).toEqual([]);
      expect(observe(a, "blocked")).toEqual([]);
      expect([...a.attention()]).toEqual([id]);
    },
  );

  it("keeps the marks of an agent not looked at, and does not bring back a seen one", () => {
    const a = new Attention();
    observe(a, "working");
    observe(a, "blocked");
    observe(a, "blocked", { offline: true });
    expect([...a.attention()]).toEqual([id]);
    observe(a, "blocked", { offline: true, viewed: new Set([id]) });
    observe(a, "blocked");
    expect(a.attention().size).toBe(0);
  });

  it("does not report a warning again", () => {
    const a = new Attention();
    observe(a, "working");
    expect(observe(a, "done", { tone: "warning" })).toHaveLength(1);
    observe(a, "done", { offline: true, tone: "warning" });
    expect([...a.attention()]).toEqual([id]);
    expect(observe(a, "done", { tone: "warning" })).toEqual([]);
  });

  it("keeps the time of the last status change", () => {
    const a = new Attention();
    a.observe(st({ p1: "blocked" }), none, 1000);
    a.observe(st({ p1: "unknown" }), none, 2000, none, new Set(["p1"]));
    a.observe(st({ p1: "blocked" }), none, 3000);
    expect(a.changedAt().get("p1")).toBe(1000);
  });
});
