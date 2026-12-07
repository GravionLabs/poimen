import { describe, expect, it } from "vitest";
import { keyHidden, repoCollapsed, shownKeys } from "./repo-collapse";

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

describe("keyHidden and shownKeys", () => {
  const stored = new Set(["GravionLabs/poimen"]);

  it("hides the rows of a collapsed repository only", () => {
    expect(keyHidden("GravionLabs/poimen#1", stored, null)).toBe(true);
    expect(keyHidden("GravionLabs/poimen-x#2", stored, null)).toBe(false);
    expect(keyHidden("GravionLabs/poimen#1", stored, "GravionLabs/poimen")).toBe(false);
  });

  it("keeps the keys whose row is shown", () => {
    expect(
      shownKeys(
        new Set(["GravionLabs/poimen#1", "GravionLabs/poimen-x#2", "GravionLabs/helix#3"]),
        stored,
        null,
      ),
    ).toEqual(new Set(["GravionLabs/poimen-x#2", "GravionLabs/helix#3"]));
  });
});
