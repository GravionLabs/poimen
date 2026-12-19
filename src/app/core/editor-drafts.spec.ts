import { describe, expect, it } from "vitest";
import { entryIndex } from "./editor-drafts";

const A = { name: "a" };
const B = { name: "b" };

describe("entryIndex", () => {
  it("is null for a new entry", () => {
    expect(entryIndex([A], { index: null, base: A })).toBeNull();
  });

  it("follows an entry that moved", () => {
    expect(entryIndex([B], { index: 1, base: { name: "b" } })).toBe(0);
  });

  it("is -1 for an entry that was changed or removed", () => {
    expect(entryIndex([A, { name: "b2" }], { index: 1, base: B })).toBe(-1);
    expect(entryIndex([], { index: 0, base: A })).toBe(-1);
  });
});
