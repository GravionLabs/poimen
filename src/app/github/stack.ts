import type { PullRow } from "./pulls";

/**
 * Stacked pull requests (#1341): a pull request whose base is the head branch of another open
 * pull request of the same repository sits on top of it. Nothing is stored; the chain comes from
 * `baseRef` and `headRef` of the rows the list already has.
 */

/** The pull request below `row`: its base is that one's head. */
function below(rows: readonly PullRow[], row: PullRow): PullRow | undefined {
  return rows.find(
    (r) => r.repo === row.repo && !r.isCrossRepository && r.headRef === row.baseRef && r !== row,
  );
}

/** The pull requests on top of `row` (lowest number first). */
function above(rows: readonly PullRow[], row: PullRow): PullRow | undefined {
  // A fork's head branch is not in the repository: nothing can be stacked on it.
  if (row.isCrossRepository) return undefined;
  return rows
    .filter((r) => r.repo === row.repo && r.baseRef === row.headRef && r !== row)
    .sort((a, b) => a.number - b.number)[0];
}

/** The stack `row` belongs to, from the bottom pull request to the tip; just `row` when alone. */
export function stackChain(rows: readonly PullRow[], row: PullRow): PullRow[] {
  const chain = [row];
  const seen = new Set([row.key]);
  for (let r = below(rows, row); r && !seen.has(r.key); r = below(rows, r)) {
    seen.add(r.key);
    chain.unshift(r);
  }
  for (let r = above(rows, row); r && !seen.has(r.key); r = above(rows, r)) {
    seen.add(r.key);
    chain.push(r);
  }
  return chain;
}

/** `row` is part of a stack of two or more pull requests. */
export function isStacked(rows: readonly PullRow[], row: PullRow): boolean {
  return !!below(rows, row) || !!above(rows, row);
}
