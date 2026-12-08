import { describe, expect, it } from "vitest";
import {
  commandSchedules,
  scheduleHint,
  scriptNextText,
  scriptScheduleStates,
  type Schedule,
  type ScheduleList,
} from "./schedules-model";

const NOW = new Date(2026, 0, 10, 8, 0).getTime();
const NINE = new Date(2026, 0, 10, 9, 0).getTime();

const command: Schedule = {
  key: "/repo|loop|0 10 * * *|UTC",
  cron: "0 10 * * *",
  timezone: "UTC",
  dir: "/repo",
  mode: "loop",
  enabled: true,
  next_ms: NINE + 3_600_000,
};

const script: Schedule = {
  key: "script|/repo|.agents/scripts/tidy.md|0 9 * * *|UTC",
  kind: "script",
  cron: "0 9 * * *",
  timezone: "UTC",
  dir: "/repo",
  mode: ".agents/scripts/tidy.md",
  root: "/repo",
  path: ".agents/scripts/tidy.md",
  enabled: true,
  next_ms: NINE,
};

const list = (paused: boolean, ...schedules: Schedule[]): ScheduleList => ({ paused, schedules });

describe("scheduleHint", () => {
  it("counts the schedules of agent scripts", () => {
    expect(scheduleHint(list(false, command, script), NOW)).toEqual({
      text: "Schedules · next 09:00",
      tooltip: "Next: .agents/scripts/tidy.md in /repo",
    });
    expect(scheduleHint(list(false, script), NOW)?.text).toBe("Schedules · next 09:00");
  });

  it("leaves out a script that cannot run, also while paused", () => {
    const waiting = { ...script, next_ms: undefined, reason: "it waits for trust" };
    expect(scheduleHint(list(false, waiting), NOW)).toBeNull();
    expect(scheduleHint(list(true, waiting), NOW)).toBeNull();
    expect(scheduleHint(list(true, waiting, { ...script, next_ms: undefined }), NOW)?.text).toBe(
      "Schedules paused",
    );
  });
});

describe("commandSchedules", () => {
  it("keeps the entries of schedules[] only, also those of an older server", () => {
    const old = { ...command, key: "old" };
    expect(commandSchedules(list(false, command, script, old))).toEqual([command, old]);
  });
});

describe("script schedules (#1358)", () => {
  const list = (schedules: Schedule[], paused = false): ScheduleList => ({ paused, schedules });

  it("groups the triggers of one script into one state with the soonest run and newest result", () => {
    const second: Schedule = {
      ...script,
      key: "script|/repo|.agents/scripts/tidy.md|0 8 * * *|UTC",
      cron: "0 8 * * *",
      next_ms: NINE - 3_600_000,
      last: { outcome: "ok", at_ms: NOW },
    };
    const first: Schedule = { ...script, last: { outcome: "failed", at_ms: NOW - 1000 } };
    const other: Schedule = { ...script, path: ".agents/scripts/b.md" };
    const states = scriptScheduleStates(list([command, first, second, other]));
    expect(states.map((s) => s.path)).toEqual([".agents/scripts/tidy.md", ".agents/scripts/b.md"]);
    expect(states[0]).toMatchObject({
      next_ms: NINE - 3_600_000,
      last: { outcome: "ok" },
      cron: ["0 9 * * * UTC", "0 8 * * * UTC"],
    });
  });

  it("takes the reason of a script that cannot run", () => {
    const blocked: Schedule = { ...script, reason: "the harness copilot cannot be used" };
    const [state] = scriptScheduleStates(list([blocked]));
    expect(state.reason).toBe("the harness copilot cannot be used");
    expect(scriptNextText(state, false)).toBe("Not scheduled");
  });

  it("names GitHub triggers without stopping the schedule of the same script (#1842)", () => {
    const github: Schedule = {
      ...script,
      key: "g",
      cron: "",
      timezone: "",
      github: "when a workflow run of o/r fails",
      reason: "GitHub cannot be reached",
      next_ms: undefined,
    };
    const [both] = scriptScheduleStates(list([github, script]));
    expect(both.reason).toBeUndefined();
    expect(scriptNextText(both, false)).toBe("2026-01-10 09:00");
    expect(both.github).toEqual(["when a workflow run of o/r fails: GitHub cannot be reached"]);

    const [only] = scriptScheduleStates(list([github]));
    expect(only.reason).toBe("GitHub cannot be reached");
    expect(only.github).toEqual(["when a workflow run of o/r fails"]);

    const [polled] = scriptScheduleStates(list([{ ...github, reason: undefined }]));
    expect(scriptNextText(polled, false)).toBe("On GitHub events");
  });

  it("names off, paused, never and the time", () => {
    const [on] = scriptScheduleStates(list([script]));
    expect(scriptNextText(on, false)).toBe("2026-01-10 09:00");
    expect(scriptNextText(on, true)).toBe("Paused");
    expect(scriptNextText({ ...on, enabled: false }, true)).toBe("Off");
    expect(scriptNextText({ ...on, next_ms: undefined }, false)).toBe("Never");
  });
});
