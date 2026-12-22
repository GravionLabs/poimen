// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { GITHUB_TAB } from "../core/editor-tabs";
import { UiState } from "../core/ui-state";
import { tauri } from "../core/tauri.mock";
import { specialTabItem } from "../tab-bar-special";
import { injectGithubTab } from "./github-tab";
import { RESULT } from "../../testing/github-pulls-fixture";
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
    reviewDecision: null,
    reviewRequests: [],
    checks: { state: "none", passed: 0, failed: 0, pending: 0 },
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

  it("lists them with draft, checks and votes, without size or write actions", async () => {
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
    expect(table.querySelector("[data-testid=row-menu], [data-testid=check-out]")).toBeNull();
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
});
