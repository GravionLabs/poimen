import type { PaneRow } from "../core/snapshot";
import { verifyPhrase } from "../core/verify-state";

/** Whether the pane was started by a lead through `start_agent` (#982, #1575). */
export function isWorker(row: PaneRow): boolean {
  return !!row.pane.started_by;
}

/**
 * The tooltip of a worker row (#1575): what its one line leaves out. One `Label: value` per line,
 * only for what is known; `undefined` for a pane that no lead started.
 */
export function workerTip(row: PaneRow): string | undefined {
  if (!isWorker(row)) return undefined;
  const { pane } = row;
  const harness = [row.agent, pane.model].filter(Boolean).join(" · ");
  const branch = row.branch ? (row.worktree ? `${row.branch} (worktree)` : row.branch) : undefined;
  const report = pane.report
    ? [pane.report.outcome, pane.report.summary].filter(Boolean).join(": ")
    : undefined;
  const facts: [string, string | undefined][] = [
    ["Harness", harness],
    ["Branch", branch],
    ["Directory", row.dir],
    ["Started by", row.starter],
    ["Run", pane.run],
    ["Dispatch", pane.dispatch],
    ["Report", report],
    ["Verify", verifyPhrase(pane.verify)],
  ];
  return facts
    .filter((f): f is [string, string] => !!f[1])
    .map(([label, value]) => `${label}: ${value}`)
    .join("\n");
}
