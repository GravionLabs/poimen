import { describe, expect, it } from "vitest";
import { modelInfo, modelTier } from "./model-tier";

describe("modelTier (#1397)", () => {
  it.each([
    ["claude-fable-5-2", 3],
    ["claude-opus-5-5", 3],
    ["claude-sonnet-5-5", 2],
    ["claude-haiku-5-5", 1],
    ["claude-opus-4-1-20250805", 3],
    ["claude-3-5-haiku-20241022", 1],
    ["claude-sonnet-4-5[1m]", 2],
    ["anthropic.claude-opus-4-1-20250805-v1:0", 3],
    ["us.anthropic.claude-sonnet-4-20250514-v1:0", 2],
    ["CLAUDE-HAIKU-4-5", 1],
  ])("%s is tier %s", (id, tier) => {
    expect(modelTier(id)).toBe(tier);
  });

  it.each([undefined, "", "gpt-5", "o3", "gemini-2.5-pro", "claude"])(
    "shows no tier for %s",
    (id) => {
      expect(modelTier(id)).toBeUndefined();
      expect(modelInfo(id)).toBeUndefined();
    },
  );

  it("names the model with its version and tier", () => {
    expect(modelInfo("claude-opus-5-5")).toEqual({ tier: 3, name: "Opus 5.5", tierName: "large" });
    expect(modelInfo("claude-3-5-sonnet-20241022")?.name).toBe("Sonnet 3.5");
    expect(modelInfo("claude-opus-4-1-20250805")?.name).toBe("Opus 4.1");
    expect(modelInfo("claude-haiku")?.name).toBe("Haiku");
    expect(modelInfo("claude-haiku-4-5[1m]")).toMatchObject({
      name: "Haiku 4.5",
      tierName: "small",
    });
  });
});
