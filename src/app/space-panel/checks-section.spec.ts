// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import type { BranchPull, Space } from "../core/snapshot";
import { PullWatch, type PullWatchInfo } from "../core/pull-watch";
import { SpaceActions } from "../core/space-actions";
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
      { provide: SpaceActions, useValue: { fail } },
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
  const pullWatch = TestBed.inject(PullWatch);
  const toggle = () => el.querySelector<HTMLInputElement>("label.watch input");
  const line = () => el.querySelector("label.watch + .note")?.textContent?.trim() ?? null;
  return { el, settle, pulls, rows, pullWatch, toggle, line };
}

const fail = vi.fn();

const watched = (over: Partial<PullWatchInfo> = {}): PullWatchInfo => ({
  space_id: "a",
  host: "github.com",
  repo: "o/r",
  number: 12,
  since_ms: 1,
  terminal_id: "t1",
  prompts: 0,
  ...over,
});

beforeEach(() => {
  tauri.reset();
  opened.mockClear();
  fail.mockClear();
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

  /** A view whose server lists `watches`. */
  async function renderWatched(watches: PullWatchInfo[], over: Partial<BranchPull> = {}) {
    tauri.answer("pr_watch_list", () => ({ watches }));
    const view = await render(over);
    await view.pullWatch.read();
    await view.settle();
    return view;
  }

  it("shows the switch Watch pull request, off by default, and switches it on and off", async () => {
    tauri.answer("pr_watch_set", (args) => ({
      watches: args?.["number"] ? [watched()] : [],
    }));
    const { el, settle, toggle, line } = await renderWatched([]);
    expect(el.querySelector("label.watch")?.textContent?.trim()).toBe("Watch pull request");
    expect(toggle()!.checked).toBe(false);
    expect(line()).toBeNull();
    expect(tauri.calls("pr_watch_set")).toEqual([]);
    toggle()!.click();
    await settle();
    expect(tauri.calls("pr_watch_set")).toEqual([{ spaceId: "a", number: 12 }]);
    expect(toggle()!.checked).toBe(true);
    toggle()!.click();
    await settle();
    expect(tauri.calls("pr_watch_set")[1]).toEqual({ spaceId: "a" });
    expect(toggle()!.checked).toBe(false);
  });

  it.each([
    ["the watch of another number", watched({ number: 11 })],
    ["an ended watch", watched({ ended: "merged" })],
  ])("is off for %s", async (_name, watch) => {
    const { toggle } = await renderWatched([watch]);
    expect(toggle()!.checked).toBe(false);
  });

  it("shows no switch for a closed pull request without a watch, but one with a watch", async () => {
    expect((await renderWatched([], { state: "closed" })).toggle()).toBeNull();
    const { toggle, line } = await renderWatched([watched({ ended: "closed" })], {
      state: "closed",
    });
    expect(toggle()!.checked).toBe(false);
    expect(line()).toBe("The watch ended: the pull request was closed.");
  });

  it.each<[Partial<PullWatchInfo>, string]>([
    [{ ended: "merged" }, "The watch ended: the pull request was merged."],
    [{ error: "gh is not installed" }, "The watch does nothing now: gh is not installed."],
    [{ terminal_id: undefined }, "This space has no agent to prompt."],
    [{ waiting: "the agent is working" }, "A prompt waits: the agent is working."],
  ])("says why the watch does nothing: %j", async (over, reason) => {
    const { line } = await renderWatched([watched(over)]);
    expect(line()).toBe(reason);
  });

  it("disables the switch for a pull request from a fork and says why", async () => {
    const { toggle, line } = await renderWatched([], {
      isCrossRepository: true,
    });
    expect(toggle()!.disabled).toBe(true);
    expect(line()).toBe("A pull request from a fork is not watched.");
  });

  it("toasts a failed change and shows the state of the server again", async () => {
    tauri.answer("pr_watch_set", () => {
      throw "server.json could not be written";
    });
    const { settle, toggle } = await renderWatched([]);
    toggle()!.click();
    await settle();
    expect(fail).toHaveBeenCalledWith("Watch pull request: server.json could not be written");
    expect(toggle()!.checked).toBe(false);
  });
});
