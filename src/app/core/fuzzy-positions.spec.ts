import { hxFuzzyRank } from "@gravionlabs/helix-ui";
import { describe, expect, it } from "vitest";
import cases from "../../../src-tauri/crates/poimen-console/tests/fixtures/fuzzy-cases.json";
import { fuzzyPositions, fuzzyRankPositions } from "./fuzzy-positions";

describe("fuzzyPositions", () => {
  it("returns every matched character of each run", () => {
    expect(fuzzyPositions("new t", "New Terminal")).toEqual([0, 1, 2, 4]);
  });

  it("has no positions for an empty query and null for no match", () => {
    expect(fuzzyPositions("", "x")).toEqual([]);
    expect(fuzzyPositions("zz", "New Terminal")).toBeNull();
  });
});

describe("fuzzyRankPositions", () => {
  it("carries the positions of each item and drops what does not match", () => {
    const ranked = fuzzyRankPositions(["Toggle Sidebar", "Open Settings"], "set", (s) => s);
    expect(ranked).toEqual([{ item: "Open Settings", positions: [5, 6, 7] }]);
  });
});

describe("cases shared with the console", () => {
  it.each(cases)("ranks $query", ({ query, ranked, rejected }) => {
    const labels = [...ranked].reverse().concat(rejected);
    expect(hxFuzzyRank(labels, query, (s) => s).map((r) => r.item)).toEqual(ranked);
  });
});
