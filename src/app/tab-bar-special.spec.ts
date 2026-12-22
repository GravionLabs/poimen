import { describe, expect, it } from "vitest";
import { GITHUB_TAB } from "./core/editor-tabs";
import type { GithubPage } from "./core/ui-state";
import { specialTabItem } from "./tab-bar-special";

const PAGES: [GithubPage, string, string][] = [
  ["inbox", "Inbox", "inbox"],
  ["pulls", "Pull requests", "pull requests"],
  ["issues", "Issues", "issues"],
  ["milestones", "Milestones", "milestones"],
];

describe("specialTabItem of the GitHub tab", () => {
  for (const [provider, only] of [
    ["GitHub", false],
    ["Azure DevOps", true],
  ] as const) {
    it.each(PAGES)(`names the ${provider} page %s`, (page, label, words) => {
      const github = { only: () => only, page: () => page };
      expect(specialTabItem(GITHUB_TAB, [], undefined, [], github)).toEqual({
        id: GITHUB_TAB,
        label,
        group: provider,
        title: `${provider} ${words}`,
      });
    });
  }
});
