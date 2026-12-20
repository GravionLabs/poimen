// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { IssueFormPane } from "./issue-form/issue-form";
import type { RepoIssues } from "./issues";
import { IssuesSection } from "./issues-section";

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

function repo(name: string, asOf?: string | null): RepoIssues {
  const issue = {
    number: 1,
    title: "title",
    url: `https://github.com/${name}/issues/1`,
    state: "OPEN" as const,
    labels: [],
    assignees: [],
    milestone: null,
    parent: null,
    subTotal: 0,
    subCompleted: 0,
    prs: [],
  };
  return {
    root: `/src/${name}`,
    repo: name,
    status: "ok",
    truncated: false,
    issues: [issue],
    asOf,
  };
}

describe("age of a repository copy", () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-20T10:03:00Z") });
    tauri.reset();
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({ providers: [{ provide: UI_STORAGE, useValue: null }] });
  });
  afterEach(() => {
    TestBed.resetTestingModule();
    vi.useRealTimers();
  });

  it("shows the age with the exact time as the tooltip, and none without a time", async () => {
    tauri.answer("github_issues", () => [
      repo("o/n", "2026-12-20T10:00:00Z"),
      repo("o/k"),
      repo("o/j", null),
    ]);
    TestBed.overrideComponent(IssueFormPane, {
      set: { templateUrl: undefined, styleUrl: undefined, template: "", imports: [] },
    });
    TestBed.overrideComponent(IssuesSection, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/github/issues-section.html", "utf8"),
      },
    });
    const fixture = TestBed.createComponent(IssuesSection);
    await fixture.whenStable();
    fixture.detectChanges();

    const headings = [...(fixture.nativeElement as HTMLElement).querySelectorAll("h3")];
    const ages = headings.map((h) => h.querySelector<HTMLElement>("[data-testid=repo-age]"));
    expect(ages.map((a) => a?.textContent!.trim())).toEqual([
      "updated 3 min ago",
      undefined,
      undefined,
    ]);
    ages[0]!.dispatchEvent(new MouseEvent("mouseenter"));
    await vi.waitFor(() =>
      expect(document.body.querySelector("[role=tooltip]")?.textContent).toContain(
        new Date("2026-12-20T10:00:00Z").toLocaleString(),
      ),
    );
  });
});
