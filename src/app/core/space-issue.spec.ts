import { describe, expect, it } from "vitest";
import { spaceIssue } from "./space-issue";
import type { TauriBridge } from "./tauri";

const bridge = (repo: unknown): TauriBridge =>
  ({ invoke: async () => repo }) as unknown as TauriBridge;

describe("spaceIssue", () => {
  it("keeps the URL of a picked issue", async () => {
    const issue = { nr: 7, url: "https://ghe.example.com/o/r/issues/7" };
    expect(await spaceIssue(bridge(null), "/x", issue)).toEqual({
      number: 7,
      url: issue.url,
    });
  });

  it("builds the URL of a typed number on github.com", async () => {
    const repo = { host: "github.com", owner: "o", name: "r" };
    expect(await spaceIssue(bridge(repo), "/x", { nr: 7, url: "" })).toEqual({
      number: 7,
      url: "https://github.com/o/r/issues/7",
    });
  });

  it("builds the URL of a typed number on the host of the repository", async () => {
    const repo = { host: "ghe.example.com", owner: "o", name: "r" };
    expect(await spaceIssue(bridge(repo), "/x", { nr: 7, url: "" })).toEqual({
      number: 7,
      url: "https://ghe.example.com/o/r/issues/7",
    });
  });

  it("has no URL without a GitHub repository", async () => {
    expect(await spaceIssue(bridge(null), "/x", { nr: 7, url: "" })).toBeUndefined();
  });
});
