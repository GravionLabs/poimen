import { describe, expect, it } from "vitest";
import { buildSpaces, type Snapshot } from "./snapshot";
import { multiRepos, type SpaceRepo } from "./space-repos";

const repo = (name: string): SpaceRepo => ({
  owner: "o",
  repo: name,
  path: `/t/task/${name}`,
  branch: "feat/x",
});

describe("multi-repo spaces (#1439)", () => {
  it("is multi-repo from two repositories on", () => {
    expect(multiRepos(undefined)).toBeUndefined();
    expect(multiRepos({})).toBeUndefined();
    expect(multiRepos({ repos: [repo("a")] })).toBeUndefined();
    expect(multiRepos({ repos: [repo("a"), repo("b")] })).toHaveLength(2);
  });

  it("buildSpaces gives a multi-repo space its repository states only", () => {
    const snapshot: Snapshot = {
      spaces: [
        {
          space_id: "m",
          label: "m",
          number: 1,
          agent_status: "idle",
          repos: [repo("a"), repo("b")],
        },
        {
          space_id: "s",
          label: "s",
          number: 2,
          agent_status: "idle",
          repos: [repo("a")],
        },
      ],
      tabs: [],
      terminals: [],
    };
    const nodes = buildSpaces(snapshot, new Map(), new Map());
    expect(nodes.find((n) => n.workspace.space_id === "m")?.repoStates).toHaveLength(2);
    expect(nodes.find((n) => n.workspace.space_id === "s")?.repoStates).toBeUndefined();
  });
});
