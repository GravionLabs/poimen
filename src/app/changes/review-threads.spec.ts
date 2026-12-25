// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { openUrl } from "@tauri-apps/plugin-opener";
import { afterEach, beforeAll, beforeEach, describe, expect, it, onTestFinished, vi } from "vitest";
import { Attention } from "../core/attention";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE, type UiStorage } from "../core/ui-state";
import type { ChangeList } from "./changes";
import { ChangesView } from "./changes-view";
import {
  ReviewThreads,
  threadLocation,
  type ReviewThread,
  type ThreadsResult,
} from "./review-threads";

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

const LIST: ChangeList = {
  base: "origin/release/next",
  scope: "base",
  from: "abc123",
  files: [
    {
      path: "src/a.ts",
      old_path: null,
      status: "modified",
      additions: 1,
      deletions: 1,
      binary: false,
      staged: false,
      conflicted: false,
    },
  ],
};
const URL = "https://github.com/o/n/pull/7#discussion_r1";

function thread(id: string, body: string, over: Partial<ReviewThread> = {}): ReviewThread {
  return {
    id,
    path: "lib/list.ts",
    line: 12,
    startLine: 12,
    originalLine: 12,
    side: "right",
    outdated: false,
    comments: [{ author: "octocat", body, createdAt: "2026-12-22T12:00:00Z", url: URL }],
    ...over,
  };
}

const answer = (threads: ReviewThread[], more = false): ThreadsResult => ({
  state: "ok",
  number: 7,
  more,
  threads,
});

const prState = (over: Record<string, unknown> = {}) => ({
  provider: "github",
  branch: "feat/x",
  base: "main",
  pushed: true,
  existing: { number: 7, url: "https://github.com/o/n/pull/7" },
  prBase: null,
  ...over,
});

beforeEach(() => {
  tauri.reset();
  vi.mocked(openUrl).mockClear();
  vi.useFakeTimers({ toFake: ["Date"], now: new Date("2026-12-25T12:00:00Z") });
  tauri.answer("changes_list", () => structuredClone(LIST));
  tauri.answer("changes_file", () => ({ state: "binary" }));
  tauri.answer("changes_pr_state", () => prState());
  const store: Record<string, string> = {};
  const storage = {
    getItem: (k: string) => store[k] ?? null,
    setItem: (k: string, v: string) => void (store[k] = v),
  } as UiStorage;
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: storage },
      { provide: SpacesStore, useValue: { panes: signal(new Map()) } },
      { provide: Attention, useValue: new Attention() },
    ],
  });
});
afterEach(() => {
  TestBed.resetTestingModule();
  vi.useRealTimers();
});

function open(dir = "/repo"): ComponentFixture<ChangesView> {
  const fixture = TestBed.createComponent(ChangesView);
  fixture.componentRef.setInput("dir", dir);
  fixture.detectChanges();
  return fixture;
}

async function until(fixture: ComponentFixture<ChangesView>, check: () => void): Promise<void> {
  await vi.waitFor(() => {
    fixture.detectChanges();
    check();
  });
}

const el = (f: ComponentFixture<ChangesView>) => f.nativeElement as HTMLElement;
const panel = (f: ComponentFixture<ChangesView>) =>
  el(f).querySelector<HTMLElement>("app-review-threads-panel");
/** The texts of the panel's elements, one space between two of them. */
function panelText(f: ComponentFixture<ChangesView>): string {
  const root = panel(f);
  if (!root) return "";
  const walker = document.createTreeWalker(root, NodeFilter.SHOW_TEXT);
  const texts: string[] = [];
  while (walker.nextNode()) texts.push(walker.currentNode.textContent?.trim() ?? "");
  return texts.filter(Boolean).join(" ");
}
const button = (root: HTMLElement, name: string) =>
  [...root.querySelectorAll("button")].filter((b) => b.textContent?.trim() === name);
const threadCalls = () => tauri.calls("changes_review_threads");

describe("review threads in the Changes tab", () => {
  it("reads once when the tab opens and again on Refresh", async () => {
    tauri.answer("changes_review_threads", () => answer([thread("T1", "Sort first.")]));
    const f = open();
    await until(f, () => expect(panelText(f)).toContain("Sort first."));
    await f.whenStable();
    expect(threadCalls()).toEqual([{ dir: "/repo", number: 7 }]);
    el(f).querySelector<HTMLButtonElement>('button[aria-label="Refresh"]')!.click();
    await until(f, () => expect(threadCalls()).toHaveLength(2));
    await f.whenStable();
    expect(threadCalls()).toHaveLength(2);
  });

  it.each([
    ["no pull request", { existing: null }],
    ["no `existing` field", { existing: undefined }],
    ["Azure DevOps", { provider: "azure-devops" }],
  ])("makes no call with %s", async (_name, over) => {
    tauri.answer("changes_pr_state", () => prState(over));
    const f = open();
    await until(f, () => expect(tauri.calls("changes_pr_state")).not.toHaveLength(0));
    await f.whenStable();
    f.detectChanges();
    expect(threadCalls()).toEqual([]);
    expect(panel(f)).toBeNull();
  });

  it("shows number, count, location, author, age and text", async () => {
    const ghost = thread("T2", "Gone.", {
      comments: [{ author: null, body: "Gone.", createdAt: "2026-12-25T11:00:00Z", url: URL }],
    });
    tauri.answer("changes_review_threads", () => answer([thread("T1", "Sort first."), ghost]));
    const f = open();
    await until(f, () => expect(panel(f)).not.toBeNull());
    expect(panelText(f)).toContain("Review threads #7 2");
    expect(panelText(f)).toContain("lib/list.ts:12 @octocat 3d Sort first.");
    expect(panelText(f)).toContain("@ghost 1h Gone.");
    expect(panel(f)!.querySelector('ul[aria-label="Review threads"]')).not.toBeNull();
    expect(panelText(f)).not.toContain("Only the first 100");
  });

  it("shows Markdown and HTML as text", async () => {
    const body =
      '![x](https://example.com/a.png) <img src="https://example.com/b.png"> [l](https://example.com)';
    tauri.answer("changes_review_threads", () => answer([thread("T1", body)]));
    const f = open();
    await until(f, () => expect(panelText(f)).toContain(body));
    expect(panel(f)!.querySelectorAll("img, a")).toHaveLength(0);
  });

  it("opens a GitHub URL and has no button for another one", async () => {
    const other = thread("T2", "Elsewhere.", {
      comments: [
        {
          author: "octocat",
          body: "Elsewhere.",
          createdAt: "2026-12-22T12:00:00Z",
          url: "https://example.com/x",
        },
      ],
    });
    tauri.answer("changes_review_threads", () => answer([thread("T1", "Sort first."), other]));
    const f = open();
    await until(f, () => expect(panelText(f)).toContain("Elsewhere."));
    const buttons = button(panel(f)!, "Open on GitHub");
    expect(buttons).toHaveLength(1);
    buttons[0].click();
    expect(vi.mocked(openUrl).mock.calls).toEqual([[URL]]);
  });

  it("says that only the first 100 threads are shown", async () => {
    tauri.answer("changes_review_threads", () => answer([thread("T1", "Sort first.")], true));
    const f = open();
    await until(f, () => expect(panelText(f)).toContain("Only the first 100 threads are shown."));
  });

  it("notes a failed read, keeps the diff and drops the note with the next good one", async () => {
    let fail = false;
    tauri.answer("changes_review_threads", () =>
      fail ? Promise.reject({ kind: "offline" }) : answer([thread("T1", "Sort first.")]),
    );
    const f = open();
    await until(f, () => expect(panel(f)).not.toBeNull());
    const refresh = () =>
      el(f).querySelector<HTMLButtonElement>('button[aria-label="Refresh"]')!.click();
    const note =
      "Review threads of #7 could not be read: GitHub is not reachable. Check the network connection.";
    fail = true;
    refresh();
    await until(f, () => expect(el(f).textContent).toContain(note));
    expect(panel(f)).toBeNull();
    expect(el(f).querySelector('[aria-label="Changed files"]')).not.toBeNull();
    fail = false;
    await f.whenStable();
    refresh();
    await until(f, () => expect(panelText(f)).toContain("Sort first."));
    expect(el(f).textContent).not.toContain("could not be read");
  });

  it("drops the answer of an older read", async () => {
    let first!: (r: ThreadsResult) => void;
    let calls = 0;
    tauri.answer("changes_review_threads", () =>
      ++calls === 1
        ? new Promise<ThreadsResult>((resolve) => (first = resolve))
        : answer([thread("T2", "Newer.")]),
    );
    const refresh = vi.spyOn(ReviewThreads.prototype, "refresh");
    onTestFinished(() => refresh.mockRestore());
    const f = open();
    await until(f, () => expect(threadCalls()).toHaveLength(1));
    const older = refresh.mock.results[refresh.mock.calls.findIndex(([, n]) => n === 7)];
    el(f).querySelector<HTMLButtonElement>('button[aria-label="Refresh"]')!.click();
    await until(f, () => expect(panelText(f)).toContain("Newer."));
    first(answer([thread("T1", "Older.")]));
    await older.value;
    f.detectChanges();
    expect(panelText(f)).toContain("Newer.");
    expect(panelText(f)).not.toContain("Older.");
  });

  it("drops the threads of the directory before and never reads its number for the new one", async () => {
    tauri.answer("changes_pr_state", (args) =>
      args?.["dir"] === "/repo" ? prState() : new Promise(() => undefined),
    );
    tauri.answer("changes_review_threads", () => answer([thread("T1", "Sort first.")]));
    const f = open();
    await until(f, () => expect(panel(f)).not.toBeNull());
    f.componentRef.setInput("dir", "/other");
    await until(f, () => expect(panel(f)).toBeNull());
    await f.whenStable();
    expect(threadCalls()).toEqual([{ dir: "/repo", number: 7 }]);
  });

  it("shows each directory its own threads", async () => {
    tauri.answer("changes_review_threads", (args) =>
      answer([thread("T1", args?.["dir"] === "/t/task/helix" ? "For helix." : "For app.")]),
    );
    const helix = open("/t/task/helix");
    const app = open("/t/task/app");
    await until(helix, () => expect(panelText(helix)).toContain("For helix."));
    await until(app, () => expect(panelText(app)).toContain("For app."));
    expect(panelText(helix)).not.toContain("For app.");
  });
});

describe("threadLocation", () => {
  it.each<[string, Partial<ReviewThread>]>([
    ["lib/list.ts:12", {}],
    ["lib/list.ts:20-22", { startLine: 20, line: 22 }],
    ["lib/list.ts:12 (removed lines)", { side: "left" }],
    ["lib/list.ts:40 (outdated)", { outdated: true, originalLine: 40 }],
    ["lib/list.ts", { line: null, startLine: null }],
  ])("says %s", (expected, over) => {
    expect(threadLocation(thread("T1", "x", over))).toBe(expected);
  });
});
