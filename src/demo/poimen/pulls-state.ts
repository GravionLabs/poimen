// The pull requests of the demo (#2682): the one of `BRANCH_PULL` and those the app creates. Approve,
// merge, edit and the other writes change them, and every list and detail answer is read from them.
import type { BranchPull } from "../../app/core/branch-pull";
import type { PrAction, PrEdit, Pull, PullDetail } from "../../app/github/pulls";
import { BRANCH_PULL, HOME, PULL_CHECKS, REPOS } from "./data";

/** One pull request: its detail and what only the list shows. */
interface Record {
  root: string;
  detail: PullDetail;
  additions: number;
  deletions: number;
  createdAt: string;
  reviewDecision: Pull["reviewDecision"];
}

const REVIEW_MISSING = "A review is required before merging.";

const checkSummary = (checks: PullDetail["checks"]): Pull["checks"] => {
  const passed = checks.filter((c) => c.state === "passing").length;
  const failed = checks.filter((c) => c.state === "failing").length;
  const pending = checks.filter((c) => c.state === "pending").length;
  const state = failed ? "failing" : pending ? "pending" : passed ? "passing" : "none";
  return { state, passed, failed, pending };
};

const without = (list: string[], add: string[] = [], remove: string[] = []): string[] => [
  ...new Set([...list.filter((v) => !remove.includes(v)), ...add]),
];

function newDetail(
  number: number,
  title: string,
  url: string,
  over: Partial<PullDetail>,
): PullDetail {
  return {
    number,
    title,
    url,
    body: "",
    state: "OPEN",
    isDraft: false,
    author: "demo",
    headRef: "",
    baseRef: "main",
    mergeable: "MERGEABLE",
    mergeStateStatus: "BLOCKED",
    autoMergeAllowed: false,
    autoMerge: null,
    checks: [],
    reviews: [],
    linkedIssues: [],
    viewerCanUpdate: true,
    viewerDidAuthor: true,
    viewerCanMergeAsAdmin: false,
    headSha: "1a2b3c4",
    mergeMethods: ["squash", "merge"],
    mergeBlock: REVIEW_MISSING,
    reviewers: [],
    labels: [],
    assignees: [],
    assignableUsers: ["demo", "alex"],
    ...over,
  };
}

export class DemoPulls {
  private readonly records: Record[] = [
    {
      root: `${HOME}/code/poimen`,
      // Someone else's pull request with a review asked from the viewer, who can approve it.
      detail: newDetail(BRANCH_PULL.number, BRANCH_PULL.title, BRANCH_PULL.url, {
        body: "The screenshots run against a demo backend.",
        author: "alex",
        viewerDidAuthor: false,
        headRef: "feat/1109-demo-screenshots",
        checks: structuredClone(PULL_CHECKS) as PullDetail["checks"],
        reviewers: ["demo"],
      }),
      additions: 120,
      deletions: 14,
      createdAt: "2026-07-01T10:00:00Z",
      reviewDecision: "REVIEW_REQUIRED",
    },
  ];

  private find(root: unknown, number: unknown): Record {
    const found = this.records.find((r) => r.root === root && r.detail.number === number);
    if (!found) throw { kind: "not-found" };
    return found;
  }

  /** The newest pull request of the branch of `root`. */
  private ofBranch(root: string): Record | undefined {
    return this.records.filter((r) => r.root === root).at(-1);
  }

  detail(root: unknown, number: unknown): PullDetail {
    return structuredClone(this.find(root, number).detail);
  }

  /** The open pull requests of `root`, as `github_pulls` lists them. */
  rows(root: string): Pull[] {
    return this.records
      .filter((r) => r.root === root && r.detail.state === "OPEN")
      .map(({ detail: d, ...r }) => ({
        number: d.number,
        title: d.title,
        url: d.url,
        author: d.author,
        isDraft: d.isDraft,
        additions: r.additions,
        deletions: r.deletions,
        createdAt: r.createdAt,
        headRef: d.headRef,
        isCrossRepository: false,
        baseRef: d.baseRef,
        reviewDecision: r.reviewDecision,
        reviewRequests: [...d.reviewers],
        checks: checkSummary(d.checks),
      }));
  }

  has(root: string): boolean {
    return this.ofBranch(root) !== undefined;
  }

  branchPull(root: string): BranchPull | undefined {
    const d = this.ofBranch(root)?.detail;
    if (!d) return undefined;
    return {
      number: d.number,
      title: d.title,
      url: d.url,
      state: d.state.toLowerCase() as BranchPull["state"],
      isDraft: d.isDraft,
      checks: checkSummary(d.checks),
    };
  }

  /** The number and URL of the open pull request of the branch of `root`. */
  existing(root: string): { number: number; url: string } | null {
    const d = this.ofBranch(root)?.detail;
    return d?.state === "OPEN" ? { number: d.number, url: d.url } : null;
  }

  create(root: string, base: string, title: string, body: string, draft: boolean) {
    const number = Math.max(...this.records.map((r) => r.detail.number)) + 1;
    const url = `https://github.com/acme/${root.split("/").pop()}/pull/${number}`;
    const headRef = REPOS[root]?.branch ?? "HEAD";
    this.records.push({
      root,
      detail: newDetail(number, title, url, { body, isDraft: draft, baseRef: base, headRef }),
      additions: 104,
      deletions: 1,
      createdAt: new Date().toISOString(),
      reviewDecision: "REVIEW_REQUIRED",
    });
    return { number, url };
  }

  action(root: unknown, number: unknown, action: PrAction, body: unknown): null {
    const record = this.find(root, number);
    const d = record.detail;
    const review = (state: string) =>
      d.reviews.push({ author: "demo", state, submittedAt: new Date().toISOString() });
    switch (action) {
      case "approve":
      case "request_changes":
        record.reviewDecision = action === "approve" ? "APPROVED" : "CHANGES_REQUESTED";
        review(record.reviewDecision);
        d.reviewers = without(d.reviewers, [], ["demo"]);
        d.mergeBlock = action === "approve" ? null : "Changes were requested.";
        d.mergeStateStatus = action === "approve" ? "CLEAN" : "BLOCKED";
        break;
      case "comment":
        if (typeof body === "string" && body.trim()) review("COMMENTED");
        break;
      case "ready":
      case "draft":
        d.isDraft = action === "draft";
        break;
      case "close":
      case "reopen":
        d.state = action === "close" ? "CLOSED" : "OPEN";
        break;
    }
    return null;
  }

  merge(root: unknown, number: unknown): null {
    const d = this.find(root, number).detail;
    if (d.state !== "OPEN" || d.mergeBlock !== null) {
      throw { kind: "other", message: d.mergeBlock ?? "The pull request is not open." };
    }
    d.state = "MERGED";
    return null;
  }

  edit(root: unknown, number: unknown, edit: PrEdit): null {
    const d = this.find(root, number).detail;
    d.reviewers = without(d.reviewers, edit.addReviewers, edit.removeReviewers);
    d.labels = without(d.labels, edit.addLabels, edit.removeLabels);
    d.assignees = without(d.assignees, edit.addAssignees, edit.removeAssignees);
    return null;
  }
}
