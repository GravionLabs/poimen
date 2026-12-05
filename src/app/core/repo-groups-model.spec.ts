import { describe, expect, it } from "vitest";
import { isSlug, parseRepoGroups, stateLabel } from "./repo-groups-model";

describe("parseRepoGroups", () => {
  it("keeps every entry of a group, also an unknown one", () => {
    expect(parseRepoGroups([{ name: " a ", repos: ["acme/api", "gone", "acme/api"] }])).toEqual([
      { name: "a", repos: ["acme/api", "gone"] },
    ]);
  });

  it("skips malformed groups and repeated names", () => {
    expect(
      parseRepoGroups([1, { repos: [] }, { name: "x" }, { name: "x", repos: ["a/b"] }]),
    ).toEqual([{ name: "x", repos: [] }]);
    expect(parseRepoGroups("nope")).toEqual([]);
  });
});

describe("isSlug and stateLabel", () => {
  it("accepts owner/repo only", () => {
    expect(isSlug("acme/api")).toBe(true);
    for (const bad of ["acme", "a/b/c", "a/..", ""]) expect(isSlug(bad)).toBe(false);
  });

  it("names what is wrong with an entry", () => {
    expect(stateLabel("not-cloned")).toBe("not cloned");
    expect(stateLabel("cloned")).toBe("");
    expect(stateLabel("invalid")).toBe("not owner/repo");
  });
});
