// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { parseStatus, type DeliverCard, type DeliverStatus } from "./deliver-status";
import {
  RunCommands,
  controlsOf,
  outcomeLabel,
  outcomeOf,
  parseAccepts,
  parseCommands,
  type Sent,
} from "./run-commands";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const raw = (extra: Record<string, unknown> = {}) => ({
  v: 1,
  run: "r1",
  status: "running",
  tasks: [],
  finished: { succeeded: [], failed: [], cancelled: [], skipped: [] },
  attentions: [],
  needsYou: false,
  links: [],
  gaps: [],
  lastSeq: 1,
  updated: "2026-11-26T10:00:00.000Z",
  tone: "neutral",
  host: {},
  events: [],
  ...extra,
});
const status = (extra: Record<string, unknown> = {}) => parseStatus(raw(extra)) as DeliverStatus;
const card = (machine?: string): DeliverCard => ({
  root: "/src/api",
  run: "r1",
  state: { kind: "ok", status: status() },
  ...(machine ? { machine } : {}),
});
const sent: Sent = { id: "c1", run: "r1", label: "Stop now", control: "stop" };

describe("accepts and commands of a run", () => {
  it("reads the listed command types and the outcome per command", () => {
    const s = status({
      accepts: ["run.stop", "attention.answer", 7],
      commands: [
        { command: "c1", status: "applied" },
        { command: "c2", status: "rejected", reason: "duplicate", text: "already handled" },
        { command: "c3", status: "other" },
        "x",
      ],
    });
    expect(s.accepts).toEqual(["run.stop", "attention.answer"]);
    expect(s.commands).toEqual([
      { command: "c1", status: "applied", reason: null, text: null },
      { command: "c2", status: "rejected", reason: "duplicate", text: "already handled" },
    ]);
  });

  it("has none for a run that sends neither", () => {
    expect(parseAccepts(undefined)).toEqual([]);
    expect(parseCommands(undefined)).toEqual([]);
    expect(status().accepts).toEqual([]);
  });

  it("keeps the choices of an attention", () => {
    const s = status({
      attentions: [{ id: "a1", reason: "needs-decision", needsYou: true, choices: ["a", 2, "b"] }],
    });
    expect(s.attentions[0]!.choices).toEqual(["a", "b"]);
  });
});

describe("controls", () => {
  it("offers only the listed types", () => {
    expect(controlsOf(card(), status({ accepts: ["run.stop"] }))).toEqual({
      stop: true,
      answer: false,
    });
    expect(controlsOf(card(), status({ accepts: ["attention.answer"] }))).toEqual({
      stop: false,
      answer: true,
    });
  });

  it("offers none without accepts, for a remote run and for a run that ended", () => {
    const none = { stop: false, answer: false };
    const accepts = ["run.stop", "attention.answer"];
    expect(controlsOf(card(), status())).toEqual(none);
    expect(controlsOf(card("box"), status({ accepts }))).toEqual(none);
    expect(controlsOf(card(), status({ accepts, status: "finished" }))).toEqual(none);
  });
});

describe("the outcome of a command", () => {
  const outcome = (commands: unknown[]) =>
    outcomeOf(sent, parseCommands(commands) as ReturnType<typeof parseCommands>);

  it("is pending until the run says anything of the command", () => {
    expect(outcome([])).toEqual({ state: "pending" });
    expect(outcome([{ command: "other", status: "applied" }])).toEqual({ state: "pending" });
    expect(outcomeLabel(sent, outcome([]))).toBe("Stop now: sent, waiting for the run");
  });

  it("is accepted, then applied, as the events say", () => {
    expect(outcome([{ command: "c1", status: "accepted" }])).toEqual({ state: "accepted" });
    expect(outcome([{ command: "c1", status: "applied" }])).toEqual({ state: "applied" });
    expect(outcomeLabel(sent, { state: "applied" })).toBe("Stop now: applied");
  });

  it("is rejected with the text, else the reason of the event", () => {
    const text = outcome([{ command: "c1", status: "rejected", reason: "r", text: "too late" }]);
    expect(outcomeLabel(sent, text)).toBe("Stop now: rejected (too late)");
    const reason = outcome([{ command: "c1", status: "rejected", reason: "attention-not-open" }]);
    expect(outcomeLabel(sent, reason)).toBe("Stop now: rejected (attention-not-open)");
  });

  it("is failed when the file was not written, whatever the events say", () => {
    const failed = { ...sent, id: "", error: "no event file" };
    const o = outcomeOf(failed, [{ command: "", status: "applied", reason: null, text: null }]);
    expect(o).toEqual({ state: "failed", text: "no event file" });
  });
});

describe("sending", () => {
  beforeEach(() => {
    tauri.reset();
    TestBed.resetTestingModule();
  });

  it("writes through the backend and remembers the id of the file", async () => {
    tauri.answer("deliver_run_command", () => "poimen-1");
    const commands = TestBed.inject(RunCommands);
    await commands.send(card(), { type: "run.stop", when: "now" }, "Stop now", "stop");
    expect(tauri.invoke).toHaveBeenCalledWith(
      "deliver_run_command",
      expect.objectContaining({
        root: "/src/api",
        run: "r1",
        request: { type: "run.stop", when: "now" },
      }),
    );
    expect(commands.latest("r1", "stop")?.id).toBe("poimen-1");
    expect(commands.latest("r1", "answer:a1")).toBeUndefined();
  });

  it("shows a failed write as not sent", async () => {
    tauri.answer("deliver_run_command", () => {
      throw "the run r1 has no event file on this machine";
    });
    const commands = TestBed.inject(RunCommands);
    await commands.send(card(), { type: "run.stop", when: "after-task" }, "Stop", "stop");
    const latest = commands.latest("r1", "stop")!;
    expect(outcomeOf(latest, [])).toEqual({
      state: "failed",
      text: "the run r1 has no event file on this machine",
    });
  });
});
