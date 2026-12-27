// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { Injector, runInInjectionContext, signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { EditorTabs } from "../core/editor-tabs";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { GithubPulls } from "../github/pulls";
import { Changes } from "./changes";
import { CreatePullRequest, type PullState } from "./pull-request";
import { PullRequestDialog } from "./pull-request-dialog";

const READY: PullState = {
  branch: "feat/x",
  base: "release/next",
  pushed: true,
  existing: null,
};

function setup(state: PullState | Error = READY, harness: string | null = "claude") {
  const calls: Record<string, unknown>[] = [];
  const handlers: Record<string, (args: Record<string, unknown>) => unknown> = {
    changes_pr_state: () => {
      if (state instanceof Error) throw state;
      return state;
    },
    changes_draft_pull_request: () => ({ title: "feat(x): add y", body: "Why." }),
    changes_create_pull_request: () => ({ number: 9, url: "https://github.com/o/n/pull/9" }),
  };
  const bridge = {
    invoke: vi.fn(async (cmd: string, args: Record<string, unknown> = {}) => {
      calls.push({ cmd, ...args });
      return handlers[cmd]?.(args);
    }),
  };
  const pulls = {
    load: vi.fn(async () => undefined),
    rows: signal([{ url: "https://github.com/o/n/pull/9", number: 9 }]),
    openDetail: vi.fn(async () => undefined),
  };
  const tabs = { openGithub: vi.fn() };
  const ui = { selectGithubPage: vi.fn() };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      CreatePullRequest,
      { provide: TauriBridge, useValue: bridge },
      {
        provide: Changes,
        useValue: {
          dir: signal("/w/p"),
          messageHarness: signal(harness),
          prBase: signal<string | null>(null),
          refresh: vi.fn(async () => undefined),
        },
      },
      { provide: EditorTabs, useValue: tabs },
      { provide: UiState, useValue: ui },
      { provide: GithubPulls, useValue: pulls },
    ],
  });
  TestBed.overrideComponent(PullRequestDialog, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/changes/pull-request-dialog.html", "utf8"),
    },
  });
  const pr = TestBed.inject(CreatePullRequest);
  return { pr, bridge, calls, pulls, tabs, ui, handlers, changes: TestBed.inject(Changes) };
}

describe("CreatePullRequest (#996)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("offers the dialog only for a pushed branch without an open pull request", async () => {
    const cases: [PullState, boolean][] = [
      [READY, true],
      [{ ...READY, pushed: false }, false],
      [{ ...READY, existing: { number: 1, url: "u" } }, false],
      [{ ...READY, branch: null }, false],
      [{ ...READY, branch: "release/next" }, false],
    ];
    for (const [state, expected] of cases) {
      const { pr } = setup(state);
      await pr.load();
      expect(pr.canCreate(), JSON.stringify(state)).toBe(expected);
    }
  });

  it("hides the button when the state cannot be read", async () => {
    const { pr } = setup(new Error("no gh"));
    await pr.load();
    expect(pr.canCreate()).toBe(false);
  });

  it("drafts title and body with the harness for the chosen base", async () => {
    const { pr, calls } = setup();
    await pr.load();
    pr.open();
    pr.patch({ base: "main" });
    await pr.draftWithAgent();
    expect(calls.find((c) => c["cmd"] === "changes_draft_pull_request")).toMatchObject({
      dir: "/w/p",
      harness: "claude",
      base: "main",
    });
    expect(pr.dialog()).toMatchObject({ title: "feat(x): add y", body: "Why.", drafting: false });
  });

  it("keeps the fields when the draft fails", async () => {
    const { pr, handlers } = setup();
    handlers["changes_draft_pull_request"] = () => {
      throw "claude failed: no";
    };
    await pr.load();
    pr.open();
    pr.patch({ title: "mine", body: "my body" });
    await pr.draftWithAgent();
    expect(pr.dialog()).toMatchObject({
      title: "mine",
      body: "my body",
      error: "claude failed: no",
      drafting: false,
    });
  });

  it("creates the pull request, then opens its detail", async () => {
    const { pr, calls, pulls, tabs, ui } = setup();
    await pr.load();
    pr.open();
    pr.patch({ title: " feat: y ", body: "text", draft: true });
    await pr.create();
    expect(calls.find((c) => c["cmd"] === "changes_create_pull_request")).toMatchObject({
      dir: "/w/p",
      base: "release/next",
      title: "feat: y",
      body: "text",
      draft: true,
    });
    expect(pr.dialog()).toBeNull();
    expect(ui.selectGithubPage).toHaveBeenCalledWith("pulls");
    expect(tabs.openGithub).toHaveBeenCalled();
    expect(pulls.openDetail).toHaveBeenCalledWith(expect.objectContaining({ number: 9 }));
  });

  it("shows a gh error in the dialog and loses nothing", async () => {
    const { pr, handlers, tabs } = setup();
    handlers["changes_create_pull_request"] = () => {
      throw "a pull request for branch feat/x already exists";
    };
    await pr.load();
    pr.open();
    pr.patch({ title: "t", body: "b", draft: true });
    await pr.create();
    expect(pr.dialog()).toMatchObject({
      title: "t",
      body: "b",
      draft: true,
      creating: false,
      error: "a pull request for branch feat/x already exists",
    });
    expect(tabs.openGithub).not.toHaveBeenCalled();
  });

  it("does not create without a title", async () => {
    const { pr, calls } = setup();
    await pr.load();
    pr.open();
    await pr.create();
    expect(calls.some((c) => c["cmd"] === "changes_create_pull_request")).toBe(false);
  });

  it("cancelling a draft stops the call", async () => {
    const { pr, calls, handlers } = setup();
    let release: (v: unknown) => void = () => undefined;
    handlers["changes_draft_pull_request"] = () => new Promise((r) => (release = r));
    await pr.load();
    pr.open();
    const running = pr.draftWithAgent();
    await pr.cancelDraft();
    release({ title: "late", body: "" });
    await running;
    expect(calls.some((c) => c["cmd"] === "changes_generate_cancel")).toBe(true);
    expect(pr.dialog()).toMatchObject({ title: "", drafting: false });
  });

  it("cancelling the draft of one tab leaves the one of another tab cancellable", async () => {
    const { pr, handlers } = setup();
    // The one map of running generations of the backend: cancel ends the call it finds.
    const running = new Map<string, (v: unknown) => void>();
    handlers["changes_draft_pull_request"] = (args) =>
      new Promise((r) => running.set(String(args["id"]), r));
    handlers["changes_generate_cancel"] = (args) => {
      running.get(String(args["id"]))?.({ title: "cancelled", body: "" });
      return running.delete(String(args["id"]));
    };
    const other = runInInjectionContext(TestBed.inject(Injector), () => new CreatePullRequest());
    for (const tab of [pr, other]) {
      await tab.load();
      tab.open();
    }
    const first = pr.draftWithAgent();
    const second = other.draftWithAgent();
    expect(running.size).toBe(2);

    await pr.cancelDraft();
    await first;
    expect(running.size).toBe(1);
    expect(other.dialog()).toMatchObject({ drafting: true });

    await other.cancelDraft();
    await second;
    expect(running.size).toBe(0);
  });
});

describe("CreatePullRequest on Azure DevOps (#1001)", () => {
  const AZURE: PullState = { ...READY, provider: "azure-devops", error: null };
  const AZ_URL = "https://dev.azure.com/acme/FLEX%20Business/_git/web/pullrequest/42";

  it("creates through the same command and does not open the GitHub tab", async () => {
    const { pr, calls, handlers, tabs, ui, pulls } = setup(AZURE);
    handlers["changes_create_pull_request"] = () => ({ number: 42, url: AZ_URL });
    await pr.load();
    expect(pr.canCreate()).toBe(true);
    pr.open();
    pr.patch({ title: "feat: y", body: "text" });
    await pr.create();
    expect(calls.find((c) => c["cmd"] === "changes_create_pull_request")).toMatchObject({
      dir: "/w/p",
      base: "release/next",
      title: "feat: y",
    });
    expect(pr.dialog()).toBeNull();
    expect(ui.selectGithubPage).not.toHaveBeenCalled();
    expect(tabs.openGithub).not.toHaveBeenCalled();
    expect(pulls.openDetail).not.toHaveBeenCalled();
  });

  it("keeps the button without az and shows the error with its fix in the dialog", async () => {
    const error = "The Azure CLI is not logged in to Azure DevOps. Run: az login";
    const { pr } = setup({ ...AZURE, error });
    await pr.load();
    expect(pr.canCreate()).toBe(true);
    pr.open();
    expect(pr.dialog()).toMatchObject({ provider: "azure-devops", error });
    const fixture = TestBed.createComponent(PullRequestDialog);
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    expect(root.querySelector(".error")?.textContent).toContain("Run: az login");
    expect(root.textContent).not.toMatch(/token|password/i);
  });
});

describe("PullRequestDialog (#996)", () => {
  it("moves the focus in, has the Draft checkbox and Escape returns the focus", async () => {
    const opener = focusOpener();
    const { pr } = setup();
    await pr.load();
    pr.open();
    const fixture = TestBed.createComponent(PullRequestDialog);
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    expectFocusInside(root);
    expect(root.querySelector<HTMLInputElement>("input.draft")?.type).toBe("checkbox");
    expect(root.textContent).toContain("Draft with agent");
    press("Escape");
    fixture.detectChanges();
    expect(pr.dialog()).toBeNull();
    expect(document.activeElement).toBe(opener);
  });

  it("hides Draft with agent without a harness", async () => {
    const { pr } = setup(READY, null);
    await pr.load();
    pr.open();
    const fixture = TestBed.createComponent(PullRequestDialog);
    fixture.detectChanges();
    expect((fixture.nativeElement as HTMLElement).textContent).not.toContain("Draft with agent");
  });
});

describe("stacking on another pull request (#1341)", () => {
  const STACKED: PullState = {
    ...READY,
    stackBases: [
      { number: 4, branch: "feat/lower" },
      { number: 6, branch: "feat/other" },
    ],
  };

  it("lists the base branch and the head branches of open pull requests", async () => {
    const { pr } = setup(STACKED);
    await pr.load();
    pr.open();
    const fixture = TestBed.createComponent(PullRequestDialog);
    fixture.detectChanges();
    const options = [...(fixture.nativeElement as HTMLElement).querySelectorAll("datalist option")];
    expect(options.map((o) => [o.getAttribute("value"), o.textContent!.trim()])).toEqual([
      ["release/next", "Base branch"],
      ["feat/lower", "Stack on #4"],
      ["feat/other", "Stack on #6"],
    ]);
    expect(
      (fixture.nativeElement as HTMLElement).querySelector("input.base")!.getAttribute("list"),
    ).toBe("pull-request-bases");
  });

  it("creates the pull request with the picked head branch as the base", async () => {
    const { pr, calls } = setup(STACKED);
    await pr.load();
    pr.open();
    pr.patch({ base: "feat/lower", title: "feat: top" });
    await pr.create();
    expect(calls.find((c) => c["cmd"] === "changes_create_pull_request")).toMatchObject({
      base: "feat/lower",
    });
  });

  it("makes the Changes diff use the pull request base and reads the list again once", async () => {
    const { pr, changes } = setup({
      ...STACKED,
      existing: { number: 5, url: "u", base: "feat/lower" },
      prBase: "feat/lower",
    });
    await pr.load();
    expect(changes.prBase()).toBe("feat/lower");
    expect(changes.refresh).toHaveBeenCalledTimes(1);
    await pr.load();
    expect(changes.refresh).toHaveBeenCalledTimes(1);
  });

  it("leaves the diff on the branch's own base without a pull request", async () => {
    const { pr, changes } = setup({ ...READY, prBase: null });
    await pr.load();
    expect(changes.prBase()).toBeNull();
    expect(changes.refresh).not.toHaveBeenCalled();
  });
});
