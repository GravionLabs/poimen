// @vitest-environment jsdom
import { describe, expect, it } from "vitest";
import { deriveInbox, inboxCount } from "./inbox";
import {
  ageText,
  errorText,
  filterPulls,
  flattenPulls,
  keyRange,
  reviewBadge,
  checkBadges,
  groupPulls,
  type Pull,
  type PullsResult,
} from "./pulls";

import { pull, RESULT } from "../../testing/github-pulls-fixture";

describe("deriveInbox", () => {
  const mk = (n: number, over: Partial<Pull>) => pull(n, over);
  const pulls: PullsResult = {
    viewer: "JK",
    repos: [
      {
        root: "/a",
        repo: "o/a",
        status: "ok",
        pulls: [
          mk(1, { author: "x", reviewRequests: ["jk"] }),
          mk(2, {
            checks: { state: "failing", passed: 0, failed: 1, pending: 0 },
          }),
          mk(3, { reviewDecision: "CHANGES_REQUESTED" }),
          mk(4, {
            checks: { state: "passing", passed: 1, failed: 0, pending: 0 },
          }),
          mk(5, {
            author: "x",
            checks: { state: "failing", passed: 0, failed: 1, pending: 0 },
          }),
        ],
      },
      { root: "/b", repo: "o/b", status: "error", error: { kind: "offline" } },
    ],
  };
  const issue = (number: number, assignees: string[], state: "OPEN" | "CLOSED" = "OPEN") => ({
    number,
    title: `i${number}`,
    url: "u",
    state,
    labels: [],
    assignees,
    milestone: null,
    parent: null,
    subTotal: 0,
    subCompleted: 0,
    prs: [],
  });
  const issues = [
    {
      root: "/a",
      repo: "o/a",
      status: "ok" as const,
      truncated: false,
      issues: [issue(7, ["jk"]), issue(8, ["x"]), issue(9, ["jk"], "CLOSED")],
    },
  ];

  it("collects the three sections", () => {
    const s = deriveInbox(pulls, issues);
    expect(s.map((x) => [x.id, x.entries.map((e) => e.number)])).toEqual([
      ["review", [1]],
      ["mine", [2, 3]],
      ["issues", [7]],
    ]);
    expect(s[1].entries.map((e) => e.reason)).toEqual(["Checks failed", "Changes requested"]);
    expect(inboxCount(s)).toBe(4);
  });

  it("hides empty sections", () => {
    const s = deriveInbox(pulls, []);
    expect(s.map((x) => x.id)).toEqual(["review", "mine"]);
  });

  it("is empty without a viewer or without data", () => {
    expect(deriveInbox({ ...pulls, viewer: null }, issues)).toEqual([]);
    expect(deriveInbox(null, null)).toEqual([]);
    expect(inboxCount([])).toBe(0);
  });
});

describe("pull request helpers", () => {
  const all = flattenPulls(RESULT.repos);

  it("flattens only the repositories that could be read, with unique keys", () => {
    expect(all.map((r) => r.key)).toEqual(["o/n#1", "o/n#2", "o/n#3", "o/k#1"]);
  });

  it("filters by scope for the viewer", () => {
    const f = { viewer: "jk", repo: null, text: "" };
    expect(filterPulls(all, { ...f, scope: "review" }).map((r) => r.key)).toEqual(["o/n#1"]);
    expect(filterPulls(all, { ...f, scope: "mine" }).map((r) => r.key)).toEqual(["o/n#2", "o/k#1"]);
    expect(filterPulls(all, { ...f, scope: "all" })).toHaveLength(4);
  });

  it("shows nothing for review and mine while the viewer is unknown", () => {
    const f = { viewer: null, repo: null, text: "" };
    expect(filterPulls(all, { ...f, scope: "mine" })).toEqual([]);
    expect(filterPulls(all, { ...f, scope: "review" })).toEqual([]);
    expect(filterPulls(all, { ...f, scope: "all" })).toHaveLength(4);
  });

  it("filters by repository and by title or number", () => {
    const f = { scope: "all" as const, viewer: "jk" };
    expect(filterPulls(all, { ...f, repo: "o/k", text: "" })).toHaveLength(1);
    expect(filterPulls(all, { ...f, repo: null, text: "PARSER" }).map((r) => r.number)).toEqual([
      1,
    ]);
    expect(filterPulls(all, { ...f, repo: null, text: "#3" }).map((r) => r.number)).toEqual([3]);
    expect(filterPulls(all, { ...f, repo: null, text: "nothing" })).toEqual([]);
  });

  it("maps the review decision to a badge, nothing for none or a draft", () => {
    expect(reviewBadge(pull(1, { reviewDecision: "APPROVED" }))).toEqual({
      label: "Approved",
      tone: "success",
    });
    expect(reviewBadge(pull(1, { reviewDecision: "CHANGES_REQUESTED" }))).toEqual({
      label: "Changes requested",
      tone: "danger",
    });
    expect(reviewBadge(pull(1, { reviewDecision: "REVIEW_REQUIRED" }))).toEqual({
      label: "Review required",
      tone: "warning",
    });
    expect(reviewBadge(pull(1))).toBeNull();
    expect(reviewBadge(pull(1, { reviewRequests: ["x"] }))).toBeNull();
    expect(reviewBadge(pull(1, { isDraft: true, reviewDecision: "APPROVED" }))).toBeNull();
  });

  it("maps checks to icons with counts, leaving out empty states", () => {
    const c = (
      state: "passing" | "failing" | "pending" | "none",
      p: number,
      f: number,
      n: number,
    ) => checkBadges({ state, passed: p, failed: f, pending: n }).map((b) => [b.kind, b.count]);
    expect(c("failing", 8, 0, 2)).toEqual([
      ["passed", 8],
      ["pending", 2],
    ]);
    expect(c("failing", 3, 1, 0)).toEqual([
      ["passed", 3],
      ["failed", 1],
    ]);
    expect(c("none", 0, 0, 0)).toEqual([]);
  });

  it("groups rows by repository in first-seen order", () => {
    expect(groupPulls(all).map((g) => [g.repo, g.rows.length])).toEqual([
      ["o/n", 3],
      ["o/k", 1],
    ]);
    expect(groupPulls([])).toEqual([]);
  });

  it("describes errors and age", () => {
    expect(errorText({ kind: "not-logged-in" })).toContain("gh auth login");
    const ghes = errorText({ kind: "not-logged-in", host: "ghe.example.com" });
    expect(ghes).toContain("ghe.example.com");
    expect(ghes).toContain("gh auth login --hostname ghe.example.com");
    const now = Date.parse("2026-11-04T00:00:00Z");
    expect(ageText("2026-11-03T22:00:00Z", now)).toBe("2h");
    expect(ageText("2026-11-01T00:00:00Z", now)).toBe("3d");
    expect(ageText("2026-09-01T00:00:00Z", now)).toBe("2mo");
    expect(ageText("garbage", now)).toBe("");
  });

  it("builds ranges in either direction", () => {
    const keys = ["a", "b", "c", "d"];
    expect(keyRange(keys, "b", "d")).toEqual(["b", "c", "d"]);
    expect(keyRange(keys, "c", "a")).toEqual(["a", "b", "c"]);
    expect(keyRange(keys, null, "c")).toEqual(["c"]);
    expect(keyRange(keys, "a", "zz")).toEqual([]);
  });
});
