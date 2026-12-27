// The issues of the demo (#2682): the lists of `data.ts` with their text, changed by edit and create.
import type { IssueDetail, IssueEdit } from "../../app/github/issue-model";
import type { Issue } from "../../app/github/issues";
import { UnansweredCommandError } from "../kit/backend";
import { CLOSED_ISSUES, OPEN_ISSUES } from "./data";

const REPO = "acme/poimen";

/** What `github_issue_create` takes (`NewIssue` of `github_issues.rs`). */
export interface NewIssue {
  title: string;
  body: string;
  labels: string[];
  milestone: string | null;
  parent: number | null;
}

const changed = (list: string[], add: string[] = [], remove: string[] = []): string[] => [
  ...new Set([...list.filter((v) => !remove.includes(v)), ...add]),
];

export class DemoIssues {
  private readonly issues = (structuredClone([...OPEN_ISSUES, ...CLOSED_ISSUES]) as Issue[]).map(
    (issue) => ({ ...issue, body: "An issue of the demo." }),
  );

  private find(number: unknown) {
    return this.issues.find((i) => i.number === number);
  }

  /** The rows of `github_issues`. */
  list(closed: boolean): Issue[] {
    const state = closed ? "CLOSED" : "OPEN";
    return structuredClone(this.issues.filter((i) => i.state === state)).map((issue) => {
      const row: Issue & { body?: string } = issue;
      delete row.body;
      return row;
    });
  }

  /** The answer of `github_issue_detail`; a number that is not in the lists is refused. */
  detail(number: unknown): IssueDetail {
    const issue = this.find(number);
    if (!issue) throw new UnansweredCommandError("github_issue_detail");
    const closed = issue.state === "CLOSED";
    const related = (i: Issue) => ({
      number: i.number,
      title: i.title,
      state: i.state,
      repo: REPO,
    });
    const parent = this.find(issue.parent?.number);
    return {
      number: issue.number,
      title: issue.title,
      url: issue.url,
      body: issue.body,
      state: issue.state,
      stateReason: closed ? "COMPLETED" : null,
      author: "demo",
      labels: [...issue.labels],
      assignees: [...issue.assignees],
      milestone: issue.milestone,
      parent: parent ? related(parent) : null,
      subIssues: this.issues.filter((i) => i.parent?.number === issue.number).map(related),
      pullRequests: [],
      viewerCanUpdate: true,
      assignableUsers: ["demo", "alex"],
    };
  }

  /** Writes nothing when the description changed since the app loaded it, as the backend does. */
  edit(number: unknown, edit: IssueEdit) {
    const issue = this.find(number);
    if (!issue) throw { kind: "not-found" };
    const { body, expectedBody, overwrite } = edit;
    if (body !== undefined && expectedBody !== undefined && !overwrite) {
      if (issue.body !== expectedBody) return { status: "conflict", current: issue.body };
    }
    issue.title = edit.title ?? issue.title;
    issue.body = body ?? issue.body;
    issue.labels = changed(issue.labels, edit.addLabels, edit.removeLabels);
    issue.assignees = changed(issue.assignees, edit.addAssignees, edit.removeAssignees);
    issue.milestone = edit.removeMilestone ? null : (edit.milestone ?? issue.milestone);
    return { status: "saved" };
  }

  create(issue: NewIssue): { number: number; url: string } {
    const number = Math.max(...this.issues.map((i) => i.number)) + 1;
    const url = `https://github.com/${REPO}/issues/${number}`;
    const parent = this.find(issue.parent);
    if (parent) parent.subTotal++;
    this.issues.push({
      number,
      title: issue.title,
      url,
      state: "OPEN",
      body: issue.body,
      labels: [...issue.labels],
      assignees: [],
      milestone: issue.milestone,
      parent: parent ? { number: parent.number, repo: REPO } : null,
      subTotal: 0,
      subCompleted: 0,
      prs: [],
    });
    return { number, url };
  }
}
