// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { Deliver } from "./deliver";
import { DeliverView } from "./deliver-view";
import type { DeliverRead } from "./deliver-status";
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
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

beforeEach(() => tauri.reset());

const text = (el: Element | null) => el?.textContent?.replace(/\s+/g, " ").trim() ?? "";
const AT = Date.parse("2026-11-08T12:00:00Z");
const FOUR: DeliverRead = {
  kind: "events",
  runs: JSON.parse(readFileSync("src/app/deliver/fixtures/runs-milestone.json", "utf8")),
};

const issue = (number: number, extra: Record<string, unknown> = {}) => ({
  number,
  title: `Issue ${number}`,
  url: `https://github.com/GravionLabs/demo/issues/${number}`,
  state: "OPEN",
  labels: [],
  assignees: [],
  milestone: "M014.1 Runs view",
  parent: null,
  subTotal: 0,
  subCompleted: 0,
  prs: [],
  ...extra,
});

describe("Runs view: context rows of the milestone overview (#2081)", () => {
  it("shows a parent outside the milestone as a muted context row above its child", async () => {
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [{ provide: UI_STORAGE, useValue: { getItem: () => null, setItem: () => {} } }],
    });
    TestBed.overrideComponent(DeliverView, {
      set: {
        templateUrl: undefined,
        styleUrl: undefined,
        template: readFileSync("src/app/deliver/deliver-view.html", "utf8"),
      },
    });
    tauri.answer("github_milestones", () => [
      {
        root: "/r",
        repo: "GravionLabs/demo",
        status: "ok",
        milestones: [
          {
            number: 14,
            title: "M014.1 Runs view",
            url: "https://github.com/GravionLabs/demo/milestone/14",
            dueOn: null,
            description: "",
            open: 1,
            closed: 0,
            current: true,
          },
        ],
      },
    ]);
    tauri.answer("github_issues", (args) => [
      {
        root: "/r",
        repo: "GravionLabs/demo",
        status: "ok",
        truncated: false,
        issues: args?.["closed"]
          ? []
          : [
              issue(50, { milestone: "M013", state: "OPEN" }),
              issue(51, { parent: { repo: "GravionLabs/demo", number: 50 }, labels: ["pbi"] }),
            ],
      },
    ]);
    const fixture = TestBed.createComponent(DeliverView);
    const el = fixture.nativeElement as HTMLElement;
    const show = async () => {
      await fixture.whenStable();
      fixture.detectChanges();
    };
    await show();
    vi.spyOn(TestBed.inject(Overview) as unknown as { dirs(): string[] }, "dirs").mockReturnValue([
      "/r",
    ]);
    TestBed.inject(Deliver).apply("/r", FOUR);
    TestBed.inject(Deliver).now.set(AT);
    await TestBed.inject(Overview).load();
    await show();
    (el.querySelector("[data-testid=milestone-toggle]") as HTMLElement).click();
    await show();

    const rows = [...el.querySelectorAll("[data-testid=overview-issue]")];
    const parent = rows.find((r) =>
      text(r.querySelector("[data-testid=issue-link]")).startsWith("#50"),
    )!;
    expect(parent.getAttribute("data-state")).toBe("context");
    expect(parent.classList.contains("context")).toBe(true);
    expect(text(parent.querySelector("[data-testid=issue-state]"))).toBe("context");
    const child = rows.find((r) =>
      text(r.querySelector("[data-testid=issue-link]")).startsWith("#51"),
    )!;
    expect(parent.contains(child)).toBe(true);
    expect(child.getAttribute("data-state")).toBe("next");
  });
});
