import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";
import { parseStatus, type DeliverStatus } from "../deliver/deliver-status";
import { RUN_NODE_ID, buildRunFlow, runFlowDuration } from "./run-flow";

const load = (raw: unknown): DeliverStatus => {
  const status = parseStatus(raw);
  if (typeof status === "string") throw new Error(status);
  return status;
};
const fixture = JSON.parse(readFileSync("src/app/core/fixtures/deliver-run.json", "utf8"));
const NOW = Date.parse("2026-12-05T10:15:30.000Z");

describe("buildRunFlow", () => {
  const flow = buildRunFlow(load(fixture), "/repo", NOW, "1.2M tokens");
  const byId = (id: string) => flow.nodes.find((n) => n.id === id)!;

  it("has the run as root with its title, state and tokens", () => {
    const root = byId(RUN_NODE_ID);
    expect(root).toMatchObject({
      kind: "run",
      title: "M020",
      label: "running",
      detail: "1.2M tokens",
    });
    expect(root.running).toBe(true);
  });

  it("has a node per task with its outcome", () => {
    const tasks = flow.nodes.filter((n) => n.kind === "task");
    expect(tasks.map((t) => [t.title, t.label, t.tone])).toEqual([
      ["feat(flow): a PBI", "merged", "success"],
      ["fix(x): another PBI", "set aside: needs a decision", "warning"],
      ["chore(y): waiting PBI", "running", "neutral"],
    ]);
    expect(flow.edges.filter((e) => e.from === RUN_NODE_ID)).toHaveLength(3);
  });

  it("chains the steps of a task in order, a fix round as its own nodes", () => {
    const steps = flow.nodes.filter((n) => n.kind === "step");
    const first = steps.slice(0, 6);
    expect(first.map((s) => s.title)).toEqual([
      "implement",
      "review",
      "fix",
      "review",
      "checks",
      "merge",
    ]);
    expect(first[1]).toMatchObject({ tone: "warning", label: "failed" });
    const path = ["task:issue-1632", ...first.map((s) => s.id)];
    for (let i = 1; i < path.length; i++)
      expect(flow.edges).toContainEqual(
        expect.objectContaining({ from: path[i - 1], to: path[i] }),
      );
  });

  it("marks only the open step of a running task as running", () => {
    const running = flow.nodes.filter((n) => n.kind === "step" && n.running);
    expect(running.map((s) => s.title)).toEqual(["implement"]);
    expect(running[0]!.id).toContain("issue-1650");
    expect(runFlowDuration(running[0]!, NOW)).toBe(NOW - Date.parse("2026-12-05T10:15:11.000Z"));
  });

  it("measures a finished step from its events", () => {
    const step = flow.nodes.find((n) => n.kind === "step")!;
    expect(runFlowDuration(step, NOW)).toBe(294_000);
  });

  it("stops running nodes when the run finished", () => {
    const done = buildRunFlow(
      load({ ...fixture, status: "finished", outcome: "succeeded" }),
      "/repo",
      NOW,
    );
    expect(done.nodes.some((n) => n.running)).toBe(false);
    expect(done.nodes[0]!.label).toBe("succeeded");
  });

  it("maps a run of another profile with other step names and no subject", () => {
    const other = buildRunFlow(
      load({
        ...fixture,
        subject: undefined,
        host: {},
        events: [
          {
            type: "task.started",
            tone: "neutral",
            task: "a",
            ts: "2026-12-05T10:00:00.000Z",
          },
          {
            type: "step.started",
            tone: "neutral",
            task: "a",
            step: "lint",
            ts: "2026-12-05T10:00:01.000Z",
          },
          {
            type: "step.finished",
            tone: "danger",
            task: "a",
            step: "lint",
            outcome: "failed",
            ts: "2026-12-05T10:00:02.000Z",
          },
          {
            type: "task.finished",
            tone: "danger",
            task: "a",
            outcome: "failed",
            ts: "2026-12-05T10:00:03.000Z",
          },
        ],
      }),
      "/work/repo",
      NOW,
    );
    expect(other.nodes.map((n) => [n.kind, n.title, n.tone])).toEqual([
      ["run", expect.stringContaining("repo"), "info"],
      ["task", "a", "danger"],
      ["step", "lint", "danger"],
    ]);
  });

  it("ignores events of an unknown task", () => {
    const odd = buildRunFlow(
      load({
        ...fixture,
        events: [{ type: "step.started", tone: "neutral", task: "x", step: "s" }],
      }),
      "/repo",
      NOW,
    );
    expect(odd.nodes).toHaveLength(1);
  });
});
