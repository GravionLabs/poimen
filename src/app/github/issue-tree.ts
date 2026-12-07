/** The level and tree model of issues: pure helpers, split from issues.ts for its line limit. */
import type { Issue } from "./issues";

export type Level = "epic" | "feature" | "pbi" | "bug" | "other";

export const LEVELS: readonly Level[] = ["epic", "feature", "pbi", "bug", "other"];

/** The level of an issue: its `epic`/`feature`/`pbi`/`bug` label, else a `[Epic]`... title prefix. */
export function issueLevel(issue: Pick<Issue, "labels" | "title">): Level {
  const labels = issue.labels.map((l) => l.toLowerCase());
  for (const level of LEVELS.slice(0, 4)) if (labels.includes(level)) return level;
  const prefix = /^\s*\[(epic|feature|pbi|bug)\]/i.exec(issue.title);
  return prefix ? (prefix[1].toLowerCase() as Level) : "other";
}

/** The level a sub-issue of `parent` gets: Epic gets Feature, Feature gets PBI, else none. */
export function childLevel(parent: Level): Level | null {
  return parent === "epic" ? "feature" : parent === "feature" ? "pbi" : null;
}

/** The title prefix of a level (`[Feature] `), empty for none. */
export function levelPrefix(level: Level | null): string {
  return level === null || level === "other" ? "" : `[${level[0].toUpperCase()}${level.slice(1)}] `;
}

/** An issue in the tree. */
export interface IssueNode {
  issue: Issue;
  level: Level;
  children: IssueNode[];
}

/**
 * The tree of one repository from the `parent` links. A parent that is missing (closed, or not
 * read), in another repository or the issue itself does not count: the issue becomes a root. Issues
 * on a parent cycle become roots too, so every issue shows up exactly once. Siblings are ordered by
 * number.
 */
export function buildTree(repo: string, issues: readonly Issue[]): IssueNode[] {
  const byNumber = new Map(issues.map((i) => [i.number, i]));
  const parentOf = new Map<number, number>();
  for (const i of issues) {
    const p = i.parent;
    if (p && p.number !== i.number && p.repo.toLowerCase() === repo.toLowerCase()) {
      if (byNumber.has(p.number)) parentOf.set(i.number, p.number);
    }
  }
  // Follow the parents upwards; coming back to the start means a cycle.
  const onCycle: number[] = [];
  for (const i of issues) {
    let at = parentOf.get(i.number);
    for (let steps = 0; at !== undefined && steps <= issues.length; steps++) {
      if (at === i.number) {
        onCycle.push(i.number);
        break;
      }
      at = parentOf.get(at);
    }
  }
  for (const number of onCycle) parentOf.delete(number);
  const nodes = new Map<number, IssueNode>(
    issues.map((i) => [i.number, { issue: i, level: issueLevel(i), children: [] }]),
  );
  const roots: IssueNode[] = [];
  for (const [number, node] of nodes) {
    const parent = parentOf.get(number);
    (parent === undefined ? roots : nodes.get(parent)!.children).push(node);
  }
  const byNr = (a: IssueNode, b: IssueNode) => a.issue.number - b.issue.number;
  roots.sort(byNr);
  for (const node of nodes.values()) node.children.sort(byNr);
  return roots;
}

export interface IssueFilter {
  label: string | null;
  level: Level | null;
  assignee: string | null;
  /** Title of the milestone the issues must belong to. */
  milestone: string | null;
  text: string;
}

export const NO_ISSUE_FILTER: IssueFilter = {
  label: null,
  level: null,
  assignee: null,
  milestone: null,
  text: "",
};

function matches(node: IssueNode, f: IssueFilter): boolean {
  const i = node.issue;
  if (f.label && !i.labels.some((l) => l.toLowerCase() === f.label!.toLowerCase())) return false;
  if (f.level && node.level !== f.level) return false;
  if (f.assignee && !i.assignees.some((a) => a.toLowerCase() === f.assignee!.toLowerCase())) {
    return false;
  }
  if (f.milestone && i.milestone !== f.milestone) return false;
  const text = f.text.trim().toLowerCase().replace(/^#/, "");
  return !text || i.title.toLowerCase().includes(text) || String(i.number).includes(text);
}

/** The tree reduced to the matching issues and the ancestors that lead to them. */
export function filterTree(roots: readonly IssueNode[], f: IssueFilter): IssueNode[] {
  const walk = (node: IssueNode): IssueNode | null => {
    const children = node.children.flatMap((c) => walk(c) ?? []);
    return children.length || matches(node, f) ? { ...node, children } : null;
  };
  return roots.flatMap((r) => walk(r) ?? []);
}

/** The labels shown as chips: all but the level labels, which the level badge stands for. */
export function labelChips(issue: Pick<Issue, "labels">): string[] {
  return issue.labels.filter((l) => !LEVELS.includes(l.toLowerCase() as Level));
}

/** The level as a badge; the tone picks the color of the level in the stylesheet. */
export function levelBadge(level: Level): { label: string; tone: Level } {
  return { label: level, tone: level };
}

/** Sub-issue progress of an epic or feature: `done/total` and a percentage. */
export function issueProgress(
  level: Level,
  issue: Pick<Issue, "subTotal" | "subCompleted">,
): { done: number; total: number; percent: number } | null {
  if ((level !== "epic" && level !== "feature") || issue.subTotal <= 0) return null;
  const done = Math.min(issue.subCompleted, issue.subTotal);
  return {
    done,
    total: issue.subTotal,
    percent: Math.round((done / issue.subTotal) * 100),
  };
}
