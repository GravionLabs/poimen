// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { SpaceNode } from "../core/snapshot";
import type { SpaceIssue } from "../core/space-issue";
import { SpacesStore } from "../core/spaces-store";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { UI_STORAGE } from "../core/ui-state";
import { SplitPane } from "../ui/helix-candidates/split-pane/split-pane";
import { SplitPaneStub } from "../ui/helix-candidates/split-pane/split-pane.testing";
import { Sidebar } from "./sidebar";
import { inlineSpaceCard } from "./space-card.mock";

const ISSUE: SpaceIssue = { number: 12, url: "https://github.com/o/r/issues/12" };

const space = (issue?: SpaceIssue): SpaceNode => ({
  workspace: {
    space_id: "w1",
    label: "One",
    number: 1,
    agent_status: "idle",
    ...(issue ? { issue } : {}),
  },
  rows: [],
});

async function setup(issue?: SpaceIssue) {
  TestBed.resetTestingModule();
  const openUrl = vi.fn(async () => undefined);
  TestBed.configureTestingModule({
    providers: [
      {
        provide: SpacesStore,
        useValue: {
          spaces: signal([space(issue)]),
          disconnected: signal<string | null>(null),
          ensureBackend: vi.fn(),
        },
      },
      {
        provide: SettingsStore,
        useValue: { settings: signal(DEFAULT_SETTINGS), writeError: signal(null) },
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
  for (let i = 0; i < 3; i++) {
    fixture.detectChanges();
    await fixture.whenStable();
  }
  return { root: fixture.nativeElement as HTMLElement, openUrl };
}

describe("space card issue chip (#1478)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  it("shows the issue icon and number as a link button with tooltip and name", async () => {
    const { root } = await setup(ISSUE);
    const link = root.querySelector<HTMLButtonElement>("button.pr-link")!;
    expect(link.textContent?.trim()).toBe("#12");
    expect(link.querySelector("app-icon path")?.getAttribute("d")).toContain("a10 10");
    expect(link.title).toBe("Issue #12: https://github.com/o/r/issues/12");
    expect(link.getAttribute("aria-label")).toBe("Open issue #12");
    expect(link.closest(".pr-chip")?.hasAttribute("data-checks")).toBe(false);
  });

  it("opens the issue in the browser on a click", async () => {
    const { root, openUrl } = await setup(ISSUE);
    root.querySelector<HTMLButtonElement>("button.pr-link")!.click();
    expect(openUrl).toHaveBeenCalledWith(ISSUE.url);
  });

  it("never opens a url that is not on github.com", async () => {
    const { root, openUrl } = await setup({ number: 1, url: "https://evil.example/issues/1" });
    root.querySelector<HTMLButtonElement>("button.pr-link")!.click();
    expect(openUrl).not.toHaveBeenCalled();
  });

  it("shows no chip for a space without a linked issue", async () => {
    const { root } = await setup();
    expect(root.querySelector("button.pr-link")).toBeNull();
  });
});
