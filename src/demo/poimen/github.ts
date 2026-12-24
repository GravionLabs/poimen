// The GitHub answers of the demo built from `data.ts`, whose line limit leaves no room for them.
import type { IssueDetail } from "../../app/github/issue-model";
import type { Pull } from "../../app/github/pulls";
import { UnansweredCommandError } from "../kit/backend";
import { BRANCH_PULL, CLOSED_ISSUES, OPEN_ISSUES } from "./data";

/** `BRANCH_PULL` as a row of the pull request list (`github_pulls`). */
export const PULL_ROW: Pull = {
  number: BRANCH_PULL.number,
  title: BRANCH_PULL.title,
  url: BRANCH_PULL.url,
  author: "demo",
  isDraft: BRANCH_PULL.isDraft,
  additions: 120,
  deletions: 14,
  createdAt: "2026-07-01T10:00:00Z",
  headRef: "feat/1109-demo-screenshots",
  isCrossRepository: false,
  baseRef: "main",
  reviewDecision: "REVIEW_REQUIRED",
  reviewRequests: ["demo"],
  checks: { state: "failing", passed: 2, failed: 1, pending: 0 },
};

/** The answer of `github_issue_detail`; a number that is not in the lists is refused. */
export function issueDetail(number: unknown): IssueDetail {
  const issue = [...OPEN_ISSUES, ...CLOSED_ISSUES].find((i) => i.number === number);
  if (!issue) throw new UnansweredCommandError("github_issue_detail");
  const closed = issue.state === "CLOSED";
  return {
    number: issue.number,
    title: issue.title,
    url: issue.url,
    body: "An issue of the demo.",
    state: closed ? "CLOSED" : "OPEN",
    stateReason: closed ? "COMPLETED" : null,
    author: "demo",
    labels: [...issue.labels],
    assignees: [...issue.assignees],
    milestone: issue.milestone,
    parent: null,
    subIssues: [],
    pullRequests: [],
    viewerCanUpdate: false,
    assignableUsers: [],
  };
}
