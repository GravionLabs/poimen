import type { Pull, PullsResult } from "../app/github/pulls";

export function pull(number: number, over: Partial<Pull> = {}): Pull {
  return {
    number,
    title: `title ${number}`,
    url: `https://github.com/o/n/pull/${number}`,
    author: "jk",
    isDraft: false,
    additions: 10,
    deletions: 2,
    createdAt: "2026-11-01T00:00:00Z",
    headRef: "b",
    isCrossRepository: false,
    baseRef: "main",
    reviewDecision: null,
    reviewRequests: [],
    checks: { state: "none", passed: 0, failed: 0, pending: 0 },
    ...over,
  };
}

export const RESULT: PullsResult = {
  viewer: "jk",
  repos: [
    {
      root: "/src/n",
      repo: "o/n",
      status: "ok",
      pulls: [
        pull(1, {
          title: "Fix parser",
          author: "other",
          reviewRequests: ["jk"],
        }),
        pull(2, {
          title: "Add view",
          reviewDecision: "APPROVED",
          checks: { state: "failing", passed: 3, failed: 1, pending: 0 },
        }),
        pull(3, { title: "Draft idea", author: "other", isDraft: true }),
      ],
    },
    {
      root: "/src/m",
      repo: "o/m",
      status: "error",
      error: { kind: "not-logged-in" },
    },
    {
      root: "/src/k",
      repo: "o/k",
      status: "ok",
      pulls: [
        pull(1, {
          title: "Same number elsewhere",
          url: "https://evil.example/x",
        }),
      ],
    },
  ],
};
