// Pull requests grouped by repository and the keyboard range of the table (kept out of pulls.ts).

import type { PullRow } from "./pulls";

/** The pull requests of one repository, in the group view. */
export interface PullGroup {
  repo: string;
  root: string;
  rows: PullRow[];
  /** The rows are hidden; the heading stays (#1829). */
  collapsed: boolean;
}

/** Rows grouped by repository in first-seen order. */
export function groupPulls(rows: readonly PullRow[]): PullGroup[] {
  const groups = new Map<string, PullGroup>();
  for (const r of rows) {
    const g = groups.get(r.root) ?? { repo: r.repo, root: r.root, rows: [], collapsed: false };
    g.rows.push(r);
    groups.set(r.root, g);
  }
  return [...groups.values()];
}

/** The keys between `from` and `to` (both included) in list order; just `to` without an anchor. */
export function keyRange(keys: readonly string[], from: string | null, to: string): string[] {
  const a = from === null ? -1 : keys.indexOf(from);
  const b = keys.indexOf(to);
  if (b < 0) return [];
  if (a < 0) return [to];
  return keys.slice(Math.min(a, b), Math.max(a, b) + 1);
}
