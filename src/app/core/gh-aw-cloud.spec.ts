// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { GhAwCloudDialog } from "../gh-aw-cloud-dialog/gh-aw-cloud-dialog";
import { press } from "../ui/dialog-shell/dialog-contract";
import { EditorTabs } from "./editor-tabs";
import { GhAwCloud, runOnGitHubBlock } from "./gh-aw-cloud";
import { NotificationCenter } from "./notification-center";
import { ScriptRuns } from "./script-runs";
import type { ScriptRow } from "./scripts";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { TauriBridge } from "./tauri";

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

type Listener = (event: unknown) => void;
const listeners: Listener[] = [];
const bridge = {
  invoke: vi.fn(),
  listen: vi.fn(async (_: string, listener: Listener) => {
    listeners.push(listener);
    return () => undefined;
  }),
};
const spaces = { notify: vi.fn(), fail: vi.fn() };
const tabs = { openPreview: vi.fn(), activeId: () => null, groups: () => [] };

const row: ScriptRow = {
  path: "/work/app/.github/workflows/triage.md",
  fileName: "triage.md",
  name: "triage",
  description: null,
  harness: "claude",
  triggers: [],
  errors: [],
  hidden: null,
  trust: "untrusted",
  needsScheduleConsent: false,
  droppedTools: [],
  inputs: [],
  usesFile: false,
  usesSelection: false,
  ghAw: true,
  compiled: true,
};

let answers: Record<string, () => unknown> = {};
const calls = (command: string) =>
  bridge.invoke.mock.calls.filter(([c]) => c === command).map(([, args]) => args);

beforeEach(() => {
  listeners.length = 0;
  vi.clearAllMocks();
  answers = {
    gh_aw_cloud_info: () => ({ repo: "o/app", trialRepo: "octocat/gh-aw-trial" }),
    gh_aw_cloud_run: () => ({ status: "started", url: "https://github.com/o/app/actions/runs/7" }),
    gh_aw_cloud_trial: () => ({ status: "trial", terminalId: "t1", resultDir: "/state/1" }),
    gh_aw_cloud_result: () => "/state/1/trials/r.json",
  };
  bridge.invoke.mockImplementation(async (command: string) => answers[command]?.());
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: bridge },
      { provide: SpaceActions, useValue: spaces },
      { provide: SpacesStore, useValue: { refresh: async () => undefined } },
      { provide: EditorTabs, useValue: tabs },
    ],
  });
});

async function dialog() {
  TestBed.overrideComponent(GhAwCloudDialog, {
    set: {
      templateUrl: undefined,
      template: readFileSync("src/app/gh-aw-cloud-dialog/gh-aw-cloud-dialog.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(GhAwCloudDialog);
  const el = fixture.nativeElement as HTMLElement;
  const settle = async () => {
    fixture.detectChanges();
    await fixture.whenStable();
    fixture.detectChanges();
  };
  return { el, settle };
}

const words = (el: HTMLElement) => el.textContent!.replace(/\s+/g, " ");

describe("the confirmation of a write to GitHub", () => {
  it("names the repository, the engine and the cost, has Cancel focused and Escape starts nothing", async () => {
    const { el, settle } = await dialog();
    const cloud = TestBed.inject(GhAwCloud);
    cloud.run(row, "s1", "/work/app");
    await vi.waitFor(() => expect(cloud.ask()).not.toBeNull());
    await settle();
    expect(words(el)).toContain("triage of o/app on GitHub Actions with the engine claude");
    expect(words(el)).toContain("API account of claude, which may cost money");
    expect(document.activeElement?.textContent?.trim()).toBe("Cancel");

    press("Escape");
    await settle();
    expect(cloud.ask()).toBeNull();
    expect(calls("gh_aw_cloud_run")).toEqual([]);
  });

  it("names the trial repository of a trial", async () => {
    const { el, settle } = await dialog();
    await TestBed.inject(GhAwCloud).trial(row, "s1", "/work/app");
    await settle();
    expect(words(el)).toContain("creates or reuses the trial repository octocat/gh-aw-trial");
    expect(words(el)).toContain("may cost money");
  });
});

describe("GhAwCloud", () => {
  it("asks for the inputs first and runs with them, linking the run", async () => {
    const cloud = TestBed.inject(GhAwCloud);
    const runs = TestBed.inject(ScriptRuns);
    const input = { name: "topic", description: null, default: null, required: true };
    cloud.run({ ...row, inputs: [input] }, "s1", "/work/app");
    runs.edit("topic", "flaky tests");
    await runs.submitInputs();
    await vi.waitFor(() => expect(cloud.ask()).not.toBeNull());
    expect(calls("scripts_run")).toEqual([]);
    await cloud.confirm();
    expect(calls("gh_aw_cloud_run")).toEqual([
      { dir: "/work/app", file: "triage.md", inputs: { topic: "flaky tests" } },
    ]);
    expect(TestBed.inject(NotificationCenter).entries()[0]?.link?.url).toBe(
      "https://github.com/o/app/actions/runs/7",
    );
  });

  it("shows the message of gh, or the install hint without the extension", async () => {
    const cloud = TestBed.inject(GhAwCloud);
    const go = async () => {
      cloud.run(row, "s1", "/work/app");
      await vi.waitFor(() => expect(cloud.ask()).not.toBeNull());
      await cloud.confirm();
    };
    answers["gh_aw_cloud_run"] = () => ({ status: "extensionMissing" });
    await go();
    expect(spaces.notify).toHaveBeenCalledWith(
      "Install the gh aw extension: gh extension install github/gh-aw",
    );
    expect(spaces.fail).not.toHaveBeenCalled();
    answers["gh_aw_cloud_run"] = () => {
      throw "HTTP 403: not allowed";
    };
    await go();
    expect(spaces.fail).toHaveBeenCalledWith("triage did not start: HTTP 403: not allowed");
  });

  it.each([
    [0, [["/state/1/trials/r.json"]]],
    [1, []],
  ])("opens the result file of a trial that exits with %i", async (exitCode, opened) => {
    const cloud = TestBed.inject(GhAwCloud);
    await cloud.trial(row, "s1", "/work/app", "https://github.com/o/app/issues/3");
    await cloud.confirm();
    expect(calls("gh_aw_cloud_trial")).toEqual([
      {
        spaceId: "s1",
        dir: "/work/app",
        file: "triage.md",
        triggerContext: "https://github.com/o/app/issues/3",
      },
    ]);
    listeners[0]!({ kind: "terminal.exited", data: { terminal_id: "t1", exit_code: exitCode } });
    await vi.waitFor(() => expect(tabs.openPreview.mock.calls).toEqual(opened));
    expect(calls("gh_aw_cloud_result")).toHaveLength(opened.length);
  });

  it("is blocked without a lock file and on a machine", () => {
    expect(runOnGitHubBlock({ ...row, compiled: false }, "s1")).toBe(
      "not compiled: run `gh aw compile` and push",
    );
    expect(runOnGitHubBlock(row, "box::s1")).toBe("local spaces only");
    expect(runOnGitHubBlock(row, "s1")).toBeNull();
  });
});
