import { signal } from "@angular/core";
import { describe, expect, it } from "vitest";
import { derivedRepoColor, repoColorLabel } from "../core/repo-color";
import type { SpaceNode } from "../core/snapshot";
import { CHANGE_COLOR, cardMenuGroups, colorGroups, spaceCommonDir } from "./card-menu";

const space = (id: string, commonDir?: string): SpaceNode => ({
  workspace: { space_id: id, label: id, number: 1, agent_status: "idle" },
  rows: [],
  ...(commonDir ? { repo: { branch: "main", worktree: false, common_dir: commonDir } } : {}),
});

describe("space menu color entry (#1433)", () => {
  const spaces = [space("git", "/r/.git"), space("plain")];
  const entries = (id: string) =>
    cardMenuGroups(id, {
      ui: { hiddenDetails: signal<string[]>([]), setDetailsHidden: () => undefined },
      sort: () => "manual",
      dir: () => undefined,
      repo: (of) => spaceCommonDir(spaces, of),
      configure: () => undefined,
      chooseSort: () => undefined,
    }).flatMap((g) => g.items);

  it("offers Change color… for a repository only", () => {
    expect(entries("git").find((i) => i.id === CHANGE_COLOR)?.label).toBe("Change color…");
    expect(entries("plain").map((i) => i.id)).not.toContain(CHANGE_COLOR);
  });

  it("checks the chosen color, or Automatic with the derived one", () => {
    const checked = (chosen: Parameters<typeof colorGroups>[1]) =>
      colorGroups("/r/.git", chosen)
        .flatMap((g) => g.items)
        .filter((i) => i.checked)
        .map((i) => i.label);
    expect(checked({})).toEqual([`Automatic (${repoColorLabel(derivedRepoColor("/r/.git"))})`]);
    expect(checked({ "/r/.git": "amber" })).toEqual(["Amber"]);
  });
});
