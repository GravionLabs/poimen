// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { DeliverView } from "./deliver-view";
import { Overview } from "./overview";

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
afterEach(() => TestBed.resetTestingModule());

describe("Runs view: icons of issue labels", () => {
  it("marks an issue with the icons of its labels, named for screen readers", async () => {
    tauri.reset();
    tauri.answer("github_milestones", () => [
      {
        root: "/r",
        repo: "o/r",
        status: "ok",
        milestones: [
          { number: 1, title: "M1", url: "u", dueOn: null, open: 1, closed: 0, current: true },
        ],
      },
    ]);
    tauri.answer("github_issues", (args) => [
      {
        root: "/r",
        repo: "o/r",
        status: "ok",
        truncated: false,
        issues: args?.["closed"]
          ? []
          : [
              {
                number: 1,
                title: "One",
                url: "https://github.com/o/r/issues/1",
                state: "OPEN",
                labels: ["pbi", "needs-decision", "docs"],
                assignees: [],
                milestone: "M1",
                parent: null,
                subTotal: 0,
                subCompleted: 0,
                prs: [],
              },
            ],
      },
    ]);
    TestBed.configureTestingModule({ providers: [{ provide: UI_STORAGE, useValue: null }] });
    TestBed.overrideComponent(DeliverView, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/deliver/deliver-view.html", "utf8"),
      },
    });
    const overview = TestBed.inject(Overview);
    vi.spyOn(overview as unknown as { dirs(): string[] }, "dirs").mockReturnValue(["/r"]);
    const fixture = TestBed.createComponent(DeliverView);
    const el = fixture.nativeElement as HTMLElement;
    await overview.load();
    await fixture.whenStable();
    fixture.detectChanges();
    el.querySelector<HTMLElement>("[data-testid=milestone-toggle]")!.click();
    await fixture.whenStable();
    fixture.detectChanges();

    const icons = [...el.querySelectorAll("[data-testid=issue-label-icon]")];
    expect(icons.map((i) => [i.getAttribute("role"), i.getAttribute("aria-label")])).toEqual([
      ["img", "pbi"],
      ["img", "needs-decision"],
    ]);
  });
});
