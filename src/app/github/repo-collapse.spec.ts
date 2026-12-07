import { describe, expect, it } from "vitest";
import { keysOfRepo, repoCollapsed } from "./repo-collapse";

describe("repoCollapsed", () => {
  const stored = new Set(["GravionLabs/poimen"]);

  it("hides a stored repository when no repository filter is set", () => {
    expect(repoCollapsed(stored, null, "GravionLabs/poimen")).toBe(true);
    expect(repoCollapsed(stored, null, "GravionLabs/helix")).toBe(false);
  });

  it("shows the repository chosen in the filter expanded", () => {
    expect(repoCollapsed(stored, "GravionLabs/poimen", "GravionLabs/poimen")).toBe(false);
  });
});

describe("keysOfRepo", () => {
  it("keeps the keys of one repository only", () => {
    expect(
      keysOfRepo(
        ["GravionLabs/poimen#1", "GravionLabs/poimen-x#2", "GravionLabs/helix#3"],
        "GravionLabs/poimen",
      ),
    ).toEqual(["GravionLabs/poimen#1"]);
  });
});
