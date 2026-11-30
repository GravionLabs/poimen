import { describe, expect, it } from "vitest";
import { parseOnboarding, setupDue } from "./onboarding-state";
import { parseLayout } from "./ui-state";

describe("parseOnboarding", () => {
  it("keeps a closed state", () => {
    const state = { lastStep: "agent", closedAt: "2026-11-30T10:00:00Z", outcome: "completed" };
    expect(parseOnboarding(state)).toEqual(state);
  });

  it.each([null, "agent", 3, ["agent"]])("drops %j", (raw) => {
    expect(parseOnboarding(raw)).toBeUndefined();
  });

  it("drops invalid values and an outcome without a close", () => {
    expect(parseOnboarding({ lastStep: "x", closedAt: "soon", outcome: "completed" })).toEqual({
      lastStep: "tools",
    });
    expect(
      parseOnboarding({ lastStep: "space", closedAt: "2026-11-30T10:00:00Z", outcome: "no" }),
    ).toEqual({ lastStep: "space", closedAt: "2026-11-30T10:00:00Z" });
  });

  it("is part of the parsed UI state", () => {
    expect(parseLayout('{"onboarding":{"lastStep":"space"}}').onboarding).toEqual({
      lastStep: "space",
    });
    expect(parseLayout('{"onboarding":7}').onboarding).toBeUndefined();
  });
});

describe("setupDue", () => {
  it("is due on a first start and while not closed", () => {
    expect(setupDue(undefined, false)).toBe(true);
    expect(setupDue({ lastStep: "agent" }, true)).toBe(true);
  });

  it("is not due for an existing installation or a closed setup", () => {
    expect(setupDue(undefined, true)).toBe(false);
    expect(setupDue({ lastStep: "agent", closedAt: "2026-11-30T10:00:00Z" }, false)).toBe(false);
  });
});
