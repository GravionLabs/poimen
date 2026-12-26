// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import {
  PULL_WATCH_POLL_MS,
  PullWatch,
  watchMarkText,
  watchReason,
  type PullWatchInfo,
} from "./pull-watch";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { tauri } from "./tauri.mock";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const watch = (over: Partial<PullWatchInfo> = {}): PullWatchInfo => ({
  space_id: "a",
  host: "github.com",
  repo: "o/r",
  number: 12,
  since_ms: 1,
  terminal_id: "t1",
  prompts: 0,
  ...over,
});

let sessionStart: () => void;
const fail = vi.fn();
const unsubscribe = vi.fn();

function service(): PullWatch {
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: SpacesStore,
        useValue: {
          onSessionStart: (listener: () => void) => ((sessionStart = listener), unsubscribe),
        },
      },
      { provide: SpaceActions, useValue: { fail } },
    ],
  });
  const pullWatch = TestBed.inject(PullWatch);
  pullWatch.start();
  return pullWatch;
}

/** Lets pending answers arrive. */
const settle = () => vi.advanceTimersByTimeAsync(0);

beforeEach(() => {
  vi.useFakeTimers();
  tauri.reset();
  fail.mockClear();
});

afterEach(() => {
  TestBed.resetTestingModule();
  vi.useRealTimers();
});

describe("watches of pull requests", () => {
  it("reads at the start of a session and every 5 seconds while there is a watch", async () => {
    let watches = [watch()];
    tauri.answer("pr_watch_list", () => ({ watches }));
    const pullWatch = service();
    expect(tauri.calls("pr_watch_list")).toHaveLength(0);
    sessionStart();
    await settle();
    expect(pullWatch.watches().get("a")?.number).toBe(12);
    expect(pullWatch.ofTerminal("t1")?.number).toBe(12);
    await vi.advanceTimersByTimeAsync(PULL_WATCH_POLL_MS);
    expect(tauri.calls("pr_watch_list")).toHaveLength(2);
    watches = [];
    await vi.advanceTimersByTimeAsync(PULL_WATCH_POLL_MS);
    expect(pullWatch.watches().size).toBe(0);
    await vi.advanceTimersByTimeAsync(PULL_WATCH_POLL_MS * 3);
    expect(tauri.calls("pr_watch_list")).toHaveLength(3);
  });

  it("does not poll without a watch", async () => {
    tauri.answer("pr_watch_list", () => ({ watches: [] }));
    service();
    sessionStart();
    await vi.advanceTimersByTimeAsync(PULL_WATCH_POLL_MS * 3);
    expect(tauri.calls("pr_watch_list")).toHaveLength(1);
  });

  it("keeps the watches when a read fails", async () => {
    tauri.answer("pr_watch_list", () => ({ watches: [watch()] }));
    const pullWatch = service();
    sessionStart();
    await settle();
    tauri.answer("pr_watch_list", () => {
      throw "no server";
    });
    await vi.advanceTimersByTimeAsync(PULL_WATCH_POLL_MS);
    expect(pullWatch.watches().size).toBe(1);
  });

  it("switches on with the number and off without one", async () => {
    tauri.answer("pr_watch_set", (args) => ({
      watches: args?.["number"] ? [watch()] : [],
    }));
    const pullWatch = service();
    await pullWatch.set("a", 12);
    expect(pullWatch.watches().size).toBe(1);
    await pullWatch.set("a");
    expect(pullWatch.watches().size).toBe(0);
    expect(tauri.calls("pr_watch_set")).toEqual([{ spaceId: "a", number: 12 }, { spaceId: "a" }]);
  });

  it("toasts a failed change and reads the server's state again", async () => {
    tauri.answer("pr_watch_set", () => {
      throw "no GitHub repository";
    });
    tauri.answer("pr_watch_list", () => ({ watches: [watch({ number: 11 })] }));
    const pullWatch = service();
    await pullWatch.set("a", 12);
    expect(fail).toHaveBeenCalledWith("Watch pull request: no GitHub repository");
    expect(pullWatch.watches().get("a")?.number).toBe(11);
  });

  it("drops the answer of a read that was sent before a change", async () => {
    let answer: (value: unknown) => void = () => {};
    tauri.answer("pr_watch_list", () => new Promise((resolve) => (answer = resolve)));
    tauri.answer("pr_watch_set", () => ({ watches: [watch()] }));
    const pullWatch = service();
    const read = pullWatch.read();
    await pullWatch.set("a", 12);
    answer({ watches: [] });
    await read;
    expect(pullWatch.watches().size).toBe(1);
  });

  it("sends the changes one after the other", async () => {
    const answers: ((value: unknown) => void)[] = [];
    tauri.answer("pr_watch_set", () => new Promise((resolve) => answers.push(resolve)));
    const pullWatch = service();
    void pullWatch.set("a", 12);
    const off = pullWatch.set("a");
    await settle();
    expect(tauri.calls("pr_watch_set")).toHaveLength(1);
    answers[0]({ watches: [watch()] });
    await settle();
    expect(tauri.calls("pr_watch_set")).toHaveLength(2);
    answers[1]({ watches: [] });
    await off;
    expect(pullWatch.watches().size).toBe(0);
  });
});

describe("the reason of a watch", () => {
  it.each<[Partial<PullWatchInfo>, string | null]>([
    [{}, null],
    [{ ended: "closed" }, "The watch ended: the pull request was closed."],
    [{ ended: "merged" }, "The watch ended: the pull request was merged."],
    [{ ended: "fork" }, "A pull request from a fork is not watched."],
    [{ ended: "not_found" }, "The watch ended: GitHub does not know this pull request."],
    [
      { ended: "no_new_commit" },
      "The watch ended: the agent was prompted several times without a new commit.",
    ],
    [
      { ended: "prompt_limit" },
      "The watch ended: the limit of prompts for one pull request is reached.",
    ],
    [{ error: "gh is not installed" }, "The watch does nothing now: gh is not installed."],
    [{ terminal_id: undefined }, "This space has no agent to prompt."],
    [{ waiting: "the agent is working" }, "A prompt waits: the agent is working."],
    // The first that applies.
    [
      { ended: "merged", error: "x", terminal_id: undefined },
      "The watch ended: the pull request was merged.",
    ],
    [
      {
        error: "gh is not logged in to GitHub",
        terminal_id: undefined,
        waiting: "y",
      },
      "The watch does nothing now: gh is not logged in to GitHub.",
    ],
    [{ terminal_id: undefined, waiting: "y" }, "This space has no agent to prompt."],
  ])("for %j is %s", (over, reason) => {
    expect(watchReason(watch(over))).toBe(reason);
  });

  it("names the mark with the number and the reason", () => {
    expect(watchMarkText(watch())).toBe("Watching pull request #12");
    expect(watchMarkText(watch({ waiting: "the agent is working" }))).toBe(
      "Watching pull request #12: A prompt waits: the agent is working.",
    );
    expect(watchMarkText(watch({ ended: "closed" }))).toBe(
      "Watch of pull request #12 ended: the pull request was closed.",
    );
    expect(watchMarkText(watch({ ended: "fork" }))).toBe(
      "Watch of pull request #12 ended: A pull request from a fork is not watched.",
    );
  });
});
