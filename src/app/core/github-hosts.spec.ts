import { afterEach, describe, expect, it } from "vitest";
import { isGithubHostUrl, setGithubHosts } from "./github-hosts";
import { isGithubUrl } from "../github/pulls";

describe("GitHub URL guard", () => {
  afterEach(() => setGithubHosts([]));

  it("accepts github.com and refuses other hosts by default", () => {
    expect(isGithubHostUrl("https://github.com/o/r/issues/1")).toBe(true);
    expect(isGithubHostUrl("https://ghe.example.com/o/r/issues/1")).toBe(false);
  });

  it("accepts a configured GitHub Enterprise Server host, case-insensitively", () => {
    setGithubHosts(["GHE.example.com"]);
    expect(isGithubUrl("https://ghe.example.com/o/r/pull/2")).toBe(true);
    expect(isGithubUrl("https://other.example.com/o/r/pull/2")).toBe(false);
  });

  it("refuses look-alike hosts, other schemes and malformed URLs", () => {
    setGithubHosts(["ghe.example.com"]);
    expect(isGithubUrl("https://ghe.example.com.evil.test/o/r")).toBe(false);
    expect(isGithubUrl("https://ghe.example.com@evil.test/o/r")).toBe(false);
    expect(isGithubUrl("http://ghe.example.com/o/r")).toBe(false);
    expect(isGithubUrl("not a url")).toBe(false);
  });
});
