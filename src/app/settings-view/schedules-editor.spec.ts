// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import type { ScheduleList } from "../core/schedules-model";
import { tauri } from "../core/tauri.mock";
import { SchedulesEditor } from "./schedules-editor";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

afterEach(() => TestBed.resetTestingModule());

const LIST: ScheduleList = {
  paused: false,
  schedules: [
    {
      key: "/repo|loop|0 9 * * *|UTC",
      cron: "0 9 * * *",
      timezone: "UTC",
      dir: "/repo",
      mode: "loop",
      enabled: true,
      next_ms: new Date(2026, 0, 11, 9, 0).getTime(),
      last: {
        outcome: "skipped",
        at_ms: new Date(2026, 0, 10, 9, 0).getTime(),
        reason: "paused",
      },
    },
    {
      key: "/other|loop|0 9 * * *|UTC",
      cron: "0 9 * * *",
      timezone: "UTC",
      dir: "/other",
      mode: "loop",
      enabled: false,
    },
  ],
};

const SCRIPT = {
  key: "script|/repo|.agents/scripts/tidy.md|0 9 * * *|UTC",
  kind: "script" as const,
  cron: "0 9 * * *",
  timezone: "UTC",
  dir: "/repo",
  mode: ".agents/scripts/tidy.md",
  root: "/repo",
  path: ".agents/scripts/tidy.md",
  enabled: true,
  next_ms: new Date(2026, 0, 11, 9, 0).getTime(),
  last: {
    outcome: "failed" as const,
    at_ms: new Date(2026, 0, 10, 9, 0).getTime(),
    reason: "exit 3",
  },
};

async function setup(answer: () => unknown = () => LIST) {
  tauri.reset();
  tauri.answer("schedules_list", answer);
  TestBed.resetTestingModule();
  TestBed.overrideComponent(SchedulesEditor, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      styleUrls: undefined,
      template: readFileSync("src/app/settings-view/schedules-editor.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(SchedulesEditor);
  await fixture.whenStable();
  fixture.detectChanges();
  return fixture;
}

function texts(host: HTMLElement, id: string): string[] {
  return [...host.querySelectorAll(`[data-testid=${id}]`)].map((e) => e.textContent!.trim());
}

describe("SchedulesEditor", () => {
  it("lists each schedule with its next run and last result", async () => {
    const host = (await setup()).nativeElement as HTMLElement;
    expect(texts(host, "schedule-next")).toEqual(["Next: 2026-01-11 09:00", "Next: Off"]);
    expect(texts(host, "schedule-last")).toEqual([
      "Last: skipped: paused (2026-01-10 09:00)",
      "Last: No run yet",
    ]);
  });

  it("lists the schedule of an agent script in its own group with the same switch (#1358)", async () => {
    const fixture = await setup(() => ({ ...LIST, schedules: [...LIST.schedules, SCRIPT] }));
    const host = fixture.nativeElement as HTMLElement;
    // The command group is unchanged.
    expect(texts(host, "schedule-next")).toEqual(["Next: 2026-01-11 09:00", "Next: Off"]);
    expect(texts(host, "script-next")).toEqual(["Next: 2026-01-11 09:00"]);
    expect(texts(host, "script-last")).toEqual(["Last: failed: exit 3 (2026-01-10 09:00)"]);
    const box = host.querySelector<HTMLInputElement>(
      '[aria-label="Run .agents/scripts/tidy.md in /repo"]',
    )!;
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    await fixture.whenStable();
    expect(tauri.calls("set_script_schedule_enabled")).toEqual([
      { root: "/repo", path: ".agents/scripts/tidy.md", enabled: false },
    ]);
    expect(tauri.calls("set_schedule_enabled")).toEqual([]);
  });

  it("lists the schedule of a machine's script with the machine and switches it there (#1599)", async () => {
    const remote = { ...SCRIPT, key: "box|" + SCRIPT.key, machine: "box" };
    const fixture = await setup(() => ({ ...LIST, schedules: [SCRIPT, remote] }));
    const host = fixture.nativeElement as HTMLElement;
    // The same root and path on this machine and on the machine are two scripts.
    expect(texts(host, "script-next").length).toBe(2);
    expect(texts(host, "script-machine")).toEqual(["box"]);
    const box = host.querySelector<HTMLInputElement>(
      '[aria-label="Run .agents/scripts/tidy.md in /repo on box"]',
    )!;
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    await fixture.whenStable();
    expect(tauri.calls("set_script_schedule_enabled")).toEqual([
      { root: "box::/repo", path: ".agents/scripts/tidy.md", enabled: false },
    ]);
  });

  it("says why a script is not scheduled and shows a switched off one as off", async () => {
    const waiting = { ...SCRIPT, reason: "the harness copilot cannot run", next_ms: undefined };
    const off = { ...SCRIPT, path: ".agents/scripts/b.md", enabled: false, next_ms: undefined };
    const host = (await setup(() => ({ ...LIST, schedules: [waiting, off] })))
      .nativeElement as HTMLElement;
    expect(texts(host, "script-next")).toEqual(["Next: Not scheduled", "Next: Off"]);
    expect(texts(host, "script-reason")).toEqual(["Not scheduled: the harness copilot cannot run"]);
  });

  it("shows a GitHub trigger of a script beside its schedule (#1842)", async () => {
    const github = {
      ...SCRIPT,
      key: "g",
      cron: "",
      github: "when a workflow run of o/r fails",
      reason: "GitHub triggers do not run in this version",
      next_ms: undefined,
    };
    const host = (await setup(() => ({ ...LIST, schedules: [github, SCRIPT] })))
      .nativeElement as HTMLElement;
    expect(texts(host, "script-github")).toEqual([
      "when a workflow run of o/r fails: GitHub triggers do not run in this version",
    ]);
    expect(texts(host, "script-next")).toEqual(["Next: 2026-01-11 09:00"]);
  });

  it("puts a script switch back that could not be written", async () => {
    const fixture = await setup(() => ({ ...LIST, schedules: [SCRIPT] }));
    tauri.answer("set_script_schedule_enabled", () => {
      throw "triggers.disabledScripts is not an object";
    });
    const host = fixture.nativeElement as HTMLElement;
    const box = host.querySelector<HTMLInputElement>(
      '[aria-label="Run .agents/scripts/tidy.md in /repo"]',
    )!;
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    await fixture.whenStable();
    await vi.waitFor(() => expect(box.checked).toBe(true));
  });

  it("switches a schedule off and reads the list again", async () => {
    const fixture = await setup();
    const box = (fixture.nativeElement as HTMLElement).querySelector<HTMLInputElement>(
      '[aria-label="Run loop in /repo"]',
    )!;
    expect(box.checked).toBe(true);
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    await fixture.whenStable();
    expect(tauri.calls("set_schedule_enabled")).toEqual([
      { key: "/repo|loop|0 9 * * *|UTC", enabled: false },
    ]);
    expect(tauri.calls("schedules_list").length).toBe(2);
  });

  it("puts a switch back that could not be written", async () => {
    const fixture = await setup();
    tauri.answer("set_schedule_enabled", () => {
      throw "triggers is not an object";
    });
    const host = fixture.nativeElement as HTMLElement;
    const box = host.querySelector<HTMLInputElement>('[aria-label="Run loop in /repo"]')!;
    box.checked = false;
    box.dispatchEvent(new Event("change"));
    await fixture.whenStable();
    await vi.waitFor(() => expect(tauri.calls("schedules_list").length).toBe(2));
    await fixture.whenStable();
    fixture.detectChanges();
    expect(box.checked).toBe(true);
    expect(host.querySelector("[role=alert]")?.textContent).toContain("triggers is not an object");
  });

  it("says why the list cannot be read", async () => {
    const host = (
      await setup(() => {
        throw "unknown method schedule.list";
      })
    ).nativeElement as HTMLElement;
    expect(host.querySelector("[role=alert]")?.textContent).toContain(
      "unknown method schedule.list",
    );
  });
});
