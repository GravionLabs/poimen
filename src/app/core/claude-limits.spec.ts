// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { ClaudeLimits, limitsItem, type AccountLimits } from "./claude-limits";
import { Machines } from "./machines";
import { DEFAULT_SETTINGS, SettingsStore } from "./settings";
import { qualifySnapshot, type Snapshot } from "./snapshot";
import { TauriBridge } from "./tauri";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized
  }
});

const account = (name: string, ...used: [string, number | undefined][]): AccountLimits => ({
  account: name,
  readings: used.map(([window, utilization]) => ({ window, utilization })),
});

/** Local time, so the expected text does not depend on the zone. */
const NOW = new Date(2026, 11, 7, 8, 0).getTime();
const RESET = new Date(2026, 11, 7, 9, 50).toISOString();

function setup(answers: Record<string, AccountLimits[]>, claude = true) {
  const listeners = new Map<string, (payload: unknown) => void>();
  const invoke = vi.fn(async (command: string, args?: { machine?: string }) =>
    command === "limits_get" ? { accounts: answers[args?.machine ?? ""] ?? [] } : undefined,
  );
  const machines = signal<{ name: string; state: string }[]>([]);
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      {
        provide: TauriBridge,
        useValue: {
          invoke,
          listen: async (event: string, handler: (payload: unknown) => void) => {
            listeners.set(event, handler);
            return () => listeners.delete(event);
          },
        },
      },
      { provide: Machines, useValue: { machines } },
      {
        provide: SettingsStore,
        useValue: { settings: signal({ ...DEFAULT_SETTINGS, usage: { claude } }) },
      },
    ],
  });
  const limits = TestBed.inject(ClaudeLimits);
  const emit = (event: string, payload: unknown) => listeners.get(event)?.(payload);
  /** Runs the effects and lets the pending reads finish. */
  const settle = async () => {
    TestBed.tick();
    await Promise.resolve();
    await Promise.resolve();
  };
  return { limits, invoke, emit, machines, settle };
}

describe("limitsItem", () => {
  it("names the windows of an opencode provider as budgets", () => {
    const budget = {
      ...account("anthropic", ["budget_day", 0.4], ["budget_month", 1.2]),
      agent: "opencode",
    };
    const item = limitsItem([budget]);
    expect(item?.text).toBe("opencode anthropic month budget 120 %");
    expect(item?.full).toBe("opencode anthropic day budget 40 % · month budget 120 %");
    expect(item?.warning).toBe(true);
  });

  it("names a Copilot account apart from Claude's of the same name", () => {
    const copilot = { ...account("default", ["premium_monthly", 0.85]), agent: "copilot" };
    const item = limitsItem([account("default", ["five_hour", 0.4]), copilot]);
    expect(item?.text).toBe("Copilot default premium 85 %");
    expect(item?.full).toBe("default 5h 40 % | Copilot default premium 85 %");
    expect(item?.title).toMatch(/^Usage limits\n/);
    expect(item?.warning).toBe(true);
  });

  it("names the default login of Codex", () => {
    const codex = { ...account("default", ["five_hour", 0.42]), agent: "codex" };
    const item = limitsItem([codex]);
    expect(item?.full).toBe("Codex default 5h 42 %");
    expect(item?.title).toContain("Codex default\n");
  });

  it("shows the default login alone without its name, and names it in the tooltip", () => {
    const item = limitsItem([
      {
        account: "default",
        readings: [
          { window: "five_hour", utilization: 0.624, resetsAt: RESET },
          { window: "seven_day", utilization: 0.3 },
          { window: "seven_day_opus" },
        ],
      },
    ]);
    expect(item?.text).toBe("5h 62 %");
    expect(item?.full).toBe("5h 62 % · 7d 30 % · 7d Opus unknown");
    expect(item?.warning).toBe(false);
    expect(item?.title).toContain("default\n  5h: 62 %, resets ");
    expect(item?.title).toContain("7d: 30 %, reset unknown");
  });

  it("shows every window of several accounts, with the tightest as the short form", () => {
    const item = limitsItem([
      account("default", ["five_hour", 0.2]),
      account("work", ["five_hour", 0.1], ["seven_day", 0.8]),
      { account: "broken", readings: [], error: "no Claude Code login found" },
      { ...account("default", ["five_hour", 0.5]), machine: "box" },
    ]);
    expect(item?.text).toBe("work 7d 80 %");
    expect(item?.full).toBe("default 5h 20 % | work 5h 10 % · 7d 80 % | box: default 5h 50 %");
    expect(item?.warning).toBe(true);
    expect(item?.title).toContain("broken\n  last request failed: no Claude Code login found");
  });

  it("hides without a known use", () => {
    expect(limitsItem([])).toBeNull();
    expect(limitsItem([account("default", ["five_hour", undefined])])).toBeNull();
  });
});

describe("ClaudeLimits", () => {
  it("reads the server snapshot at start and again on limits.changed only", async () => {
    const answers = { "": [account("default", ["five_hour", 0.9])] };
    const { limits, invoke, emit, settle } = setup(answers);
    const stop = limits.start();
    await settle();
    expect(limits.item()).toMatchObject({ text: "5h 90 %", warning: true });
    emit("backend", { kind: "terminal.agent_status_changed" });
    expect(invoke).toHaveBeenCalledTimes(1);
    answers[""] = [account("default", ["five_hour", 0.02])];
    emit("backend", { kind: "limits.changed" });
    await settle();
    expect(limits.item()).toMatchObject({ text: "5h 2 %", warning: false });
    emit("backend", { kind: "poimen.disconnected" });
    expect(limits.item()).toBeNull();
    expect(invoke.mock.calls.every(([command]) => command === "limits_get")).toBe(true);
    stop();
  });

  it("hides the item while usage.claude is off", async () => {
    const { limits, settle } = setup({ "": [account("default", ["five_hour", 0.9])] }, false);
    limits.start();
    await settle();
    expect(limits.item()).toBeNull();
  });

  it("shows the accounts of a connected machine and its pane's reading", async () => {
    const { limits, machines, settle } = setup({
      "": [account("default", ["five_hour", 0.1])],
      box: [account("default", ["five_hour", 0.92])],
    });
    limits.start();
    machines.set([{ name: "box", state: "connected" }]);
    await settle();
    expect(limits.item()?.full).toBe("default 5h 10 % | box: default 5h 92 %");
    const paused = { window: "five_hour", resets_at: RESET };
    expect(limits.pausedText({ paused, machine: "box" }, NOW)).toBe(
      "paused until 09:50 (Claude 5h 92 %)",
    );
    expect(limits.pausedText({ paused }, NOW)).toBe("paused until 09:50 (Claude 5h 10 %)");
    machines.set([{ name: "box", state: "offline" }]);
    expect(limits.item()?.full).toBe("5h 10 %");
  });

  it("names the day of a later reset and copes without a reading or a reset time", () => {
    const { limits } = setup({});
    const later = new Date(2026, 11, 10, 7, 5).toISOString();
    expect(limits.pausedText({ paused: { window: "seven_day", resets_at: later } }, NOW)).toBe(
      "paused until Thu 07:05 (Claude 7d)",
    );
    expect(limits.pausedText({ paused: { window: "five_hour" } }, NOW)).toBe("paused (Claude 5h)");
    expect(limits.pausedText({}, NOW)).toBeUndefined();
  });

  it("releases a terminal", async () => {
    const { limits, invoke } = setup({});
    await limits.release("box::t1");
    expect(invoke).toHaveBeenCalledWith("limits_release", { terminalId: "box::t1" });
  });
});

describe("an unreachable machine", () => {
  it("shows no pause mark of its last snapshot", () => {
    const snapshot = {
      spaces: [],
      tabs: [],
      terminals: [{ terminal_id: "t1", paused: { window: "five_hour" } }],
    } as unknown as Snapshot;
    expect(qualifySnapshot("box", snapshot).terminals[0].paused).toBeDefined();
    expect(qualifySnapshot("box", snapshot, true).terminals[0].paused).toBeUndefined();
  });
});
