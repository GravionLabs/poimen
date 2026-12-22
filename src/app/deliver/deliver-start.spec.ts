import { describe, expect, it } from "vitest";
import { cardsOf, type DeliverCard, type DeliverRead } from "./deliver-status";
import { activeLoop, missingText, requestOf, targetError, targetText } from "./deliver-start";

const MILESTONE = { kind: "milestone", name: "M016" } as const;

describe("the target of a loop (#746)", () => {
  it("takes every milestone title but an empty one or one with a control character", () => {
    for (const name of ["M016", "M016 (0.34.0)", "1.0", "Größe & Farbe; ls"]) {
      expect(targetError({ kind: "milestone", name }), name).toBeNull();
    }
    for (const name of ["", "  ", "a\nls", "a\u001b[A", "a\u0085"]) {
      expect(targetError({ kind: "milestone", name }), name).not.toBeNull();
    }
  });

  it("rejects a bad issue number", () => {
    expect(targetError({ kind: "issues", numbers: [12, 15] })).toBeNull();
    for (const numbers of [[], [0], [1.5], [-3], [Number.NaN]]) {
      expect(targetError({ kind: "issues", numbers }), String(numbers)).not.toBeNull();
    }
  });

  it("names the target for the user", () => {
    expect(targetText(MILESTONE)).toBe("M016");
    expect(targetText({ kind: "issues", numbers: [12, 15] })).toBe("#12, #15");
  });
});

describe("the request of the dialog", () => {
  const runner = "Loop";

  it("names the runner and sends watch only when it is on", () => {
    const request = { runner, target: MILESTONE };
    expect(requestOf(MILESTONE, { runner, watch: false })).toEqual(request);
    expect(requestOf(MILESTONE, { runner, watch: true })).toEqual({ ...request, watch: true });
  });

  it("refuses a target that cannot start", () => {
    expect(requestOf({ kind: "milestone", name: "" }, { runner, watch: true })).toBeNull();
    expect(requestOf({ kind: "issues", numbers: [] }, { runner, watch: false })).toBeNull();
  });
});

describe("the text for a missing program", () => {
  it("names the program and adds the hint of the entry", () => {
    const command = ["my-loop", "run"];
    const missing = "my-loop is not installed or not on the PATH.";
    expect(missingText({ command, missingHint: null })).toBe(missing);
    expect(missingText({ command, missingHint: "Run setup." })).toBe(`${missing} Run setup.`);
  });
});

describe("a second start for a repository", () => {
  const NOW = Date.parse("2026-11-23T12:00:00Z");
  const run = (status: string, updated: string, started: string): DeliverCard =>
    cardsOf("/r", {
      kind: "events",
      runs: [
        {
          run: "x",
          status,
          updated,
          started,
          subject: null,
          progress: null,
          tasks: [],
          finished: [],
          attentions: [],
          needsYou: false,
          links: [],
          gaps: [],
          tone: "neutral",
          host: {},
          events: [],
        },
      ],
    } as unknown as DeliverRead)[0]!;
  const terminals = [{ terminal_id: "t1" }];
  const launched = { terminalId: "t1", at: NOW - 10_000 };

  it("is refused for a running, not stale run", () => {
    const running = run("running", "2026-11-23T11:59:00Z", "2026-11-23T11:00:00Z");
    expect(activeLoop([running], undefined, [], "/r", NOW)).toEqual({ kind: "running" });
  });

  it("is not refused for a stale run or a run of another repository", () => {
    const stale = run("running", "2026-11-23T07:00:00Z", "2026-11-23T06:00:00Z");
    expect(activeLoop([stale], undefined, [], "/r", NOW)).toBeUndefined();
    const running = run("running", "2026-11-23T11:59:00Z", "2026-11-23T11:00:00Z");
    expect(activeLoop([running], undefined, [], "/other", NOW)).toBeUndefined();
  });

  it("is refused while the terminal of the start exists and no run file has appeared", () => {
    expect(activeLoop([], launched, terminals, "/r", NOW)).toEqual({
      kind: "pending",
      terminalId: "t1",
    });
    // The terminal is gone: nothing waits for a run file.
    expect(activeLoop([], launched, [], "/r", NOW)).toBeUndefined();
  });

  it("is not refused once the run of the start has appeared and finished", () => {
    const done = run("finished", "2026-11-23T11:59:55Z", "2026-11-23T11:59:52Z");
    expect(activeLoop([done], launched, terminals, "/r", NOW)).toBeUndefined();
    // A run that ended before the start is not the loop's own.
    const before = run("finished", "2026-11-23T10:00:00Z", "2026-11-23T09:00:00Z");
    expect(activeLoop([before], launched, terminals, "/r", NOW)).toEqual({
      kind: "pending",
      terminalId: "t1",
    });
  });
});
