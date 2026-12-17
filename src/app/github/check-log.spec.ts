import { afterEach, describe, expect, it } from "vitest";
import { setGithubHosts } from "../core/github-hosts";
import { hasCheckLog } from "./check-log";

describe("hasCheckLog on GitHub Enterprise Server", () => {
  const url = "https://ghe.example.com/o/n/actions/runs/5/job/9";

  afterEach(() => setGithubHosts([]));

  it("counts an Actions run URL of a configured host", () => {
    setGithubHosts(["ghe.example.com"]);
    expect(hasCheckLog({ name: "r", state: "failing", url })).toBe(true);
    expect(hasCheckLog({ name: "r", state: "passing", url })).toBe(false);
  });

  it("does not count a host that is not configured", () => {
    expect(hasCheckLog({ name: "r", state: "failing", url })).toBe(false);
  });

  it("does not count a configured host's URL that is not an Actions run", () => {
    setGithubHosts(["ghe.example.com"]);
    expect(
      hasCheckLog({ name: "r", state: "failing", url: "https://ghe.example.com/o/n/pull/5" }),
    ).toBe(false);
  });
});
