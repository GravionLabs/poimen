// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { BranchPull, SpaceNode } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { UI_STORAGE } from "../core/ui-state";
import { SplitPane } from "../ui/helix-candidates/split-pane/split-pane";
import { SplitPaneStub } from "../ui/helix-candidates/split-pane/split-pane.testing";
import { Sidebar } from "./sidebar";
import { DEFAULT_SIDEBAR_ROWS } from "./spaces";
import { inlineSpaceCard } from "./space-card.mock";

const pull = (over: Partial<BranchPull> = {}): BranchPull => ({
  number: 123,
  title: "Add the thing",
  url: "https://github.com/o/r/pull/123",
  state: "open",
  isDraft: false,
  checks: { state: "failing", passed: 3, failed: 1, pending: 0 },
  ...over,
});

const space = (pr: BranchPull): SpaceNode => ({
  workspace: { space_id: "w1", label: "One", number: 1, agent_status: "idle" },
  rows: [
    {
      pane: {
        terminal_id: "w1:p1",
        tab_id: "w1:t1",
        space_id: "w1",
        agent_status: "idle",
      },
      tab: "t",
      name: "shell",
      worktree: false,
      branch: "feat/x",
      pr,
    },
  ],
});

async function setup(pr: BranchPull) {
  TestBed.resetTestingModule();
  const openUrl = vi.fn(async () => undefined);
  const settings = signal({
    ...DEFAULT_SETTINGS,
    sidebarRows: {
      ...DEFAULT_SIDEBAR_ROWS,
      workspace: [[{ token: "name" }, { token: "pr" }]],
    },
  });
  TestBed.configureTestingModule({
    providers: [
      {
        provide: SpacesStore,
        useValue: {
          spaces: signal([space(pr)]),
          disconnected: signal<string | null>(null),
          ensureBackend: vi.fn(),
        },
      },
      {
        provide: SettingsStore,
        useValue: { settings, writeError: signal(null) },
      },
      { provide: TauriBridge, useValue: { openUrl } },
      { provide: UI_STORAGE, useValue: null },
    ],
  });
  inlineSpaceCard();
  TestBed.overrideComponent(Sidebar, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/sidebar/sidebar.html", "utf8"),
    },
  });
  TestBed.overrideComponent(Sidebar, {
    remove: { imports: [SplitPane] },
    add: { imports: [SplitPaneStub] },
  });
  const fixture = TestBed.createComponent(Sidebar);
  const selected: string[] = [];
  fixture.componentInstance.selected.subscribe((p) => selected.push(p.terminal_id));
  for (let i = 0; i < 3; i++) {
    fixture.detectChanges();
    await fixture.whenStable();
  }
  return { root: fixture.nativeElement as HTMLElement, openUrl, selected };
}

describe("Sidebar pr token", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  it("renders the icon and number as a link button with tooltip, tint and name", async () => {
    const { root } = await setup(pull());
    const link = root.querySelector<HTMLButtonElement>("button.pr-link")!;
    expect(link.textContent?.trim()).toBe("#123");
    expect(link.querySelector("app-icon:not(.check-icon)")).not.toBeNull();
    expect(link.querySelector(".check-icon path")?.getAttribute("d")).toBe("M18 6 6 18");
    expect(link.title).toBe("#123 Add the thing (open)\nChecks: failing (3 passed, 1 failed)");
    expect(link.getAttribute("aria-label")).toBe("Open pull request: #123, open, checks failing");
    expect(link.closest(".pr-chip")?.getAttribute("data-checks")).toBe("failing");
  });

  it("draws the icon of a merged, closed or draft pull request", async () => {
    const drawn = async (over: Partial<BranchPull>) => {
      const link = (await setup(pull(over))).root.querySelector(".pr-link")!;
      return [
        link.getAttribute("data-state"),
        [...link.querySelectorAll("app-icon:not(.check-icon) path")]
          .map((p) => p.getAttribute("d"))
          .join(" "),
      ];
    };
    const merged = await drawn({ state: "merged" });
    const closed = await drawn({ state: "closed" });
    const draft = await drawn({ isDraft: true });
    expect([merged[0], closed[0], draft[0]]).toEqual(["merged", "closed", "draft"]);
    expect(merged[1]).toContain("M6 21V9a9 9 0 0 0 9 9");
    expect(closed[1]).toContain("m21 3-6 6");
    expect(draft[1]).toContain("M18 6V5");
  });

  it("opens the pull request in the browser on a click, without selecting the row", async () => {
    const { root, openUrl, selected } = await setup(pull());
    root.querySelector<HTMLButtonElement>(".pr-link")!.click();
    expect(openUrl).toHaveBeenCalledWith("https://github.com/o/r/pull/123");
    expect(selected).toEqual([]);
  });

  it("shows the pull request of an Azure DevOps branch and opens it", async () => {
    const url = "https://dev.azure.com/acme/FLEX%20Business/_git/web/pullrequest/41";
    const { root, openUrl } = await setup(
      pull({
        number: 41,
        url,
        isDraft: true,
        checks: { state: "pending", passed: 1, failed: 0, pending: 2 },
      }),
    );
    const link = root.querySelector<HTMLButtonElement>("button.pr-link")!;
    expect(link.textContent?.trim()).toBe("#41");
    expect(link.getAttribute("data-state")).toBe("draft");
    expect(link.closest(".pr-chip")?.getAttribute("data-checks")).toBe("pending");
    link.click();
    expect(openUrl).toHaveBeenCalledWith(url);
  });

  it("never opens a url that is not on GitHub or Azure DevOps", async () => {
    const { root, openUrl } = await setup(pull({ url: "https://evil.example/pull/1" }));
    root.querySelector<HTMLButtonElement>(".pr-link")!.click();
    expect(openUrl).not.toHaveBeenCalled();
  });
});
