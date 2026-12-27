// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { pull, RESULT } from "../../testing/github-pulls-fixture";
import { GithubPulls, type PullDetail } from "./pulls";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

function detail(number: number): PullDetail {
  return {
    ...pull(number),
    body: "",
    state: "OPEN",
    mergeStateStatus: "CLEAN",
    mergeable: "MERGEABLE",
    checks: [],
    reviews: [],
    linkedIssues: [],
    viewerCanUpdate: true,
    viewerDidAuthor: false,
    viewerCanMergeAsAdmin: false,
    headSha: "0123456789abcdef",
    mergeMethods: ["squash"],
    autoMergeAllowed: true,
    autoMerge: null,
    mergeBlock: null,
    reviewers: [],
    labels: [],
    assignees: [],
    assignableUsers: [],
  };
}

describe("GithubPulls: the end of an action", () => {
  let pulls: GithubPulls;
  /** Ends the held list reload. */
  let release: () => void;

  beforeEach(async () => {
    tauri.reset();
    TestBed.resetTestingModule();
    tauri.answer("github_pulls", () => RESULT);
    tauri.answer("github_pull_detail", (args) => detail(args!["number"] as number));
    pulls = TestBed.inject(GithubPulls);
    await pulls.load();
  });

  const row = (number: number) => pulls.rows().find((r) => r.key === `o/n#${number}`)!;

  /**
   * Runs `action` and returns while the list reload after it is held. The promise is wrapped, or
   * awaiting this function would wait for the action.
   */
  async function actHeld(action: () => Promise<boolean>) {
    const gate = new Promise<void>((resolve) => (release = resolve));
    tauri.answer("github_pulls", () => gate.then(() => RESULT));
    const before = tauri.calls("github_pulls").length;
    const done = action();
    await vi.waitFor(() => expect(tauri.calls("github_pulls").length).toBeGreaterThan(before));
    expect(pulls.actionBusy()).toBe(false);
    return { done };
  }

  it.each(["approve", "comment"] as const)(
    "keeps the review form and text of another pull request after %s",
    async (action) => {
      await pulls.openDetail(row(1));
      const { done } = await actHeld(() => pulls.act(action, "from one"));

      await pulls.openDetail(row(2));
      pulls.choose("comment");
      pulls.reviewText.set("for two");
      release();

      expect(await done).toBe(true);
      expect(pulls.compose()).toBe("comment");
      expect(pulls.reviewText()).toBe("for two");
    },
  );

  it("keeps the merge confirmation of another pull request", async () => {
    await pulls.openDetail(row(1));
    pulls.startMerge();
    const { done } = await actHeld(() => pulls.merge());

    await pulls.openDetail(row(2));
    pulls.startMerge();
    release();

    expect(await done).toBe(true);
    expect(pulls.mergeDraft()).toEqual({ method: "squash", deleteBranch: true, auto: false });
  });

  it("clears its own forms when its pull request left the list", async () => {
    await pulls.openDetail(row(1));
    pulls.choose("comment");
    pulls.reviewText.set("from one");
    tauri.answer("github_pulls", () => ({ ...RESULT, repos: [] }));

    expect(await pulls.act("comment", "from one")).toBe(true);
    expect(pulls.compose()).toBeNull();
    expect(pulls.reviewText()).toBe("");

    tauri.answer("github_pulls", () => RESULT);
    await pulls.load();
    await pulls.openDetail(row(1));
    pulls.startMerge();
    tauri.answer("github_pulls", () => ({ ...RESULT, repos: [] }));

    expect(await pulls.merge()).toBe(true);
    expect(pulls.mergeDraft()).toBeNull();
  });
});
