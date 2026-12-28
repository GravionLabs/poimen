import { describe, expect, it } from "vitest";
import { buildSpaces, type Snapshot, type Terminal } from "../core/snapshot";
import { DEFAULT_SIDEBAR_ROWS } from "../core/sidebar-rows";
import { renderRow, rowType, spaceContext } from "./spaces";
import { workerTip } from "./worker-tip";

const pane = (id: string, space: string, extra: Partial<Terminal> = {}): Terminal => ({
  terminal_id: id,
  tab_id: `tab-${id}`,
  space_id: space,
  agent_status: "working",
  agent: "claude",
  label: id,
  cwd: "/work/api",
  ...extra,
});

function snapshot(terminals: Terminal[]): Snapshot {
  return {
    spaces: [{ space_id: "s1", label: "api", number: 1, agent_status: "idle" }],
    tabs: terminals.map((t, i) => ({
      tab_id: t.tab_id,
      space_id: t.space_id,
      label: t.label ?? t.terminal_id,
      number: i + 1,
      agent_status: "idle" as const,
    })),
    terminals,
  } as unknown as Snapshot;
}

function rowsOf(terminals: Terminal[]) {
  const [node] = buildSpaces(snapshot(terminals), new Map());
  return node;
}

const texts = (lines: ReturnType<typeof renderRow>) => lines.map((l) => l.map((s) => s.text));

describe("a worker pane shows one line (#1575)", () => {
  const worker = pane("w1", "s1", {
    label: "#23 review 1",
    started_by: "lead",
    model: "opus",
    run: "run-9",
    dispatch: "d-3",
    report: { outcome: "succeeded", summary: "all green" },
  });

  it("renders only the header line: name and state", () => {
    const node = rowsOf([pane("lead", "s1"), worker]);
    const row = node.rows.find((r) => r.pane.terminal_id === "w1")!;
    const lines = renderRow(
      rowType(row),
      DEFAULT_SIDEBAR_ROWS[rowType(row)],
      row,
      spaceContext(node),
    );
    expect(lines).toHaveLength(1);
    expect(texts(lines)[0]).toContain("#23 review 1");
  });

  it("keeps the details line of a pane no lead started", () => {
    const node = rowsOf([pane("lead", "s1", { agent: "claude" }), worker]);
    const row = node.rows.find((r) => r.pane.terminal_id === "lead")!;
    const lines = renderRow(
      rowType(row),
      DEFAULT_SIDEBAR_ROWS[rowType(row)],
      row,
      spaceContext(node),
    );
    expect(lines).toHaveLength(2);
    expect(workerTip(row)).toBeUndefined();
  });

  it("lists the rest in the tooltip", () => {
    const node = rowsOf([pane("lead", "s1", { label: "lead 1" }), worker]);
    const row = node.rows.find((r) => r.pane.terminal_id === "w1")!;
    row.branch = "feat/23";
    row.worktree = true;
    row.dir = "/work/api/.worktrees/feat-23";
    expect(workerTip(row)).toBe(
      [
        "Harness: claude · opus",
        "Branch: feat/23 (worktree)",
        "Directory: /work/api/.worktrees/feat-23",
        "Started by: lead 1",
        "Run: run-9",
        "Dispatch: d-3",
        "Report: succeeded: all green",
      ].join("\n"),
    );
  });

  it("names the verify after the report", () => {
    const node = rowsOf([
      pane("w3", "s1", {
        started_by: "gone",
        report: { outcome: "succeeded", summary: "ok" },
        verify: { status: "failed", exit_code: 3 },
      }),
    ]);
    expect(workerTip(node.rows[0])).toContain(
      "Report: succeeded: ok\nVerify: verify failed (exit 3)",
    );
  });

  it("leaves out what is not known and names a starter that is gone by its id", () => {
    const node = rowsOf([pane("w2", "s1", { started_by: "gone", agent: undefined })]);
    expect(workerTip(node.rows[0])).toBe("Directory: /work/api\nStarted by: gone");
  });
});
