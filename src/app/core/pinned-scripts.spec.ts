// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { PinnedScripts } from "./pinned-scripts";
import { ScriptEntries, type ScriptEntry } from "./script-entries";
import { ScriptRuns } from "./script-runs";
import { runBlock, type RunContext, type ScriptRow, type ScriptSpace } from "./scripts";
import { SettingsStore } from "./settings";

const row = (name: string, more: Partial<ScriptRow> = {}): ScriptRow => ({
  path: `/r/.agents/scripts/${name}.md`,
  fileName: `${name}.md`,
  name,
  description: `about ${name}`,
  harness: "claude",
  triggers: [],
  errors: [],
  hidden: null,
  trust: "trusted",
  inputs: [],
  usesFile: false,
  usesSelection: false,
  needsScheduleConsent: false,
  droppedTools: [],
  ...more,
});
const entry = (name: string, more: Partial<ScriptRow> = {}): ScriptEntry => ({
  row: row(name, more),
  place: "project",
});

const projectDir = signal<string | undefined>("/r/.agents/scripts");
const entries = signal<ScriptEntry[]>([]);
const pinned = signal<Record<string, string[]>>({});
const context = signal<RunContext>({ file: null, selection: null });
const reload = vi.fn(async () => undefined);
const startFocused = vi.fn();
const focused = signal<ScriptSpace | null>(null);
/** The block of the real service: the machine's state is not needed here. */
const blockOf = (row: ScriptRow, spaceId: string) =>
  runBlock(row, context(), spaceId.includes("::"));

let service: PinnedScripts;

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
    teardown: { destroyAfterEach: true },
  });
});

beforeEach(() => {
  reload.mockClear();
  startFocused.mockClear();
  projectDir.set("/r/.agents/scripts");
  entries.set([entry("review"), entry("fix"), entry("lint")]);
  pinned.set({ "/r": ["lint", "review"] });
  context.set({ file: null, selection: null });
  focused.set(null);
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: SettingsStore, useValue: { settings: () => ({ pinnedScripts: pinned() }) } },
      {
        provide: ScriptEntries,
        useValue: {
          listing: () => ({ projectDir: projectDir() }),
          entries,
          space: focused,
          reload,
        },
      },
      { provide: ScriptRuns, useValue: { context, startFocused, blockOf } },
    ],
  });
  service = TestBed.inject(PinnedScripts);
});

describe("PinnedScripts", () => {
  it("gives one button per pinned script in the pinned order", () => {
    expect(service.buttons().map((b) => b.name)).toEqual(["lint", "review"]);
    expect(service.buttons()[1]).toEqual({
      name: "review",
      description: "about review",
      reason: null,
    });
  });

  it("gives no button for a pinned name that has no valid script", () => {
    pinned.set({ "/r": ["gone", "review"] });
    expect(service.buttons().map((b) => b.name)).toEqual(["review"]);
    // An invalid or hidden script is not in `entries`, so it gives no button either.
    entries.set([entry("fix")]);
    expect(service.buttons()).toEqual([]);
  });

  it("sets the reason of a script that cannot run now", () => {
    entries.set([entry("review", { usesFile: true }), entry("lint")]);
    expect(service.buttons().map((b) => b.reason)).toEqual([null, "needs an open file"]);
    context.set({ file: "/r/a.ts", selection: null });
    expect(service.buttons().map((b) => b.reason)).toEqual([null, null]);
  });

  it("follows the repository of the focused space", () => {
    pinned.set({ "/r": ["review"], "/other": ["fix"] });
    expect(service.buttons().map((b) => b.name)).toEqual(["review"]);
    projectDir.set("/other/.agents/scripts");
    expect(service.buttons().map((b) => b.name)).toEqual(["fix"]);
    projectDir.set(undefined);
    expect(service.buttons()).toEqual([]);
  });

  it("keys the pins of a space of a machine by machine and root (#1097)", () => {
    pinned.set({ "/r": ["review"], "box::/r": ["fix"] });
    focused.set({ spaceId: "box::s", label: "S", dir: "/r", remote: true, machine: "box" });
    expect(service.root()).toBe("box::/r");
    expect(service.buttons().map((b) => b.name)).toEqual(["fix"]);
    entries.set([entry("fix", { usesSelection: true })]);
    expect(service.buttons()[0].reason).toBe("a selection cannot be passed to a remote run yet");
  });

  it("starts the run of the palette with the entry on a click", () => {
    service.run("fix");
    expect(startFocused).toHaveBeenCalledTimes(1);
    expect(startFocused).toHaveBeenCalledWith(entries()[1]);
    service.run("missing");
    expect(startFocused).toHaveBeenCalledTimes(1);
  });
});
