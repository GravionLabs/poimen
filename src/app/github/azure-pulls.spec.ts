// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { GITHUB_TAB } from "../core/editor-tabs";
import { SpaceActions } from "../core/space-actions";
import { UiState } from "../core/ui-state";
import { tauri } from "../core/tauri.mock";
import { specialTabItem } from "../tab-bar-special";
import { injectGithubTab } from "./github-tab";
import { RESULT } from "../../testing/github-pulls-fixture";
import { AgentRuns } from "./agent-runs";
import { AgentActionMenu } from "./agent-action-menu/agent-action-menu";
import { AzurePulls, type AzurePull, type AzurePullsResult } from "./azure-pulls";
import { AzureWorkItemsSection } from "./azure-work-items-section";
import { GithubView } from "./github-view";
import { ChipPicker } from "./chip-picker/chip-picker";
import { InboxSection } from "./inbox-section";
import { IssueFormPane } from "./issue-form/issue-form";
import { IssuesSection } from "./issues-section";
import { MilestonesSection } from "./milestones-section";
import { deriveInbox, inboxCount } from "./inbox";
import { IssueDetailPane } from "./issue-detail/issue-detail";
import { PullDetailPane } from "./pull-detail/pull-detail";
import { GithubPulls, type PullsResult } from "./pulls";

const opener = vi.hoisted(() => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => opener);
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const URL = "https://dev.azure.com/acme/Web/_git/site/pullrequest/";

function row(number: number, over: Partial<AzurePull> = {}): AzurePull {
  return {
    number,
    title: `azure ${number}`,
    url: `${URL}${number}`,
    author: "Ada Lovelace",
    authorLogin: "ada@example.com",
    isDraft: false,
    createdAt: "2026-11-30T10:00:00.000000+00:00",
    headRef: "feat/a",
    baseRef: "main",
    isCrossRepository: false,
    reviewDecision: null,
    reviewRequests: [],
    checks: { state: "none", passed: 0, failed: 0, pending: 0 },
    conflicting: false,
    ...over,
  };
}

const AZURE: AzurePullsResult = {
  viewer: "Me@example.com",
  repos: [
    {
      root: "/src/site",
      repo: "acme/Web/site",
      status: "ok",
      pulls: [
        row(41, {
          reviewRequests: ["me@example.com"],
          reviewDecision: "CHANGES_REQUESTED",
          checks: { state: "failing", passed: 1, failed: 1, pending: 0 },
        }),
        row(42, { author: "Me", authorLogin: "me@example.com", isDraft: true }),
      ],
    },
  ],
};

const NO_GITHUB: PullsResult = { viewer: "jk", repos: [] };

async function render(azure: AzurePullsResult, github: PullsResult = RESULT) {
  tauri.answer("github_pulls", () => github);
  tauri.answer("azure_pulls", () => azure);
  TestBed.overrideComponent(IssueFormPane, {
    set: { templateUrl: undefined, styleUrl: undefined, template: "" },
  });
  for (const [component, path] of [
    [InboxSection, "inbox-section"],
    [IssuesSection, "issues-section"],
    [MilestonesSection, "milestones-section"],
    [AzureWorkItemsSection, "azure-work-items-section"],
    [ChipPicker, "chip-picker/chip-picker"],
    [AgentActionMenu, "agent-action-menu/agent-action-menu"],
    [GithubView, "github-view"],
    [PullDetailPane, "pull-detail/pull-detail"],
    [IssueDetailPane, "issue-detail/issue-detail"],
  ] as const) {
    TestBed.overrideComponent(component, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync(`src/app/github/${path}.html`, "utf8"),
      },
    });
  }
  TestBed.inject(UiState).selectGithubPage("pulls");
  const fixture = TestBed.createComponent(GithubView);
  await fixture.whenStable();
  fixture.detectChanges();
  const el: HTMLElement = fixture.nativeElement;
  const scope = (value: "review" | "mine" | "all") => {
    TestBed.inject(GithubPulls).scope.set(value);
    fixture.detectChanges();
  };
  const numbers = () =>
    [...el.querySelectorAll("tr.azure-row td:first-child")].map((c) => c.textContent);
  return { fixture, el, scope, numbers };
}

describe("Azure DevOps pull requests in the GitHub view", () => {
  beforeEach(() => {
    tauri.reset();
    opener.openUrl.mockClear();
    localStorage.clear();
    TestBed.resetTestingModule();
  });
  afterEach(() => TestBed.resetTestingModule());

  it("lists them with draft, checks and votes, without size or selection", async () => {
    const { el, scope } = await render(AZURE);
    expect(tauri.calls("azure_pulls")).toEqual([{ dirs: expect.any(Array) }]);
    scope("all");
    const [first, second] = el.querySelectorAll("tr.azure-row");
    expect(first.textContent).toContain("azure 41");
    expect(first.textContent).toContain("Ada Lovelace");
    expect(first.textContent).toContain("Changes requested");
    expect([...first.querySelectorAll(".check")].map((c) => c.getAttribute("aria-label"))).toEqual([
      "1 passed",
      "1 failed",
    ]);
    expect(second.querySelector("[data-testid=draft]")).not.toBeNull();
    const table = el.querySelector("[data-testid=azure-pulls]")!;
    expect(table.textContent).not.toContain("Size");
    expect(table.querySelector("input")).toBeNull();
    expect(first.querySelector("[data-testid=check-out]")).not.toBeNull();
    expect(el.querySelector("[data-testid=count-pulls]")!.textContent).toBe("6");
  });

  it("compares Mine and Review requested with the az user", async () => {
    const { scope, numbers } = await render(AZURE);
    expect(numbers()).toEqual(["#41"]);
    scope("mine");
    expect(numbers()).toEqual(["#42"]);
  });

  it("shows no Azure rows in Mine and Review requested without an az user", async () => {
    const { scope, numbers } = await render({ ...AZURE, viewer: null });
    expect(numbers()).toEqual([]);
    scope("mine");
    expect(numbers()).toEqual([]);
    scope("all");
    expect(numbers()).toEqual(["#41", "#42"]);
  });

  it("opens a clicked row in the browser, not a detail pane", async () => {
    const { el } = await render(AZURE);
    el.querySelector<HTMLElement>("tr.azure-row td.c-title")!.click();
    await vi.waitFor(() => expect(opener.openUrl).toHaveBeenCalledWith(`${URL}41`));
    el.querySelector("tr.azure-row")!.dispatchEvent(new MouseEvent("contextmenu"));
    expect(TestBed.inject(GithubPulls).detailKey()).toBeNull();
    expect(tauri.calls("github_pull_detail")).toEqual([]);
  });

  it("does not open another link", async () => {
    await render(AZURE);
    await TestBed.inject(AzurePulls).openUrl("https://evil.example/x");
    expect(opener.openUrl).not.toHaveBeenCalled();
  });

  it("leaves the inbox count alone", async () => {
    const { el } = await render(AZURE);
    const expected = inboxCount(deriveInbox(RESULT, null));
    expect(el.querySelector("[data-testid=count-inbox]")!.textContent).toBe(String(expected));
  });

  it("shows a setup problem once and other errors per repository", async () => {
    const login = "The Azure CLI is not logged in to Azure DevOps. Run: az login";
    const failed = (repo: string, kind: "not-logged-in" | "not-found", message: string) => ({
      root: `/src/${repo}`,
      repo,
      status: "error" as const,
      error: { kind },
      message,
    });
    const { el } = await render({
      viewer: null,
      repos: [
        failed("a/p/one", "not-logged-in", login),
        failed("a/p/two", "not-logged-in", login),
        failed("a/p/three", "not-found", "Not found."),
      ],
    });
    expect(
      [...el.querySelectorAll("[data-testid=azure-error]")].map((m) => m.textContent!.trim()),
    ).toEqual([login, "a/p/three: Not found."]);
  });

  it("reads again with Retry after a repository failed", async () => {
    const { fixture, el } = await render({
      viewer: null,
      repos: [
        {
          root: "/src/site",
          repo: "acme/Web/site",
          status: "error",
          error: { kind: "offline" },
          message: "Azure DevOps cannot be reached; check the network.",
        },
      ],
    });
    tauri.answer("azure_pulls", () => AZURE);
    el.querySelector<HTMLButtonElement>("[data-testid=azure-retry]")!.click();
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(el.querySelector("[data-testid=azure-pulls]")).not.toBeNull();
    });
    expect(tauri.calls("azure_pulls")).toHaveLength(2);
    expect(el.querySelector("[data-testid=azure-error], [data-testid=azure-retry]")).toBeNull();
  });

  it("says a failed command in plain words, with Retry", async () => {
    vi.spyOn(console, "error").mockImplementation(() => undefined);
    const failing = Promise.reject(new Error("task 7 panicked"));
    failing.catch(() => undefined);
    const { fixture, el } = await render(failing as never);
    fixture.detectChanges();
    expect(el.querySelector("[data-testid=azure-failed]")!.textContent!.trim()).toBe(
      "Could not read the Azure DevOps pull requests.",
    );
    expect(el.textContent).not.toContain("panicked");
    expect(el.querySelector<HTMLButtonElement>("[data-testid=azure-retry]")!.disabled).toBe(false);
  });

  it("is named Azure DevOps when no GitHub repository is known", async () => {
    const { el } = await render(AZURE, NO_GITHUB);
    expect(el.querySelector("h1")!.textContent).toBe("Azure DevOps");
    expect(el.querySelector("[data-testid=no-repos]")).toBeNull();
    const github = TestBed.runInInjectionContext(injectGithubTab);
    expect(specialTabItem(GITHUB_TAB, [], undefined, [], github)).toMatchObject({
      group: "Azure DevOps",
      title: "Azure DevOps pull requests",
    });
    TestBed.inject(UiState).selectGithubPage("issues");
    expect(specialTabItem(GITHUB_TAB, [], undefined, [], github)?.label).toBe("Issues");
  });

  it("keeps the name GitHub when both are known", async () => {
    const { el } = await render(AZURE);
    expect(el.querySelector("h1")!.textContent).toBe("GitHub");
    expect(TestBed.inject(AzurePulls).only()).toBe(false);
  });

  it("shows loading rows, not an empty text, and holds Refresh until az answers", async () => {
    let answer!: (result: AzurePullsResult) => void;
    const slow = new Promise<AzurePullsResult>((resolve) => (answer = resolve));
    const { fixture, el } = await render(slow as never, NO_GITHUB);
    const refresh = el.querySelector<HTMLButtonElement>("header button")!;
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(el.querySelector("[data-testid=azure-loading]")).not.toBeNull();
    });
    expect(el.querySelector("[data-testid=empty], [data-testid=no-repos]")).toBeNull();
    expect(refresh.disabled).toBe(true);
    answer(AZURE);
    await vi.waitFor(() => {
      fixture.detectChanges();
      expect(el.querySelector("[data-testid=azure-pulls]")).not.toBeNull();
    });
    expect(el.querySelector("[data-testid=azure-loading]")).toBeNull();
    expect(refresh.disabled).toBe(false);
  });

  it("lists GitHub pull requests while az has not answered", async () => {
    const { el } = await render(new Promise<never>(() => undefined) as never);
    expect(el.querySelectorAll("tbody tr.row").length).toBeGreaterThan(0);
    expect(el.querySelector("[data-testid=azure-pulls]")).toBeNull();
  });

  describe("agent actions", () => {
    const ACTIONS = {
      actions: [
        { id: "review", label: "Review", on: "pr", prompt: "p", source: "default" },
        {
          id: "resolve",
          label: "Resolve conflicts",
          on: "pr",
          prompt: "p",
          when: { conflicting: true },
          source: "default",
        },
        {
          id: "fix-checks",
          label: "Fix checks",
          on: "pr",
          prompt: "{log}",
          when: { checks: "failed" },
          source: "default",
        },
      ],
    };

    async function open(how: "button" | "contextmenu", pulls = AZURE) {
      tauri.answer("get_agent_actions", () => ACTIONS);
      const view = await render(pulls, NO_GITHUB);
      view.scope("all");
      await view.fixture.whenStable();
      view.fixture.detectChanges();
      const tr = view.el.querySelector<HTMLElement>("tr.azure-row")!;
      if (how === "button") tr.querySelector<HTMLElement>("[data-testid=row-menu]")!.click();
      else tr.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
      view.fixture.detectChanges();
      const entries = () =>
        [...view.el.querySelectorAll<HTMLElement>("[data-testid=menu-action]")].map((e) => [
          e.querySelector(".label")!.textContent!.trim(),
          e.getAttribute("title"),
        ]);
      return { ...view, tr, entries };
    }

    it.each(["button", "contextmenu"] as const)(
      "opens the menu of the row's actions by %s, not the browser",
      async (how) => {
        const { entries } = await open(how);
        expect(entries()).toEqual([
          ["Review", null],
          ["Fix checks", "The logs of Azure Pipelines are not read."],
        ]);
        expect(tauri.calls("get_agent_actions")).toContainEqual({ root: "/src/site" });
        expect(tauri.calls("scripts_list")).toEqual([]);
        expect(opener.openUrl).not.toHaveBeenCalled();
      },
    );

    it("puts the button between Check out and the browser button", async () => {
      const { tr } = await open("button");
      expect(
        [...tr.querySelectorAll("td.actions button")].map((b) => b.getAttribute("aria-label")),
      ).toEqual([null, "Agent actions for #41", "Open #41 in browser"]);
    });

    it("offers Resolve conflicts for a conflicting pull request", async () => {
      const conflicting: AzurePullsResult = {
        viewer: null,
        repos: [
          {
            root: "/src/site",
            repo: "acme/Web/site",
            status: "ok",
            pulls: [row(41, { conflicting: true })],
          },
        ],
      };
      const { entries } = await open("button", conflicting);
      expect(entries().map(([label]) => label)).toEqual(["Review", "Resolve conflicts"]);
    });

    it("shows the badge of a running agent; a click shows its pane", async () => {
      const { fixture, el } = await render(AZURE, NO_GITHUB);
      TestBed.inject(GithubPulls).scope.set("all");
      const runs = TestBed.inject(AgentRuns);
      const focus = vi.spyOn(runs, "focus").mockImplementation(() => undefined);
      runs.add({
        paneId: "p1",
        repo: "acme/Web/site",
        numbers: [41],
        actionId: "review",
        label: "Review",
      });
      runs.observe(new Map([["p1", "working"]]));
      fixture.detectChanges();
      const badges = el.querySelectorAll<HTMLElement>("tr.azure-row [data-testid=run-badge]");
      expect([...badges].map((b) => b.textContent!.trim())).toEqual(["Review running"]);
      badges[0].click();
      expect(focus).toHaveBeenCalledWith("p1");
      expect(opener.openUrl).not.toHaveBeenCalled();
    });
  });

  it("loads the actions and task worktrees of the work item roots", async () => {
    tauri.answer("azure_work_items", () => ({
      projects: [
        {
          project: "acme/Ops",
          repos: ["acme/Ops/infra"],
          roots: ["/src/infra"],
          itemUrl: "",
          status: "ok",
          items: [],
          truncated: false,
        },
      ],
    }));
    await render({ viewer: null, repos: [] }, NO_GITHUB);
    await vi.waitFor(() => {
      expect(tauri.calls("get_agent_actions")).toEqual([{ root: "/src/infra" }]);
      expect(tauri.calls("worktree_branches")).toEqual([{ dir: "/src/infra" }]);
    });
  });

  describe("check out", () => {
    const WT = { path: "/src/site-pr41", branch: "feat/a" };
    const ONE: AzurePullsResult = {
      viewer: null,
      repos: [
        {
          root: "/src/site",
          repo: "acme/Web/site",
          status: "ok",
          pulls: [
            row(41),
            row(42, { headRef: "feat/b" }),
            row(43, { headRef: "feat/a", isCrossRepository: true }),
          ],
        },
      ],
    };

    async function all(worktrees: () => unknown, pulls: AzurePullsResult = ONE) {
      tauri.answer("worktree_branches", worktrees);
      tauri.answer("create_space", () => ({ space_id: "s1", created: true }));
      const view = await render(pulls, NO_GITHUB);
      view.scope("all");
      const button = (nr: number, id: "open-space" | "check-out") =>
        view.el.querySelector<HTMLButtonElement>(
          `tr.azure-row[data-key$="#${nr}"] [data-testid=${id}]`,
        );
      const shown = async (nr: number, id: "open-space" | "check-out") =>
        vi.waitFor(() => {
          view.fixture.detectChanges();
          expect(button(nr, id)).not.toBeNull();
        });
      return { ...view, button, shown };
    }

    it("offers Open space for a checked out source branch, neither for a fork", async () => {
      const { button, shown } = await all(() => [WT]);
      await shown(41, "open-space");
      expect(button(41, "check-out")).toBeNull();
      expect(button(42, "check-out")).not.toBeNull();
      expect(button(42, "open-space")).toBeNull();
      expect(button(43, "check-out")).toBeNull();
      expect(button(43, "open-space")).toBeNull();
      expect(tauri.calls("worktree_branches")).toEqual([{ dir: "/src/site" }]);
    });

    it("opens the space of the worktree, not the browser", async () => {
      const { button, shown } = await all(() => [WT]);
      await shown(41, "open-space");
      button(41, "open-space")!.click();
      await vi.waitFor(() => expect(tauri.calls("create_space")).toHaveLength(1));
      expect(tauri.calls("create_space")[0]).toMatchObject({ cwd: WT.path, label: "#41" });
      expect(tauri.calls("pr_worktree")).toEqual([]);
      expect(opener.openUrl).not.toHaveBeenCalled();
    });

    it("checks out, opens the space and reads the worktrees again", async () => {
      let worktrees: unknown[] = [];
      tauri.answer("pr_worktree", () => {
        worktrees = [WT];
        return { ...WT, created: true };
      });
      const { button, shown } = await all(() => worktrees);
      button(41, "check-out")!.click();
      await shown(41, "open-space");
      expect(tauri.calls("pr_worktree")).toEqual([
        { repoDir: "/src/site", nr: 41, headRef: "feat/a" },
      ]);
      expect(tauri.calls("create_space")[0]).toMatchObject({ cwd: WT.path, label: "#41" });
      expect(tauri.calls("worktree_branches")).toHaveLength(2);
      expect(opener.openUrl).not.toHaveBeenCalled();
    });

    it("says why a check out failed and creates no space", async () => {
      tauri.answer("pr_worktree", () => {
        throw "the source branch feat/a of pull request #41 is not on origin";
      });
      const { button } = await all(() => []);
      const fail = vi.spyOn(TestBed.inject(SpaceActions), "fail");
      button(41, "check-out")!.click();
      await vi.waitFor(() => expect(tauri.calls("worktree_branches")).toHaveLength(2));
      expect(fail).toHaveBeenCalledWith(
        "Pull request #41: the source branch feat/a of pull request #41 is not on origin",
      );
      expect(tauri.calls("create_space")).toEqual([]);
      expect(opener.openUrl).not.toHaveBeenCalled();
    });

    it("leaves Check out when the worktrees cannot be read", async () => {
      const { button } = await all(() => {
        throw "git failed";
      });
      expect(button(41, "check-out")).not.toBeNull();
    });
  });
});
