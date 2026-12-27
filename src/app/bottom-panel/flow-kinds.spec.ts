import { describe, expect, it } from "vitest";
import { flowKind } from "./flow-kinds";

describe("flowKind", () => {
  it("keeps an unknown kind neutral, with its own word", () => {
    expect(flowKind("gate")).toEqual({ tone: "neutral", icon: "circleHelp", word: "gate" });
  });

  it("does not take a member of every object for a kind", () => {
    expect(flowKind("constructor").tone).toBe("neutral");
  });
});
