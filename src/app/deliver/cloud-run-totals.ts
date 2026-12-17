import type { CloudRun } from "./cloud-runs";

/** The periods the cloud runs can be summed over (the Runs view's chooser). */
export const CLOUD_PERIODS = [
  { id: "day", label: "24 h", hours: 24 },
  { id: "week", label: "7 days", hours: 24 * 7 },
  { id: "month", label: "30 days", hours: 24 * 30 },
] as const;

export type CloudPeriod = (typeof CLOUD_PERIODS)[number]["id"];

export const DEFAULT_CLOUD_PERIOD: CloudPeriod = "week";

/** The sums of one gh-aw workflow over the runs that started in a period. */
export interface WorkflowTotals {
  workflow: string;
  runs: number;
  /** Summed over the runs that report tokens; null when none does. */
  tokens: number | null;
  /** Summed over the runs that report AI credits; null when none does. */
  aiCredits: number | null;
  /** Runs that report no AI credits (the cost), counted as runs and never as 0. */
  withoutCost: number;
}

/** The start of a period in epoch milliseconds, `now` minus its length. */
export function periodStart(period: CloudPeriod, now: number): number {
  const hours = CLOUD_PERIODS.find((p) => p.id === period)!.hours;
  return now - hours * 60 * 60 * 1000;
}

/** Whether a run started within the period that ends at `now`. */
export function startedInPeriod(run: CloudRun, period: CloudPeriod, now: number): boolean {
  const started = Date.parse(run.startedAt);
  return !Number.isNaN(started) && started >= periodStart(period, now) && started <= now;
}

/** The runs of a period, newest first as they came. */
export function runsInPeriod(
  runs: readonly CloudRun[],
  period: CloudPeriod,
  now: number,
): CloudRun[] {
  return runs.filter((run) => startedInPeriod(run, period, now));
}

/**
 * The totals per workflow of the runs that started in the period, by workflow name. A run without
 * a reported cost (no AI credits) is counted as a run and in `withoutCost`; it adds to no credit sum.
 */
export function workflowTotals(
  runs: readonly CloudRun[],
  period: CloudPeriod,
  now: number,
): WorkflowTotals[] {
  const byName = new Map<string, WorkflowTotals>();
  for (const run of runsInPeriod(runs, period, now)) {
    const total = byName.get(run.workflow) ?? {
      workflow: run.workflow,
      runs: 0,
      tokens: null,
      aiCredits: null,
      withoutCost: 0,
    };
    const detail = run.detail;
    total.runs += 1;
    if (detail?.tokens != null) total.tokens = (total.tokens ?? 0) + detail.tokens;
    if (detail?.aiCredits != null) total.aiCredits = (total.aiCredits ?? 0) + detail.aiCredits;
    if (detail?.aiCredits == null) total.withoutCost += 1;
    byName.set(run.workflow, total);
  }
  return [...byName.values()].sort((a, b) => a.workflow.localeCompare(b.workflow));
}
