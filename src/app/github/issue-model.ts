import type { RelatedIssue } from "./issue-tree";

/** A pull request that closes the issue (`ClosingPr` of `github_issues.rs`). */
export interface ClosingPr {
  number: number;
  title: string;
  url: string;
  state: "OPEN" | "MERGED" | "CLOSED";
  repo: string;
}

/** An issue in detail (`IssueDetail` of `github_issues.rs`). */
export interface IssueDetail {
  number: number;
  title: string;
  url: string;
  body: string;
  state: "OPEN" | "CLOSED";
  stateReason: string | null;
  author: string | null;
  labels: string[];
  assignees: string[];
  milestone: string | null;
  parent: RelatedIssue | null;
  subIssues: RelatedIssue[];
  pullRequests: ClosingPr[];
  viewerCanUpdate: boolean;
  /** Logins the assignee picker offers. */
  assignableUsers: string[];
}

/** What `github_issue_edit` changes (`IssueEdit` of `github_issues.rs`). */
export interface IssueEdit {
  title?: string;
  body?: string;
  expectedBody?: string;
  overwrite?: boolean;
  addLabels?: string[];
  removeLabels?: string[];
  addAssignees?: string[];
  removeAssignees?: string[];
  milestone?: string;
  removeMilestone?: boolean;
}

/** A state change of an issue (`IssueAction` of `github_issues.rs`). */
export type IssueAction = "completed" | "not_planned" | "reopen";

export const ISSUE_ACTION_LABELS: Record<IssueAction, string> = {
  completed: "Close as completed",
  not_planned: "Close as not planned",
  reopen: "Reopen",
};

/** Whether the edit controls are shown: only when GitHub says the viewer may update the issue. */
export function canEditIssue(detail: Pick<IssueDetail, "viewerCanUpdate">): boolean {
  return detail.viewerCanUpdate;
}
