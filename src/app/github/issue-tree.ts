/** The tree model of issues: pure helpers, split from issues.ts for its line limit. */
import type { Issue } from "./issues";
import { DEFAULT_LEADING_LABELS, leadingLabel, type LeadingLabel } from "./leading-labels";

/** The title prefix of a leading label (`[Feature] `), empty for none. */
export function levelPrefix(level: string | null): string {
  return level ? `[${level[0].toUpperCase()}${level.slice(1)}] ` : "";
}

/** An issue in the tree; `lead` is its leading label (the badge), null without one. */
export interface IssueNode {
  issue: Issue;
  lead: LeadingLabel | null;
  children: IssueNode[];
}

/**
 * The tree of one repository from the native `parent` links only; labels never decide the nesting.
 * A parent that is missing (closed, or not read), in another repository or the issue itself does
 * not count: the issue becomes a root. Issues on a parent cycle become roots too, so every issue
 * shows up exactly once. Siblings are ordered by number. `leading` gives each node its badge.
 */
export function buildTree(
  repo: string,
  issues: readonly Issue[],
  leading: readonly LeadingLabel[] = DEFAULT_LEADING_LABELS,
): IssueNode[] {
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
    issues.map((i) => [
      i.number,
      { issue: i, lead: leadingLabel(i.labels, leading), children: [] },
    ]),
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
  /** Name of the leading label the issues must have. */
  level: string | null;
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
  if (f.level && node.lead?.name.toLowerCase() !== f.level.toLowerCase()) return false;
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

/** The labels shown as chips: all but the leading label, which the badge stands for. */
export function labelChips(issue: Pick<Issue, "labels">, lead: LeadingLabel | null): string[] {
  const name = lead?.name.toLowerCase();
  return issue.labels.filter((l) => l.toLowerCase() !== name);
}

/** Sub-issue progress of an epic or feature: `done/total` and a percentage. */
export function issueProgress(
  lead: LeadingLabel | null,
  issue: Pick<Issue, "subTotal" | "subCompleted">,
): { done: number; total: number; percent: number } | null {
  const level = lead?.name.toLowerCase();
  if ((level !== "epic" && level !== "feature") || issue.subTotal <= 0) return null;
  const done = Math.min(issue.subCompleted, issue.subTotal);
  return {
    done,
    total: issue.subTotal,
    percent: Math.round((done / issue.subTotal) * 100),
  };
}

/** A sub-issue or the parent in an issue's detail (`RelatedIssue` of `github_issues.rs`). */
export interface RelatedIssue {
  number: number;
  title: string;
  state: string;
  /** `owner/name`. */
  repo: string;
}

/**
 * Issues that can become the parent of `number`: not itself, not its current parent, not one of
 * its descendants; matched by number (`12`, `#12`) or title, at most `limit`.
 */
export function parentCandidates(
  issues: readonly Issue[],
  number: number,
  currentParent: number | null,
  query: string,
  limit = 8,
): Issue[] {
  const below = new Set<number>([number]);
  for (let grew = true; grew;) {
    grew = false;
    for (const i of issues) {
      if (i.parent && below.has(i.parent.number) && !below.has(i.number)) {
        below.add(i.number);
        grew = true;
      }
    }
  }
  const q = query.trim().toLowerCase().replace(/^#/, "");
  return issues
    .filter(
      (i) =>
        !below.has(i.number) &&
        i.number !== currentParent &&
        (q === "" || String(i.number) === q || i.title.toLowerCase().includes(q)),
    )
    .slice(0, limit);
}
