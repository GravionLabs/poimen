// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import type { SpaceNode } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { DEFAULT_SETTINGS, SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { UI_STORAGE } from "../core/ui-state";
import { Sidebar } from "./sidebar";
import { DEFAULT_SIDEBAR_ROWS, type SidebarRows } from "../core/sidebar-rows";
import { inlineSpaceCard } from "./space-card.mock";

const space: SpaceNode = {
  workspace: { space_id: "w1", label: "One", number: 1, agent_status: "idle" },
  rows: [
    {
      pane: { terminal_id: "w1:p1", tab_id: "w1:t1", space_id: "w1", agent_status: "idle" },
      tab: "t",
      name: "shell",
      worktree: false,
      branch: "feat/x",
    },
  ],
};

async function render(
  workspace: SidebarRows["workspace"],
  opts: { onBase?: boolean; showBase?: boolean; none?: boolean; loaded?: boolean } = {},
): Promise<HTMLElement> {
  const node: SpaceNode = {
    ...space,
    rows: space.rows.map((r) => ({ ...r, onBase: opts.onBase ?? false })),
  };
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: SpacesStore,
        useValue: {
          spaces: signal(opts.none ? [] : [node]),
          loaded: signal(opts.loaded ?? true),
          disconnected: signal<string | null>(null),
          ensureBackend: vi.fn(),
        },
      },
      {
        provide: SettingsStore,
        useValue: {
          settings: signal({
            ...DEFAULT_SETTINGS,
            sidebarRows: { ...DEFAULT_SIDEBAR_ROWS, workspace },
            sidebarShowBaseBranch: opts.showBase ?? false,
          }),
          writeError: signal(null),
        },
      },
      { provide: TauriBridge, useValue: { openUrl: vi.fn() } },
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
  const fixture = TestBed.createComponent(Sidebar);
  for (let i = 0; i < 3; i++) {
    fixture.detectChanges();
    await fixture.whenStable();
  }
  return fixture.nativeElement as HTMLElement;
}

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

describe("Sidebar card lines", () => {
  it("shows the header and the details line of a card by default", async () => {
    const root = await render(DEFAULT_SIDEBAR_ROWS.workspace);
    expect(root.querySelector("header")!.textContent).toContain("One");
    expect(root.querySelector(".details")!.textContent).toContain("feat/x");
  });

  it("shows the branch token of a space off the base branch", async () => {
    const root = await render(DEFAULT_SIDEBAR_ROWS.workspace);
    expect(root.querySelector(".details")!.textContent).toContain("feat/x");
  });

  it("leaves the branch token out on the base branch unless showBaseBranch is set", async () => {
    const hidden = await render(DEFAULT_SIDEBAR_ROWS.workspace, { onBase: true });
    expect(hidden.textContent).not.toContain("feat/x");
    const shown = await render(DEFAULT_SIDEBAR_ROWS.workspace, { onBase: true, showBase: true });
    expect(shown.textContent).toContain("feat/x");
  });
});

describe("Sidebar empty state (#1444)", () => {
  const empty = (root: HTMLElement) => root.querySelector(".cards-empty")?.textContent?.trim();

  it("says that there are no spaces yet", async () => {
    expect(empty(await render(DEFAULT_SIDEBAR_ROWS.workspace, { none: true }))).toBe(
      "No spaces yet",
    );
  });

  it("says nothing before the first snapshot", async () => {
    const root = await render(DEFAULT_SIDEBAR_ROWS.workspace, { none: true, loaded: false });
    expect(empty(root)).toBeUndefined();
  });

  it("says that the filter matches nothing when there are spaces", async () => {
    const root = await render(DEFAULT_SIDEBAR_ROWS.workspace);
    const filter = root.querySelector<HTMLInputElement>("input.filter")!;
    filter.value = "zzz";
    filter.dispatchEvent(new Event("input"));
    await vi.waitFor(() => expect(empty(root)).toBe("No matching spaces"));
  });
});
