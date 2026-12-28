import { describe, expect, it } from "vitest";
import type { AgentStatus, BranchPull, Terminal, PaneRow, SpaceNode } from "../core/snapshot";
import { DEFAULT_SIDEBAR_ROWS } from "../core/sidebar-rows";
import {
  aggregateStatus,
  paneDetail,
  paneLine2,
  paneMarks,
  paneMeta,
  recordRows,
  recordsSummary,
  renderRow,
  spaceContext,
  spaceMeta,
  stateLabel,
  subline,
} from "./spaces";
import { prTooltip } from "./pr-chip";

const row = (
  over: Omit<Partial<PaneRow>, "pane"> & { pane?: Partial<Terminal> } = {},
): PaneRow => ({
  tab: "t",
  name: "claude",
  worktree: false,
  ...over,
  pane: {
    terminal_id: "w1:p1",
    tab_id: "w1:t1",
    space_id: "w1",
    agent_status: "idle",
    ...over.pane,
  },
});
const space = (rows: PaneRow[]): SpaceNode => ({
  workspace: { space_id: "w1", label: "One", number: 1, agent_status: "idle" },
  rows,
});

describe("stateLabel", () => {
  it("returns the state word, nothing for unknown", () => {
    expect(stateLabel("blocked")).toBe("blocked");
    expect(stateLabel("unknown")).toBeUndefined();
  });
});

describe("error, progress and the kind of a block (#682)", () => {
  it("labels error, a block with its kind and progress", () => {
    expect(stateLabel("error")).toBe("error");
    expect(stateLabel("blocked", { kind: "permission" })).toBe("waiting: permission");
    expect(stateLabel("blocked", { kind: "" })).toBe("blocked");
    expect(stateLabel("working", { progress: 40 })).toBe("working 40%");
    // Out of range or not whole: no progress; progress means nothing for done and idle.
    expect(stateLabel("working", { progress: 101 })).toBe("working");
    expect(stateLabel("working", { progress: 4.5 })).toBe("working");
    expect(stateLabel("done", { progress: 100 })).toBe("done");
  });

  it("shows the kind and progress of a pane in its state text", () => {
    const text = (r: PaneRow) =>
      renderRow("agent", DEFAULT_SIDEBAR_ROWS.agent, r, { worktree: false })[0]!.find(
        (s) => s.kind === "state",
      )?.text;
    expect(text(row({ pane: { agent_status: "blocked", agent_kind: "auth" } }))).toBe(
      "waiting: auth",
    );
    expect(text(row({ pane: { agent_status: "working", agent_progress: 40 } }))).toBe(
      "working 40%",
    );
    expect(text(row({ pane: { agent_status: "error" } }))).toBe("error");
  });

  it("ranks error above blocked on the space row and shows the progress there", () => {
    const failing = row({ pane: { terminal_id: "a", agent_status: "error" } });
    const blocked = row({ pane: { terminal_id: "b", agent_status: "blocked" } });
    expect(aggregateStatus(space([blocked, failing]))).toBe("error");
    const busy = space([
      row({ pane: { terminal_id: "a", agent_status: "working", agent_progress: 60 } }),
      row({ pane: { terminal_id: "b", agent_status: "idle" } }),
    ]);
    const line = renderRow("workspace", DEFAULT_SIDEBAR_ROWS.workspace, busy, spaceContext(busy));
    expect(line[0]!.find((s) => s.kind === "state")?.text).toBe("working 60%");
  });
});

describe("the verify of a done pane", () => {
  const lines = [[{ token: "state_icon" }, { token: "name" }, { token: "state_text" }]];
  const render = (pane: Partial<Terminal>) => {
    const r = row({ pane });
    return renderRow("agent", lines, r, spaceContext(space([r])))[0];
  };

  it("is in the state text and marks the dot when it failed", () => {
    const failed = render({ agent_status: "done", verify: { status: "failed" } });
    expect(failed.map((s) => s.text)).toContain("done, verify failed");
    expect(failed[0].warning).toBe(true);
    const passed = render({ agent_status: "done", verify: { status: "passed" } });
    expect(passed.map((s) => s.text)).toContain("done, verify passed");
    expect(passed[0].warning).toBeFalsy();
  });

  it("is not shown for another status", () => {
    const working = render({ agent_status: "working", verify: { status: "failed" } });
    expect(working.map((s) => s.text)).toContain("working");
    expect(working[0].warning).toBeFalsy();
  });
});

describe("paneDetail and subline", () => {
  it("prefers the deliver_step token over the terminal title", () => {
    const r = row({
      name: "Fix login",
      agent: "claude",
      pane: { tokens: { deliver_step: "review" }, terminal_title_stripped: "title" },
    });
    expect(paneDetail(r)).toBe("review");
    expect(subline(r)).toBe("claude · review");
  });

  it.each<[Record<string, string>, string]>([
    [{ step: "review" }, "review"],
    [{ deliver_step: "build" }, "build"],
    [{ step: "review", deliver_step: "build" }, "review"],
    [{ step: " ", deliver_step: "build" }, "build"],
  ])("shows the step of %o in the title and both layout tokens", (tokens, step) => {
    const r = row({ agent: "claude", pane: { tokens, terminal_title_stripped: "title" } });
    expect(paneDetail(r)).toBe(step);
    for (const token of ["title", "$step", "$deliver_step"]) {
      const [line] = renderRow("agent", [[{ token }]], r, spaceContext(space([r])));
      expect(line!.map((s) => s.text)).toEqual([step]);
    }
  });

  it("falls back to the title and handles plain terminals", () => {
    expect(
      subline(row({ name: "other", agent: "codex", pane: { terminal_title_stripped: "fix bug" } })),
    ).toBe("codex · fix bug");
    expect(subline(row())).toBe("");
    expect(subline(row({ pane: { terminal_title_stripped: "jkaufmann@M01:~/a/b" } }))).toBe("");
  });
});

describe("subline never repeats the name", () => {
  it("drops the title when it is the bold name", () => {
    const r = row({
      name: "Projektstand",
      agent: "claude",
      pane: { terminal_title_stripped: "Projektstand" },
    });
    expect(subline(r)).toBe("claude");
  });

  it("keeps a step next to the kind while the title is the name", () => {
    const r = row({
      name: "Projektstand",
      agent: "claude",
      pane: { tokens: { deliver_step: "review" }, terminal_title_stripped: "Projektstand" },
    });
    expect(subline(r)).toBe("claude · review");
  });

  it("ignores case and whitespace differences against the name", () => {
    const r = row({
      name: "Projektstand",
      agent: "Claude",
      pane: { terminal_title_stripped: "  projektstand " },
    });
    expect(subline(r)).toBe("Claude");
    expect(subline(row({ name: "claude  code", agent: "Claude Code" }))).toBe("");
  });

  it("shows the kind once when the title repeats it", () => {
    const r = row({ name: "Fix", agent: "claude", pane: { terminal_title_stripped: "claude" } });
    expect(subline(r)).toBe("claude");
    const upper = row({
      name: "Fix",
      agent: "claude",
      pane: { terminal_title_stripped: "Claude" },
    });
    expect(subline(upper)).toBe("claude");
  });

  it("is empty when the name is the kind and nothing else is new", () => {
    expect(subline(row({ name: "claude", agent: "claude" }))).toBe("");
  });
});

describe("paneMarks", () => {
  const open = new Set(["a", "b"]);
  it("marks the active pane and the open ones apart", () => {
    expect(paneMarks("a", open, "a")).toEqual({ open: true, active: true });
    expect(paneMarks("b", open, "a")).toEqual({ open: true, active: false });
    expect(paneMarks("c", open, "a")).toEqual({ open: false, active: false });
  });

  it("has no active pane without an active tab", () => {
    expect(paneMarks("a", open, null)).toEqual({ open: true, active: false });
  });
});

describe("spaceContext, spaceMeta and paneMeta", () => {
  const a = row({ dir: "/a/b/c", branch: "main" });
  const b = row({ dir: "/a/b/c", branch: "main" });

  it("shows shared branch and path on the workspace, not on the panes", () => {
    const ctx = spaceContext(space([a, b]));
    expect(spaceMeta(ctx)).toBe("main · …/b/c");
    expect(paneMeta(a, ctx)).toBe("");
  });

  it("shows what differs on the pane", () => {
    const c = row({ dir: "/a/b/d", branch: "feat", worktree: true });
    const ctx = spaceContext(space([a, c]));
    expect(spaceMeta(ctx)).toBe("");
    expect(paneMeta(c, ctx)).toBe("wt feat · …/b/d");
  });

  it("is empty for a space without rows", () => {
    expect(spaceMeta(spaceContext(space([])))).toBe("");
  });
});

describe("paneLine2", () => {
  it("is one line: agent, title, then only a differing branch or path", () => {
    const a = row({ name: "Fix", agent: "claude", dir: "/a/b/c", branch: "main" });
    const c = row({
      name: "Other",
      agent: "codex",
      dir: "/a/b/c",
      branch: "feat",
      pane: { terminal_title_stripped: "fix" },
    });
    const ctx = spaceContext(space([a, a, row({ dir: "/a/b/c", branch: "main" })]));
    expect(paneLine2(a, ctx)).toBe("claude");
    expect(paneLine2(c, ctx)).toBe("codex · fix · feat");
    expect(paneLine2(row({ dir: "/a/b/c", branch: "main" }), ctx)).toBe("");
  });
});

describe("aggregateStatus", () => {
  const withStatuses = (ws: AgentStatus, ...panes: AgentStatus[]): SpaceNode => ({
    workspace: { space_id: "w1", label: "One", number: 1, agent_status: ws },
    rows: panes.map((s) => row({ pane: { agent_status: s } })),
  });

  it("ranks blocked > working > done > idle > unknown", () => {
    expect(aggregateStatus(withStatuses("unknown", "idle", "blocked", "working"))).toBe("blocked");
    expect(aggregateStatus(withStatuses("unknown", "done", "working"))).toBe("working");
    expect(aggregateStatus(withStatuses("unknown", "idle", "done"))).toBe("done");
    expect(aggregateStatus(withStatuses("unknown", "unknown", "idle"))).toBe("idle");
  });

  it("keeps herdr's value when it is higher or there are no panes", () => {
    expect(aggregateStatus(withStatuses("working"))).toBe("working");
    expect(aggregateStatus(withStatuses("working", "idle"))).toBe("working");
    expect(aggregateStatus(withStatuses("unknown"))).toBe("unknown");
  });
});

describe("renderRow", () => {
  const texts = (lines: ReturnType<typeof renderRow>) =>
    lines.map((l) => l.filter((s) => s.kind !== "dot").map((s) => s.text));
  const a = row({ dir: "/a/b/c", branch: "main" });
  const ctx = spaceContext(space([a, a]));

  it("renders the default layouts like the former subline, paneMeta and spaceMeta", () => {
    const c = row({
      name: "Other",
      agent: "codex",
      dir: "/a/b/c",
      branch: "feat",
      pane: { terminal_title_stripped: "fix", agent_status: "working" },
    });
    expect(texts(renderRow("agent", DEFAULT_SIDEBAR_ROWS.agent, c, ctx))).toEqual([
      ["Other", "working"],
      ["codex", "fix", "feat"],
    ]);
    expect(
      texts(renderRow("workspace", DEFAULT_SIDEBAR_ROWS.workspace, space([a, a]), ctx)),
    ).toEqual([
      ["One", "idle"],
      ["main", "…/b/c"],
    ]);
  });

  it("skips empty values, repeats of the name or an earlier value, and empty lines", () => {
    const r = row({ name: "claude", agent: "Claude", pane: { terminal_title_stripped: "t" } });
    const lines = [[{ token: "agent" }, { token: "title" }, { token: "tab" }], [{ token: "dir" }]];
    expect(texts(renderRow("agent", lines, r, ctx))).toEqual([["t"]]);
    const dup = row({ name: "x", agent: "t", tab: "T", pane: { terminal_title_stripped: "t" } });
    expect(texts(renderRow("agent", lines, dup, ctx))).toEqual([["t"]]);
  });

  it("shows branch and dir on a pane only when they differ from the workspace", () => {
    const c = row({ dir: "/a/b/d", branch: "feat", worktree: true });
    const mixed = spaceContext(space([a, c]));
    const lines = [[{ token: "branch" }, { token: "dir" }]];
    expect(texts(renderRow("terminal", lines, c, mixed))).toEqual([["wt feat", "…/b/d"]]);
    expect(texts(renderRow("terminal", lines, a, ctx))).toEqual([]);
  });

  describe("dirty and sync", () => {
    const lines = [[{ token: "dirty" }, { token: "sync" }]];
    const ws = (r: ReturnType<typeof row>) => {
      const sp = space([r, r]);
      return texts(renderRow("workspace", lines, sp, spaceContext(sp)));
    };

    it("renders the count and the arrows on the workspace row", () => {
      expect(ws(row({ dirty: 3, ahead: 2, behind: 1 }))).toEqual([["●3", "↑2 ↓1"]]);
      expect(ws(row({ dirty: 1, ahead: 0, behind: 4 }))).toEqual([["●1", "↓4"]]);
      expect(ws(row({ ahead: 5, behind: 0 }))).toEqual([["↑5"]]);
    });

    it("renders nothing when clean, even, without upstream or unknown", () => {
      expect(ws(row({ dirty: 0, ahead: 0, behind: 0 }))).toEqual([]);
      expect(ws(row({}))).toEqual([]);
    });

    it("puts name and state in the first line and branch, path, dirty and sync in the second of the default layout", () => {
      const r = row({ dir: "/a/b/c", branch: "main", dirty: 2, ahead: 1, behind: 0 });
      const sp = space([r, r]);
      expect(
        texts(renderRow("workspace", DEFAULT_SIDEBAR_ROWS.workspace, sp, spaceContext(sp))),
      ).toEqual([
        ["One", "idle"],
        ["main", "…/b/c", "●2", "↑1"],
      ]);
    });

    it("shows a pane value only when it differs from the workspace", () => {
      const clean = row({ dirty: 0 });
      const dirty = row({ dirty: 2, ahead: 1 });
      const mixed = spaceContext(space([clean, dirty]));
      expect(texts(renderRow("terminal", lines, dirty, mixed))).toEqual([["●2", "↑1"]]);
      expect(texts(renderRow("terminal", lines, clean, mixed))).toEqual([]);
      const same = spaceContext(space([dirty, dirty]));
      expect(texts(renderRow("terminal", lines, dirty, same))).toEqual([]);
    });
  });

  describe("base branch", () => {
    const lines = [[{ token: "branch" }, { token: "dirty" }, { token: "sync" }]];
    const ws = (rows: PaneRow[], showBase?: boolean) => {
      const sp = space(rows);
      return texts(renderRow("workspace", lines, sp, spaceContext(sp, showBase)));
    };
    const base = row({ dir: "/a/b/c", branch: "main", onBase: true, dirty: 2, ahead: 1 });

    it("hides the branch on the base branch but keeps dirty and sync", () => {
      expect(ws([base, base])).toEqual([["●2", "↑1"]]);
    });

    it("shows it again with showBaseBranch", () => {
      expect(ws([base, base], true)).toEqual([["main", "●2", "↑1"]]);
    });

    it("shows other branches, a detached HEAD stays empty and a worktree keeps its prefix", () => {
      const feat = row({ dir: "/a/b/c", branch: "feat/x", onBase: false });
      expect(ws([feat, feat])).toEqual([["feat/x"]]);
      const wt = row({ dir: "/a/b/c", branch: "feat/x", worktree: true });
      expect(ws([wt, wt])).toEqual([["wt feat/x"]]);
      expect(ws([row({ dir: "/a/b/c" })])).toEqual([]);
    });

    it("keeps the token of a linked worktree on the base branch", () => {
      const wt = row({ dir: "/a/b/c", branch: "main", worktree: true, onBase: true });
      expect(ws([wt, wt])).toEqual([["wt main"]]);
    });

    it("leaves the pane rule unchanged", () => {
      const feat = row({ dir: "/a/b/c", branch: "feat/x" });
      const sp = space([base, feat]);
      expect(texts(renderRow("terminal", lines, feat, spaceContext(sp)))).toEqual([["feat/x"]]);
    });

    it("keeps the branch in the space overview", () => {
      expect(spaceMeta(spaceContext(space([base, base])))).toBe("main · …/b/c");
    });
  });

  describe("pr", () => {
    const pull = (over: Partial<BranchPull> = {}): BranchPull => ({
      number: 123,
      title: "Add the thing",
      url: "https://github.com/o/r/pull/123",
      state: "open",
      isDraft: false,
      checks: { state: "passing", passed: 4, failed: 0, pending: 0 },
      ...over,
    });
    const lines = [[{ token: "pr" }]];
    const ws = (r: PaneRow) => {
      const sp = space([r, r]);
      return renderRow("workspace", lines, sp, spaceContext(sp)).map((l) =>
        l.filter((s) => s.kind !== "dot"),
      );
    };
    const checks = (state: BranchPull["checks"]["state"]) =>
      pull({ checks: { state, passed: 1, failed: 1, pending: 1 } });

    const chip = (pr: BranchPull) => ws(row({ pr }))[0][0].pull;

    it.each([
      ["open", {}, "pullRequest"],
      ["draft", { isDraft: true }, "pullRequestDraft"],
      ["merged", { state: "merged" }, "merge"],
      ["merged", { state: "merged", isDraft: true }, "merge"],
      ["closed", { state: "closed" }, "pullRequestClosed"],
      ["closed", { state: "closed", isDraft: true }, "pullRequestClosed"],
    ] as const)("maps a %s pull request to its icon (#1431)", (state, over, icon) => {
      const [[seg]] = ws(row({ pr: pull(over) }));
      expect(seg.text).toBe("#123");
      expect(seg.pull).toMatchObject({ state, icon });
    });

    it.each([
      ["passing", "checkPassed"],
      ["failing", "checkFailed"],
      ["pending", "checkPending"],
    ] as const)(
      "carries %s checks as icon, tint and in the accessible name",
      (state, checksIcon) => {
        expect(chip(checks(state))).toMatchObject({
          checks: state,
          checksIcon,
          label: `Open pull request: #123, open, checks ${state}`,
        });
      },
    );

    it("names no checks without any", () => {
      expect(chip(checks("none"))).toMatchObject({
        checksIcon: null,
        label: "Open pull request: #123, open",
      });
    });

    it("carries the url and a tooltip with title, state and checks", () => {
      const [[seg]] = ws(
        row({ pr: pull({ checks: { state: "failing", passed: 3, failed: 1, pending: 2 } }) }),
      );
      expect(seg.url).toBe("https://github.com/o/r/pull/123");
      expect(seg.tip).toBe(
        "#123 Add the thing (open)\nChecks: failing (3 passed, 1 failed, 2 pending)",
      );
      expect(
        prTooltip(
          pull({ state: "closed", checks: { state: "none", passed: 0, failed: 0, pending: 0 } }),
        ),
      ).toBe("#123 Add the thing (closed)");
    });

    it("dims a draft and leaves others alone", () => {
      expect(ws(row({ pr: pull({ isDraft: true }) }))[0][0].dim).toBe(true);
      expect(ws(row({ pr: pull() }))[0][0].dim).toBe(false);
    });

    it("renders nothing without a pull request", () => {
      expect(ws(row({}))).toEqual([]);
    });

    it("shows a pane value only when its pull request differs from the workspace", () => {
      const a = row({ pr: pull() });
      const b = row({ pr: pull({ number: 9, url: "https://github.com/o/r/pull/9" }) });
      const mixed = spaceContext(space([a, b]));
      expect(mixed.pr).toBeUndefined();
      expect(renderRow("terminal", lines, b, mixed)[0].map((s) => s.text)).toEqual(["#9"]);
      const same = spaceContext(space([a, a]));
      expect(renderRow("terminal", lines, a, same)).toEqual([]);
    });
  });

  it("shows a hibernated terminal as hibernated (#904)", () => {
    const r = row({ pane: { hibernated: true, agent_status: "unknown" } });
    const [line] = renderRow(
      "terminal",
      [[{ token: "state_icon" }, { token: "name" }, { token: "state_text" }]],
      r,
      spaceContext(space([r])),
    );
    expect(line.find((s) => s.kind === "state")?.text).toBe("hibernated");
  });

  it("shows an ended terminal with a session to resume as ended, can resume (#1232)", () => {
    const r = row({ pane: { hibernated: true, ended: true, agent_status: "unknown" } });
    const [line] = renderRow(
      "terminal",
      [[{ token: "state_icon" }, { token: "name" }, { token: "state_text" }]],
      r,
      spaceContext(space([r])),
    );
    expect(line.find((s) => s.kind === "state")?.text).toBe("ended, can resume");
  });

  it("renders herdr tokens, tab, emphasis, the status classes data and separators", () => {
    const r = row({ tab: "build", pane: { tokens: { deliver_step: " review ", x: "" } } });
    const [line] = renderRow(
      "terminal",
      [
        [
          { token: "state_icon" },
          { token: "$deliver_step", bold: true },
          { token: "$x" },
          { token: "tab", dim: true },
        ],
      ],
      r,
      ctx,
    );
    expect(line.map((s) => [s.kind, s.text, s.bold, s.dim, s.sep, s.status])).toEqual([
      ["dot", "", false, false, false, "idle"],
      ["text", "review", true, false, false, "idle"],
      ["text", "build", false, true, true, "idle"],
    ]);
  });

  it("gives a workspace the aggregate status and no pane-only values", () => {
    const sp = space([row({ pane: { agent_status: "blocked" } })]);
    const [line] = renderRow(
      "workspace",
      [[{ token: "state_icon" }, { token: "state_text" }, { token: "agent" }, { token: "$k" }]],
      sp,
      spaceContext(sp),
    );
    expect(line.map((s) => [s.kind, s.text, s.status])).toEqual([
      ["dot", "", "blocked"],
      ["state", "blocked", "blocked"],
    ]);
  });
});

describe("worktree member row", () => {
  it("drops the wt prefix of the branch token on a member and keeps it otherwise", () => {
    const r = row({ branch: "feat/x", worktree: true, dir: "/wt" });
    const head = space([r]);
    const member = { ...space([r]), parent: "w0" };
    const text = (sp: SpaceNode) =>
      renderRow("workspace", [[{ token: "branch" }]], sp, spaceContext(sp))
        .flat()
        .map((s) => s.text);
    expect(text(head)).toEqual(["wt feat/x"]);
    expect(text(member)).toEqual(["feat/x"]);
  });
});

describe("child records (#684)", () => {
  const pane = (records: NonNullable<Terminal["records"]>): Terminal =>
    row({ pane: { records } }).pane;

  it("lists records by id with depth, name, state and message", () => {
    const rows = recordRows(
      pane([
        { id: "run/b", status: "blocked", kind: "permission", message: "Allow?" },
        { id: "run", status: "working", progress: 30 },
        { id: "run/a", status: "done", title: "Issue A", message: "issue a" },
      ]),
    );
    expect(rows.map((r) => [r.id, r.depth, r.name, r.state, r.message])).toEqual([
      ["run", 0, "run", "working 30%", undefined],
      ["run/a", 1, "Issue A", "done", undefined],
      ["run/b", 1, "b", "waiting: permission", "Allow?"],
    ]);
  });

  it("summarizes many records by their urgent statuses", () => {
    const records = [
      { id: "a", status: "error" },
      { id: "b", status: "working" },
      { id: "c", status: "working" },
      { id: "d", status: "done" },
      { id: "e", status: "blocked" },
    ] as const;
    expect(recordsSummary([...records])).toBe("5 records · 1 error · 1 blocked · 2 working");
  });

  it("has no rows without records", () => {
    expect(recordRows(pane([]))).toEqual([]);
  });
});

describe("DEFAULT_SIDEBAR_ROWS (#1075, #1111)", () => {
  it("has the card lines as the workspace default", () => {
    expect(DEFAULT_SIDEBAR_ROWS.workspace.map((l) => l.map((t) => t.token))).toEqual([
      ["state_icon", "name", "state_text"],
      ["branch", "dir", "dirty", "sync", "issue", "pr", "memory", "cpu"],
    ]);
  });
});

describe("a paused agent (#1512)", () => {
  const lines = [[{ token: "state_icon" }, { token: "name" }, { token: "state_text" }]];
  const render = (pane: Partial<Terminal>) => {
    const r = row({ pane: { agent_status: "working", ...pane } });
    return renderRow("agent", lines, r, spaceContext(space([r])))[0];
  };

  it("reads paused and does not spin", () => {
    const [dot, , state] = render({ paused: { window: "five_hour" } });
    expect(dot).toMatchObject({ kind: "dot", paused: true });
    expect(state.text).toBe("paused");
  });

  it("reads as working again without the mark", () => {
    const [dot, , state] = render({});
    expect(dot.paused).toBeUndefined();
    expect(state.text).toBe("working");
  });
});
