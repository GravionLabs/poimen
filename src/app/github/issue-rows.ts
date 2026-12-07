// The rows of the issue tree, depth first (kept out of issues.ts for its line limit, #1829).

import type { IssueNode } from "./issues";

/** A line of the rendered tree. */
export interface IssueRow {
  key: string;
  node: IssueNode;
  depth: number;
  collapsed: boolean;
}

/** Depth-first rows; the children of a collapsed node are left out. */
export function flattenTree(
  roots: readonly IssueNode[],
  isCollapsed: (number: number) => boolean,
): IssueRow[] {
  const rows: IssueRow[] = [];
  const walk = (node: IssueNode, depth: number) => {
    const collapsed = node.children.length > 0 && isCollapsed(node.issue.number);
    rows.push({ key: String(node.issue.number), node, depth, collapsed });
    if (!collapsed) for (const c of node.children) walk(c, depth + 1);
  };
  for (const r of roots) walk(r, 0);
  return rows;
}
