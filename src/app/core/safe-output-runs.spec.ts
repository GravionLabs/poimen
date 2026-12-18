// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { NotificationCenter } from "./notification-center";
import { SafeOutputRuns, waitingRuns, type SafeOutputRunInfo } from "./safe-output-runs";
import { TauriBridge } from "./tauri";

const bridge = { invoke: vi.fn(), listen: vi.fn(async () => () => undefined) };

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

beforeEach(() => {
  bridge.invoke.mockReset();
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [{ provide: TauriBridge, useValue: bridge }],
  });
});

const triggered = (run: string, more: Partial<SafeOutputRunInfo> = {}): SafeOutputRunInfo => ({
  run,
  workflow: "/r/.github/workflows/triage.md",
  dir: "/r",
  triggered: true,
  ended_ms: 5,
  items: [{ id: 1 }, { id: 2, done: true }],
  ...more,
});

describe("waitingRuns", () => {
  it("lists a lost preview by its run id, without a notification", () => {
    const [lost] = waitingRuns([{ run: "r9", workflow: "", triggered: true, lost: true }]);
    expect(lost).toEqual(
      expect.objectContaining({
        name: "r9",
        lost: true,
        open: 0,
        ended: false,
      }),
    );
  });

  it("lists triggered runs with open items or an expired preview, newest first", () => {
    const runs = [
      triggered("a"),
      { ...triggered("by-hand"), triggered: false },
      triggered("taken", { items: [{ id: 1, done: true }] }),
      triggered("old", { items: [], expired: true }),
    ];
    expect(waitingRuns(runs)).toEqual([
      {
        run: "old",
        name: "triage.md",
        dir: "/r",
        open: 0,
        expired: true,
        lost: false,
        ended: true,
      },
      {
        run: "a",
        name: "triage.md",
        dir: "/r",
        open: 1,
        expired: false,
        lost: false,
        ended: true,
      },
    ]);
  });
});

describe("SafeOutputRuns", () => {
  it("notifies once for a preview, after its run ended, and never for an expired one", async () => {
    let runs = [triggered("a", { ended_ms: undefined }), triggered("x", { expired: true })];
    bridge.invoke.mockImplementation(async () => runs);
    const service = TestBed.inject(SafeOutputRuns);
    const center = TestBed.inject(NotificationCenter);
    await service.refresh();
    expect(center.entries()).toEqual([]);

    runs = [triggered("a")];
    await service.refresh();
    await service.refresh();
    expect(center.entries().map((e) => [e.message, e.safeOutputs])).toEqual([
      ["triage.md: 1 safe output to approve", { run: "a", dir: "/r" }],
    ]);
    expect(service.runs().map((r) => r.run)).toEqual(["a"]);
  });

  it("keeps the list when the server cannot be read", async () => {
    bridge.invoke.mockResolvedValue([triggered("a")]);
    const service = TestBed.inject(SafeOutputRuns);
    await service.refresh();
    bridge.invoke.mockRejectedValue(new Error("unreachable"));
    await service.refresh();
    expect(service.runs()).toHaveLength(1);
  });
});
