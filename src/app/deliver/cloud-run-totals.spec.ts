import { describe, expect, it } from "vitest";
import type { CloudRun, RunDetail } from "./cloud-runs";
import { periodStart, runsInPeriod, startedInPeriod, workflowTotals } from "./cloud-run-totals";

const HOUR = 60 * 60 * 1000;
const NOW = Date.parse("2026-12-17T12:00:00Z");

/** A run that started `hoursAgo` before NOW; `detail` null is a run still going. */
function run(
  id: number,
  workflow: string,
  hoursAgo: number,
  detail: Partial<RunDetail> | null = {},
): CloudRun {
  return {
    id,
    attempt: 1,
    workflow,
    engine: null,
    event: "schedule",
    actor: "octocat",
    state: "success",
    startedAt: new Date(NOW - hoursAgo * HOUR).toISOString(),
    durationSecs: 60,
    url: `https://github.com/o/r/actions/runs/${id}`,
    detail:
      detail === null
        ? null
        : { tokens: null, aiCredits: null, created: [], staged: false, preview: null, ...detail },
  };
}

describe("periodStart", () => {
  it("is the chosen length before now", () => {
    expect(periodStart("day", NOW)).toBe(NOW - 24 * HOUR);
    expect(periodStart("week", NOW)).toBe(NOW - 7 * 24 * HOUR);
    expect(periodStart("month", NOW)).toBe(NOW - 30 * 24 * HOUR);
  });
});

describe("startedInPeriod", () => {
  it("includes a run that started exactly at the start and excludes one a millisecond older", () => {
    expect(startedInPeriod(run(1, "triage", 24), "day", NOW)).toBe(true);
    const older = {
      ...run(2, "triage", 0),
      startedAt: new Date(NOW - 24 * HOUR - 1).toISOString(),
    };
    expect(startedInPeriod(older, "day", NOW)).toBe(false);
  });

  it("excludes a run that starts after now and one without a valid start", () => {
    expect(startedInPeriod(run(1, "triage", -1), "week", NOW)).toBe(false);
    expect(startedInPeriod({ ...run(2, "triage", 1), startedAt: "" }, "week", NOW)).toBe(false);
  });

  it("keeps the runs of the period in their order", () => {
    const runs = [run(1, "a", 1), run(2, "a", 30), run(3, "a", 800)];
    expect(runsInPeriod(runs, "month", NOW).map((r) => r.id)).toEqual([1, 2]);
    expect(runsInPeriod(runs, "day", NOW).map((r) => r.id)).toEqual([1]);
  });
});

describe("workflowTotals", () => {
  it("sums tokens and AI credits per workflow over the runs that started in the period", () => {
    const totals = workflowTotals(
      [
        run(1, "triage", 1, { tokens: 1000, aiCredits: 1.5 }),
        run(2, "triage", 2, { tokens: 500, aiCredits: 0.5 }),
        run(3, "triage", 200, { tokens: 9000, aiCredits: 9 }),
        run(4, "report", 3, { tokens: 200, aiCredits: 0.25 }),
      ],
      "week",
      NOW,
    );
    expect(totals).toEqual([
      { workflow: "report", runs: 1, tokens: 200, aiCredits: 0.25, withoutCost: 0 },
      { workflow: "triage", runs: 2, tokens: 1500, aiCredits: 2, withoutCost: 0 },
    ]);
  });

  it("counts a run without cost data as a run and never as 0", () => {
    const totals = workflowTotals(
      [
        run(1, "triage", 1, null),
        run(2, "triage", 2, { tokens: null, aiCredits: null }),
        run(3, "report", 3, { tokens: null, aiCredits: null }),
      ],
      "week",
      NOW,
    );
    expect(totals).toEqual([
      { workflow: "report", runs: 1, tokens: null, aiCredits: null, withoutCost: 1 },
      { workflow: "triage", runs: 2, tokens: null, aiCredits: null, withoutCost: 2 },
    ]);
  });

  it("sums what a run reports and counts the others as without cost data", () => {
    const totals = workflowTotals(
      [run(1, "triage", 1, { tokens: 1000, aiCredits: null }), run(2, "triage", 2, null)],
      "day",
      NOW,
    );
    expect(totals).toEqual([
      { workflow: "triage", runs: 2, tokens: 1000, aiCredits: null, withoutCost: 2 },
    ]);
  });

  it("names a run that reports tokens but no AI credits, so a credit sum is never silently low", () => {
    const totals = workflowTotals(
      [
        run(1, "triage", 1, { tokens: 1000, aiCredits: null }),
        run(2, "triage", 2, { tokens: 500, aiCredits: 0.5 }),
      ],
      "day",
      NOW,
    );
    expect(totals).toEqual([
      { workflow: "triage", runs: 2, tokens: 1500, aiCredits: 0.5, withoutCost: 1 },
    ]);
  });

  it("has no totals without a run in the period", () => {
    expect(workflowTotals([run(1, "triage", 48)], "day", NOW)).toEqual([]);
    expect(workflowTotals([], "month", NOW)).toEqual([]);
  });
});
