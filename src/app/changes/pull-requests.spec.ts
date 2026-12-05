// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { EditorTabs } from "../core/editor-tabs";
import type { SpaceNode } from "../core/snapshot";
import type { SpaceRepo } from "../core/space-repos";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { UiState } from "../core/ui-state";
import { expectFocusInside, focusOpener, press } from "../ui/dialog-shell/dialog-contract";
import { GithubPulls } from "../github/pulls";
import type { PullState } from "./pull-request";
import { CreatePullRequests, RELATED_HEADING, crossLinkBody } from "./pull-requests";
import { PullRequestsDialog } from "./pull-requests-dialog";

const REPOS: SpaceRepo[] = ["helix", "app", "docs"].map((name) => ({
  owner: "o",
  repo: name,
  path: `/t/task/${name}`,
  branch: "feat/x",
}));

const READY: PullState = {
  branch: "feat/x",
  base: "main",
  pushed: true,
  existing: null,
};

function setup(states: Record<string, PullState | Error>, failCreate?: string) {
  const calls: Record<string, unknown>[] = [];
  let next = 10;
  const handlers: Record<string, (a: Record<string, unknown>) => unknown> = {
    changes_pr_state: (a) => {
      const s = states[a["dir"] as string];
      if (s instanceof Error) throw s;
      return s;
    },
    changes_create_pull_request: (a) => {
      if (a["dir"] === failCreate) throw new Error("gh failed");
      const name = String(a["dir"]).split("/").pop();
      return {
        number: next++,
        url: `https://github.com/o/${name}/pull/${next - 1}`,
      };
    },
    changes_update_pull_request_body: () => undefined,
  };
  const bridge = {
    invoke: vi.fn(async (cmd: string, args: Record<string, unknown> = {}) => {
      calls.push({ cmd, ...args });
      return handlers[cmd]?.(args);
    }),
  };
  const node: SpaceNode = {
    workspace: {
      space_id: "m",
      label: "Task",
      number: 1,
      agent_status: "idle",
      cwd: "/t/task",
      repos: REPOS,
    },
    rows: [],
  };
  const pulls = {
    load: vi.fn(async () => undefined),
    rows: signal<{ url: string }[]>([]),
    openDetail: vi.fn(async () => undefined),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      CreatePullRequests,
      { provide: TauriBridge, useValue: bridge },
      { provide: SpacesStore, useValue: { spaces: signal([node]) } },
      { provide: EditorTabs, useValue: { openGithub: vi.fn() } },
      { provide: UiState, useValue: { selectGithubPage: vi.fn() } },
      { provide: GithubPulls, useValue: pulls },
    ],
  });
  TestBed.overrideComponent(PullRequestsDialog, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/changes/pull-requests-dialog.html", "utf8"),
    },
  });
  const prs = TestBed.inject(CreatePullRequests);
  prs.dir.set("/t/task");
  return { prs, calls };
}

describe("crossLinkBody (#1439)", () => {
  const other = {
    repo: REPOS[1],
    number: 7,
    url: "https://github.com/o/app/pull/7",
  };

  it("lists the other pull requests below the body", () => {
    const out = crossLinkBody("Why.\n", [other]);
    expect(out).toBe(
      `Why.\n\n---\n${RELATED_HEADING}\n- o/app#7 https://github.com/o/app/pull/7\n`,
    );
  });

  it("leaves the body alone without others", () => {
    expect(crossLinkBody("Why.", [])).toBe("Why.");
  });
});

describe("CreatePullRequests (#1439)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("targets the repositories with a pushed branch and no pull request", async () => {
    const { prs } = setup({
      "/t/task/helix": READY,
      "/t/task/app": { ...READY, pushed: false },
      "/t/task/docs": {
        ...READY,
        existing: { number: 3, url: "https://github.com/o/docs/pull/3" },
      },
    });
    await prs.open();
    const d = prs.dialog()!;
    expect(d.targets.map((t) => t.repo.repo)).toEqual(["helix"]);
    expect(d.existing.map((p) => p.number)).toEqual([3]);
    expect(d.error).toBeNull();
  });

  it("says so when no repository can get a pull request", async () => {
    const { prs } = setup({
      "/t/task/helix": new Error("no gh"),
      "/t/task/app": { ...READY, branch: "main" },
      "/t/task/docs": { ...READY, pushed: false },
    });
    await prs.open();
    expect(prs.dialog()?.targets).toEqual([]);
    expect(prs.dialog()?.error).toContain("No repository");
  });

  it("opens one pull request per repository and cross-links the others in each body", async () => {
    const { prs, calls } = setup({
      "/t/task/helix": READY,
      "/t/task/app": READY,
      "/t/task/docs": {
        ...READY,
        existing: { number: 3, url: "https://github.com/o/docs/pull/3" },
      },
    });
    await prs.open();
    prs.patch({ title: " feat: x ", body: "Why." });
    await prs.create();
    const creates = calls.filter((c) => c["cmd"] === "changes_create_pull_request");
    expect(creates.map((c) => [c["dir"], c["title"], c["base"], c["body"]])).toEqual([
      ["/t/task/helix", "feat: x", "main", "Why."],
      ["/t/task/app", "feat: x", "main", "Why."],
    ]);
    const edits = calls.filter((c) => c["cmd"] === "changes_update_pull_request_body");
    expect(edits).toHaveLength(2);
    const helixBody = String(edits[0]["body"]);
    expect(edits[0]["dir"]).toBe("/t/task/helix");
    expect(helixBody).toContain("o/app#11");
    expect(helixBody).toContain("o/docs#3");
    expect(helixBody).not.toContain("o/helix#10");
    expect(prs.dialog()).toBeNull();
  });

  it("keeps the dialog when a repository fails and links what was created", async () => {
    const { prs, calls } = setup(
      { "/t/task/helix": READY, "/t/task/app": READY, "/t/task/docs": READY },
      "/t/task/app",
    );
    await prs.open();
    prs.patch({ title: "feat: x" });
    await prs.create();
    const d = prs.dialog()!;
    expect(d.creating).toBe(false);
    expect(d.error).toContain("app: Error: gh failed");
    expect(d.error).toContain("Created: o/helix#10");
    expect(d.targets.map((t) => t.repo.repo)).toEqual(["app", "docs"]);
    expect(calls.some((c) => c["cmd"] === "changes_update_pull_request_body")).toBe(false);
  });
});

describe("PullRequestsDialog (#1439)", () => {
  it("lists the repositories, moves the focus in and Escape returns it", async () => {
    const opener = focusOpener();
    const { prs } = setup({
      "/t/task/helix": READY,
      "/t/task/app": READY,
      "/t/task/docs": {
        ...READY,
        existing: { number: 3, url: "https://github.com/o/docs/pull/3" },
      },
    });
    await prs.open();
    const fixture = TestBed.createComponent(PullRequestsDialog);
    fixture.detectChanges();
    const root = fixture.nativeElement as HTMLElement;
    expectFocusInside(root);
    expect(root.querySelectorAll("li.target").length).toBe(2);
    expect(root.querySelector("li.existing")?.textContent).toContain("o/docs#3");
    press("Escape");
    fixture.detectChanges();
    expect(prs.dialog()).toBeNull();
    expect(document.activeElement).toBe(opener);
  });
});
