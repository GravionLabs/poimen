import { describe, expect, it } from "vitest";
import type { PaneRow } from "../core/snapshot";
import { paneDetail } from "./spaces";

const row = (agent: string | undefined, tokens: Record<string, string>): PaneRow =>
  ({ agent, pane: { tokens, terminal_title_stripped: "review" } }) as unknown as PaneRow;

describe("paneDetail of a kept worktree (#1556)", () => {
  const kept = { worktree_kept: "it has uncommitted or untracked changes" };
  const text = "Worktree kept: it has uncommitted or untracked changes";

  it("says why before the step and the title", () => {
    expect(paneDetail(row("Claude", { ...kept, deliver_step: "review" }))).toBe(text);
  });

  it("says why on a plain terminal, whose agent has ended", () => {
    expect(paneDetail(row(undefined, kept))).toBe(text);
  });

  it("says nothing without a reason", () => {
    expect(paneDetail(row(undefined, { worktree_kept: " " }))).toBeUndefined();
    expect(paneDetail(row("Claude", {}))).toBe("review");
  });
});
