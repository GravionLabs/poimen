// @vitest-environment jsdom
import type { DestroyRef } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { ScriptSchedules, localScriptDirs } from "./script-schedules";
import type { Snapshot, Space } from "./snapshot";
import { TauriBridge } from "./tauri";

const space = (id: string, cwd: string | undefined, machine?: string): Space =>
  ({ space_id: id, label: id, cwd, machine }) as Space;

describe("localScriptDirs (#1357)", () => {
  it("keeps the directories of the spaces on this machine, each once", () => {
    const spaces = [
      space("a", "/work/app"),
      space("b", "/work/app"),
      space("c", "/work/other"),
      space("r", "/remote/app", "box"),
      space("n", undefined),
      space("e", ""),
    ];
    expect(localScriptDirs(spaces)).toEqual(["/work/app", "/work/other"]);
  });
});

describe("ScriptSchedules (#1357)", () => {
  const bridge = { invoke: vi.fn() };

  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  beforeEach(() => {
    bridge.invoke.mockReset();
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({
      providers: [{ provide: TauriBridge, useValue: bridge }],
    });
  });

  it("reconciles with the local spaces at every session start and never with a remote one", async () => {
    bridge.invoke.mockResolvedValue(undefined);
    let listener: ((s: Snapshot) => void) | undefined;
    const store = {
      onSessionStart: vi.fn((l: (s: Snapshot) => void) => ((listener = l), () => {})),
    };
    const owner = { onDestroy: vi.fn() } as unknown as DestroyRef;
    TestBed.inject(ScriptSchedules).follow(store, owner);
    listener!({
      spaces: [space("a", "/work/app"), space("r", "/r", "box")],
      tabs: [],
      terminals: [],
    });
    await vi.waitFor(() => expect(bridge.invoke).toHaveBeenCalled());
    expect(bridge.invoke).toHaveBeenCalledWith("scripts_schedules_reconcile", {
      dirs: ["/work/app"],
    });
  });

  it("a server that cannot be reached is no error of the app", async () => {
    bridge.invoke.mockRejectedValue(new Error("unknown method"));
    expect(await TestBed.inject(ScriptSchedules).reconcile(["/work/app"])).toBe(false);
  });
});
