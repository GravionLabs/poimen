import { describe, expect, it } from "vitest";
import { buildConflictPrompt } from "./conflict-prompt";

const op = (kind: "merge" | "rebase" | "cherry_pick" | "revert") => ({
  kind,
  step: null,
  total: null,
  conflicts: true,
});

describe("buildConflictPrompt", () => {
  it("names the operation, the paths, the sides and the rules", () => {
    const text = buildConflictPrompt({
      operation: op("rebase"),
      paths: ["src/a.ts", "b.md"],
      current: "HEAD",
      incoming: "feature/x",
      base: "origin/main",
    });
    expect(text).toContain("a rebase in progress");
    expect(text).toContain("Conflicted files:");
    expect(text).toContain("- ` src/a.ts `");
    expect(text).toContain("- ` b.md `");
    expect(text).toContain("Incoming side: ` feature/x `");
    expect(text).toContain("origin/main");
    expect(text).toContain("keeping the intent of both sides");
    expect(text).toContain("run the tests");
    expect(text).toContain("do not rebase again");
  });

  it("uses the singular for one file and the operation's own rule", () => {
    const text = buildConflictPrompt({
      operation: op("cherry_pick"),
      paths: ["a.ts"],
      current: null,
      incoming: null,
      base: "HEAD",
    });
    expect(text).toContain("a cherry-pick in progress");
    expect(text).toContain("Conflicted file:");
    expect(text).not.toContain("Current side");
    expect(text).toContain("Do not continue or abort the cherry-pick");
  });

  it("works without an operation", () => {
    const text = buildConflictPrompt({
      operation: null,
      paths: ["a"],
      current: null,
      incoming: null,
      base: "HEAD",
    });
    expect(text).toContain("unresolved conflicts");
    expect(text).toContain("Do not commit");
  });
});
