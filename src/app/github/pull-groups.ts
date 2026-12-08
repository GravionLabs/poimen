// Pull requests grouped by repository and the keyboard range of the table (kept out of pulls.ts).

import { repoCollapsed } from "./repo-collapse";
import type { PullRow, RepoPulls } from "./pulls";

/** The pull requests of one repository, in the group view. */
export interface PullGroup<R = PullRow> {
  repo: string;
  root: string;
  rows: R[];
  /** The rows are hidden; the heading stays (#1829). */
  collapsed: boolean;
}

/** Rows grouped by repository in first-seen order. */
export function groupPulls<R extends { repo: string; root: string }>(
  rows: readonly R[],
): PullGroup<R>[] {
  const groups = new Map<string, PullGroup<R>>();
  for (const r of rows) {
    const g = groups.get(r.root) ?? { repo: r.repo, root: r.root, rows: [], collapsed: false };
    g.rows.push(r);
    groups.set(r.root, g);
  }
  return [...groups.values()];
}

/**
 * The groups of the pulls page: the visible rows by repository, plus the empty repositories when
 * `showEmpty` is on. A group is collapsed when its repository is stored as collapsed (#1829).
 */
export function pullGroups<R extends { repo: string; root: string }>(
  rows: readonly R[],
  repos: readonly Pick<RepoPulls, "repo" | "root" | "status">[],
  showEmpty: boolean,
  wanted: string | null,
  collapsed: ReadonlySet<string>,
): PullGroup<R>[] {
  const byRoot = new Map(groupPulls(rows).map((g) => [g.root, g]));
  const groups = showEmpty
    ? repos.flatMap((r) =>
        r.status === "ok" && (!wanted || r.repo === wanted)
          ? [byRoot.get(r.root) ?? { repo: r.repo, root: r.root, rows: [], collapsed: false }]
          : [],
      )
    : [...byRoot.values()];
  return groups.map((g) => ({ ...g, collapsed: repoCollapsed(collapsed, wanted, g.repo) }));
}

/** The keys between `from` and `to` (both included) in list order; just `to` without an anchor. */
export function keyRange(keys: readonly string[], from: string | null, to: string): string[] {
  const a = from === null ? -1 : keys.indexOf(from);
  const b = keys.indexOf(to);
  if (b < 0) return [];
  if (a < 0) return [to];
  return keys.slice(Math.min(a, b), Math.max(a, b) + 1);
}
