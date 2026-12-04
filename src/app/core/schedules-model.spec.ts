import { describe, expect, it } from "vitest";
import {
  commandSchedules,
  scheduleHint,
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
