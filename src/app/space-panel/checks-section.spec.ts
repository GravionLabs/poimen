// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { BranchPull, Space } from "../core/snapshot";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import type { DetailCheck } from "../github/pulls";
import { ActiveSpace } from "./active-space";
import { ChecksSection } from "./checks-section";

const opened = vi.hoisted(() => vi.fn(async () => {}));
vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: opened }));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const RUN = "https://github.com/o/r/actions/runs/1/job/2";

const CHECKS: DetailCheck[] = [
  { name: "build", state: "passing", url: "https://github.com/o/r/actions/runs/1/job/1" },
  { name: "test", state: "failing", url: RUN },
  { name: "lint", state: "pending", url: null },
  { name: "docs", state: "skipped", url: null },
  { name: "odd", state: "failing", url: "javascript:alert(1)" },
];

const pull = (over: Partial<BranchPull> = {}): BranchPull => ({
  number: 12,
  title: "Add the thing",
  url: "https://github.com/o/r/pull/12",
  state: "open",
  isDraft: false,
  checks: { state: "failing", passed: 1, failed: 2, pending: 1 },
  headSha: "abc",
  ...over,
});

async function render(over: Partial<BranchPull> = {}) {
  const space = signal<Space | undefined>({
    space_id: "a",
    label: "a",
    number: 1,
    agent_status: "unknown",
    cwd: "/repo",
  });
  const pulls = signal(new Map([["/repo", pull(over)]]));
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: ActiveSpace, useValue: { space } },
      { provide: SpacesStore, useValue: { pulls } },
    ],
  });
  TestBed.overrideComponent(ChecksSection, { set: { styleUrl: undefined, styles: [] } });
  const fixture = TestBed.createComponent(ChecksSection);
  const el = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    for (let i = 0; i < 3; i++) {
      TestBed.tick();
      await fixture.whenStable();
      await Promise.resolve();
    }
    fixture.detectChanges();
  };
  await settle();
  const rows = () =>
    [...el.querySelectorAll(".check")].map((li) => [
      li.querySelector(".name")!.textContent!.trim(),
      li.querySelector(".result")!.textContent!.trim(),
    ]);
  return { el, settle, pulls, rows };
}

beforeEach(() => {
  tauri.reset();
  opened.mockClear();
  tauri.answer("github_pull_detail", () => ({ checks: CHECKS }));
});

describe("space panel: checks", () => {
  it("shows the pull request number, its state and each check with its result", async () => {
    const { el, rows } = await render();
    expect(tauri.calls("github_pull_detail")).toEqual([{ root: "/repo", number: 12 }]);
    expect(el.querySelector(".number")?.textContent?.trim()).toBe("#12");
    expect(el.querySelector("hx-tag")?.textContent?.trim()).toBe("open");
    expect(rows()).toEqual([
      ["build", "passing"],
      ["test", "failing"],
      ["lint", "pending"],
      ["docs", "skipped"],
      ["odd", "failing"],
    ]);
  });

  it.each([
    [{ isDraft: true }, "draft"],
    [{ state: "merged" as const }, "merged"],
    [{ state: "closed" as const }, "closed"],
  ])("names the state %j", async (over, state) => {
    const { el } = await render(over);
    expect(el.querySelector("hx-tag")?.textContent?.trim()).toBe(state);
  });

  it("links a failed check with a web address to its log, and nothing else", async () => {
    const { el } = await render();
    const links = [...el.querySelectorAll<HTMLButtonElement>(".check .log")];
    expect(links.map((l) => l.getAttribute("aria-label"))).toEqual(["Open the log of test"]);
    links[0].click();
    expect(opened).toHaveBeenCalledWith(RUN);
  });

  it("opens the pull request from its number", async () => {
    const { el } = await render();
    el.querySelector<HTMLButtonElement>(".number")!.click();
    expect(opened).toHaveBeenCalledWith("https://github.com/o/r/pull/12");
  });

  it("reads the checks again only when the pull request changed", async () => {
    const { settle, pulls, rows } = await render();
    pulls.set(new Map([["/repo", pull()]]));
    await settle();
    expect(tauri.calls("github_pull_detail")).toHaveLength(1);
    tauri.answer("github_pull_detail", () => ({
      checks: [{ name: "test", state: "passing", url: RUN }],
    }));
    pulls.set(
      new Map([
        ["/repo", pull({ checks: { state: "passing", passed: 1, failed: 0, pending: 0 } })],
      ]),
    );
    await settle();
    expect(tauri.calls("github_pull_detail")).toHaveLength(2);
    expect(rows()).toEqual([["test", "passing"]]);
  });

  it("says when there are no checks", async () => {
    tauri.answer("github_pull_detail", () => ({ checks: [] }));
    const { el } = await render();
    expect(el.textContent).toContain("No checks.");
  });

  it("shows why GitHub could not be read, with a retry", async () => {
    tauri.answer("github_pull_detail", () => {
      throw { kind: "offline" };
    });
    const { el, settle, rows } = await render();
    expect(el.querySelector("hx-message")?.textContent).toContain("GitHub is not reachable");
    tauri.answer("github_pull_detail", () => ({ checks: CHECKS }));
    el.querySelector<HTMLButtonElement>(".retry")!.click();
    await settle();
    expect(rows()).toHaveLength(5);
  });
});
