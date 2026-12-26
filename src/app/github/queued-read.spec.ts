// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { UI_STORAGE } from "../core/ui-state";
import { tauri } from "../core/tauri.mock";
import { AzurePulls } from "./azure-pulls";
import { AzureWorkItems } from "./azure-work-items";
import { GithubIssues } from "./issues";
import { GithubMilestones } from "./milestones";
import { GithubPulls } from "./pulls";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

beforeEach(() => {
  tauri.reset();
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: UI_STORAGE,
        useValue: { getItem: () => null, setItem: () => {} },
      },
    ],
  });
});

/** Answers `command` only when the test says so, one answer per call in order. */
function held(command: string): ((value: unknown) => void)[] {
  const answers: ((value: unknown) => void)[] = [];
  tauri.answer(command, () => new Promise((resolve) => answers.push(resolve)));
  return answers;
}

/** Waits until `command` was called `n` times. */
const called = (command: string, n: number) =>
  vi.waitFor(() => expect(tauri.calls(command)).toHaveLength(n));

const issuesOf = (repo: string) => [
  { root: `/src/${repo}`, repo, status: "ok", issues: [], truncated: false },
];

describe("GithubIssues: a filter change during a load", () => {
  it("reads again with the new filter and never shows the old answer under it", async () => {
    const answers = held("github_issues");
    const issues = TestBed.inject(GithubIssues);
    const first = issues.load();
    const switched = issues.setState("closed");
    await called("github_issues", 1);

    answers[0](issuesOf("o/open"));
    await called("github_issues", 2);
    expect(issues.result()).toBeNull();
    expect(issues.loading()).toBe(true);

    answers[1](issuesOf("o/closed"));
    await Promise.all([first, switched]);
    expect(tauri.calls("github_issues")[1]).toMatchObject({ closed: true });
    expect(issues.repoNames()).toEqual(["o/closed"]);
    expect(issues.loading()).toBe(false);
  });

  it("runs once more, not once per request, and keeps a requested fresh read", async () => {
    const answers = held("github_issues");
    const issues = TestBed.inject(GithubIssues);
    const loads = [issues.load(), issues.load(true, true), issues.load()];
    await called("github_issues", 1);
    answers[0](issuesOf("o/a"));
    await called("github_issues", 2);
    answers[1](issuesOf("o/b"));
    await Promise.all(loads);

    expect(tauri.calls("github_issues")).toHaveLength(2);
    expect(tauri.calls("github_issues")[0]).not.toHaveProperty("force");
    expect(tauri.calls("github_issues")[1]).toMatchObject({ force: true });
  });

  it("still runs the requested read after a failed one", async () => {
    let n = 0;
    tauri.answer("github_issues", () => {
      if (++n === 1) throw new Error("offline");
      return issuesOf("o/n");
    });
    const issues = TestBed.inject(GithubIssues);
    await Promise.all([issues.load(), issues.load()]);

    expect(issues.repoNames()).toEqual(["o/n"]);
    expect(issues.error()).toBeNull();
  });
});

describe("the other GitHub lists: a load asked for during a load", () => {
  const repo = (name: string, list: string) => ({
    root: `/src/${name}`,
    repo: name,
    status: "ok",
    [list]: [],
  });
  const cases = [
    {
      command: "github_pulls",
      store: () => TestBed.inject(GithubPulls),
      answer: (name: string) => ({
        viewer: "jk",
        repos: [repo(name, "pulls")],
      }),
      shown: () => TestBed.inject(GithubPulls).repoNames(),
    },
    {
      command: "github_milestones",
      store: () => TestBed.inject(GithubMilestones),
      answer: (name: string) => [repo(name, "milestones")],
      shown: () => TestBed.inject(GithubMilestones).repoNames(),
    },
    {
      command: "azure_pulls",
      store: () => TestBed.inject(AzurePulls),
      answer: (name: string) => ({
        viewer: "jk",
        repos: [repo(name, "pulls")],
      }),
      shown: () => TestBed.inject(AzurePulls).repoNames(),
    },
    {
      command: "azure_work_items",
      store: () => TestBed.inject(AzureWorkItems),
      answer: (name: string) => ({
        projects: [
          {
            project: name,
            repos: [],
            roots: [],
            itemUrl: "",
            status: "ok",
            items: [],
            truncated: false,
          },
        ],
      }),
      shown: () =>
        TestBed.inject(AzureWorkItems)
          .groups()
          .map((g) => g.project),
    },
  ];

  it.each(cases)("$command runs once more and shows its answer", async (c) => {
    const answers = held(c.command);
    const store = c.store();
    const loads = [store.load(), store.load()];
    await called(c.command, 1);
    answers[0](c.answer("o/old"));
    await called(c.command, 2);
    answers[1](c.answer("o/new"));
    await Promise.all(loads);

    expect(c.shown()).toEqual(["o/new"]);
    expect(store.loading()).toBe(false);
  });
});
