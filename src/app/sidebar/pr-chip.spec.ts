import { describe, expect, it } from "vitest";
import type { BranchPull, SpaceNode } from "../core/snapshot";
import { repoStates, type SpaceRepo } from "../core/space-repos";
import { prChip, prTooltip } from "./pr-chip";
import { renderRow, spaceContext } from "./spaces";

const pull = (over: Partial<BranchPull> = {}): BranchPull => ({
  number: 12,
  title: "Add it",
  url: "https://github.com/o/helix/pull/12",
  state: "open",
  isDraft: false,
  checks: { state: "passing", passed: 2, failed: 0, pending: 0 },
  ...over,
});

const REPOS: SpaceRepo[] = [
  { owner: "o", repo: "helix", path: "/t/task/helix", branch: "feat/x" },
  { owner: "o", repo: "app", path: "/t/task/app", branch: "feat/x" },
];

describe("prChip with a repository (#1439)", () => {
  it("names the repository in the label and the tooltip", () => {
    expect(prChip(pull(), "helix").label).toBe(
      "Open pull request of helix: #12, open, checks passing",
    );
    expect(prChip(pull()).label).toBe("Open pull request: #12, open, checks passing");
    expect(prTooltip(pull(), "helix").split("\n")[0]).toBe("helix");
    expect(prTooltip(pull()).split("\n")[0]).toBe("#12 Add it (open)");
  });
});

describe("repository lines of a multi-repo space card (#1439)", () => {
  const node = (withStates: boolean): SpaceNode => ({
    workspace: {
      space_id: "w1",
      label: "Task",
      number: 1,
      agent_status: "idle",
      cwd: "/t/task",
      repos: REPOS,
    },
    rows: [],
    ...(withStates
      ? {
          repoStates: repoStates(
            REPOS,
            new Map([
              ["/t/task/helix", { branch: "feat/x", worktree: true, dirty: 2, ahead: 1 }],
              ["/t/task/app", { branch: "feat/y", worktree: true }],
            ]),
            new Map([["/t/task/helix", pull()]]),
          ),
        }
      : {}),
  });
  const lines = (n: SpaceNode) => renderRow("workspace", [[{ token: "name" }]], n, spaceContext(n));

  it("adds one line per repository with branch state and the chip of its pull request", () => {
    const out = lines(node(true));
    expect(out).toHaveLength(3);
    const [, helix, app] = out;
    expect(helix.map((s) => s.text)).toEqual(["helix", "feat/x", "●2", "↑1", "#12"]);
    expect(helix.at(-1)?.url).toBe("https://github.com/o/helix/pull/12");
    expect(helix.at(-1)?.pull?.label).toContain("of helix");
    // The branch of the worktree wins over the recorded one; no pull request: no chip.
    expect(app.map((s) => s.text)).toEqual(["app", "feat/y"]);
  });

  it("leaves a single-repo space as it was", () => {
    const out = lines(node(false));
    expect(out).toHaveLength(1);
    expect(out[0].map((s) => s.text)).toEqual(["Task"]);
  });
});
