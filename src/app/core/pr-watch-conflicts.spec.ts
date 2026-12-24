// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { AgentActions, FORK_REASON, type ActionTarget } from "../github/agent-actions";
import { NotificationCenter, type PullRef } from "./notification-center";
import { CONFLICT_WATCH_MS, PrWatch, startedConflicts } from "./pr-watch";
import type { BranchPull, SpaceNode } from "./snapshot";
import { Sounds } from "./sounds";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";

const space: SpaceNode = {
  workspace: { space_id: "s", label: "my space", number: 1, agent_status: "idle", cwd: "/a" },
  rows: [],
};
const pull = (over: Partial<BranchPull> = {}): BranchPull => ({
  number: 12,
  title: "Add the thing",
  url: "u",
  state: "open",
  isDraft: false,
  checks: { state: "none", passed: 0, failed: 0, pending: 0 },
  headSha: "a",
  baseRef: "release/next",
  mergeable: "MERGEABLE",
  ...over,
});
const watched = (over: Partial<BranchPull> = {}) => [{ space, dir: "/a", pull: pull(over) }];
const ref = (over: Partial<PullRef> = {}): PullRef => ({
  number: 12,
  title: "Add the thing",
  url: "u",
  sha: "a",
  label: "my space",
  paneId: "",
  dir: "/a",
  branch: "feat/a",
  base: "release/next",
  crossRepo: false,
  ...over,
});

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => {
  TestBed.resetTestingModule();
  vi.useRealTimers();
});

function setup(offered: { enabled: boolean; reason: string | null } | null = null) {
  const pulls = signal<ReadonlyMap<string, BranchPull>>(new Map());
  const store = { spaces: signal([space]), pulls, refreshPulls: vi.fn(() => Promise.resolve()) };
  const action = { id: "resolve-conflicts" };
  const actions = {
    load: vi.fn(() => Promise.resolve()),
    offered: vi.fn((targets: ActionTarget[]) =>
      offered && targets[0].conflicting ? [{ action, ...offered }] : [],
    ),
    run: vi.fn(() => Promise.resolve(null)),
  };
  const spaces = { notify: vi.fn() };
  const sounds = { notifyResult: vi.fn() };
  const bridge = { invoke: vi.fn(() => Promise.resolve({ owner: "o", name: "r" })) };
  TestBed.configureTestingModule({
    providers: [
      { provide: SpacesStore, useValue: store },
      { provide: AgentActions, useValue: actions },
      { provide: SpaceActions, useValue: spaces },
      { provide: Sounds, useValue: sounds },
      { provide: TauriBridge, useValue: bridge },
    ],
  });
  const watch = TestBed.inject(PrWatch);
  const center = TestBed.inject(NotificationCenter);
  return { watch, center, store, pulls, actions, action, spaces };
}

describe("startedConflicts", () => {
  const at = (mergeable: BranchPull["mergeable"], sha = "a") => [{ key: "u", sha, mergeable }];
  const clean = new Map([["u", false]]);

  it("reports a change to CONFLICTING, also one a new head commit brings", () => {
    expect(startedConflicts(clean, new Set(), at("CONFLICTING", "b")).started).toEqual([
      { key: "u", sha: "b" },
    ]);
  });

  it("is silent for a head commit that was reported", () => {
    expect(startedConflicts(clean, new Set(["u@a"]), at("CONFLICTING")).started).toEqual([]);
  });

  it("is silent for a conflict at the first look and for one that stays", () => {
    const first = startedConflicts(new Map(), new Set(), at("CONFLICTING"));
    expect(first.started).toEqual([]);
    expect(startedConflicts(first.next, new Set(), at("CONFLICTING", "b")).started).toEqual([]);
  });

  it("keeps what it saw over UNKNOWN, a missing value, a failed read and no head commit", () => {
    for (const seen of [clean, new Map([["u", true]])]) {
      for (const pulls of [at("UNKNOWN"), at(undefined), [], at("CONFLICTING", "")]) {
        const gap = startedConflicts(seen, new Set(), pulls);
        expect(gap.started).toEqual([]);
        expect(gap.next).toEqual(seen);
      }
    }
  });
});

describe("PrWatch conflicts", () => {
  it("records one entry per pull request and head commit", () => {
    const { watch, center } = setup();
    watch.observe(watched(), 1);
    watch.observe(watched({ mergeable: "CONFLICTING" }), 2);
    watch.observe(watched({ mergeable: "UNKNOWN" }), 3);
    watch.observe(watched({ mergeable: "CONFLICTING" }), 4);
    watch.observe(watched(), 5);
    watch.observe(watched({ mergeable: "CONFLICTING" }), 6);
    expect(center.entries()).toHaveLength(1);
    expect(center.entries()[0]).toMatchObject({
      status: "blocked",
      label: "my space",
      message: "#12 conflicts with release/next: Add the thing",
      time: 2,
      conflict: { url: "u", sha: "a", dir: "/a", base: "release/next" },
    });
    watch.observe(watched({ headSha: "b" }), 7);
    watch.observe(watched({ headSha: "b", mergeable: "CONFLICTING" }), 8);
    expect(center.entries()).toHaveLength(2);
  });

  it("gives no entry for a conflict there at the first look", () => {
    const { watch, center } = setup();
    watch.observe(watched({ mergeable: "UNKNOWN" }), 1);
    watch.observe(watched({ mergeable: "CONFLICTING" }), 2);
    expect(center.entries()).toEqual([]);
  });

  it("gives no entry without a mergeable state, as for Azure DevOps", () => {
    const { watch, center } = setup();
    watch.observe(watched(), 1);
    watch.observe(watched({ mergeable: undefined }), 2);
    expect(center.entries()).toEqual([]);
  });

  it("starts the conflict action on the pull request", async () => {
    const { watch, actions, action, spaces } = setup({ enabled: true, reason: null });
    await watch.resolveConflicts(ref());
    expect(actions.run).toHaveBeenCalledWith(action, [
      expect.objectContaining({
        kind: "pr",
        repo: "o/r",
        root: "/a",
        number: 12,
        branch: "feat/a",
        base: "release/next",
        conflicting: true,
      }),
    ]);
    expect(spaces.notify).not.toHaveBeenCalled();
  });

  it("shows why the action is not offered", async () => {
    const fork = setup({ enabled: false, reason: FORK_REASON });
    await fork.watch.resolveConflicts(ref({ crossRepo: true }));
    expect(fork.actions.offered).toHaveBeenCalledWith([
      expect.objectContaining({ crossRepo: true }),
    ]);
    expect(fork.spaces.notify).toHaveBeenCalledWith(`Resolve conflicts: ${FORK_REASON}`, "error");
    expect(fork.actions.run).not.toHaveBeenCalled();

    TestBed.resetTestingModule();
    const none = setup();
    await none.watch.resolveConflicts(ref());
    expect(none.spaces.notify).toHaveBeenCalledWith(
      "Resolve conflicts: the action is not available here",
      "error",
    );
  });

  it("reads an open pull request again every 5 minutes", () => {
    vi.useFakeTimers();
    const { store, pulls } = setup();
    pulls.set(new Map([["/a", pull()]]));
    vi.advanceTimersByTime(CONFLICT_WATCH_MS - 1);
    expect(store.refreshPulls).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(store.refreshPulls).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(CONFLICT_WATCH_MS);
    expect(store.refreshPulls).toHaveBeenCalledTimes(2);
    expect(CONFLICT_WATCH_MS).toBe(300_000);
  });

  it("never reads without a pull request, also without gh, or for a closed one", () => {
    vi.useFakeTimers();
    const { store, pulls } = setup();
    vi.advanceTimersByTime(3 * CONFLICT_WATCH_MS);
    pulls.set(new Map([["/a", pull({ state: "merged" })]]));
    vi.advanceTimersByTime(3 * CONFLICT_WATCH_MS);
    expect(store.refreshPulls).not.toHaveBeenCalled();
  });
});
