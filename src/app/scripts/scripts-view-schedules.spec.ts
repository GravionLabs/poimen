// @vitest-environment jsdom
/** The schedule of a gh-aw workflow in the row of the Scripts tab (#1890). */
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorTabs } from "../core/editor-tabs";
import { Machines } from "../core/machines";
import type { ScriptList, ScriptRow } from "../core/scripts";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE } from "../core/ui-state";
import { ScriptEditor } from "./script-editor";
import { ScriptsView } from "./scripts-view";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));

beforeAll(() => {
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});

const WORKFLOW = ".github/workflows/nightly.md";

const workflow: ScriptRow = {
  path: `/work/app/${WORKFLOW}`,
  fileName: "nightly.md",
  name: "nightly",
  description: null,
  harness: "claude",
  triggers: ["schedule 0 9 * * * (UTC)"],
  errors: [],
  hidden: null,
  trust: "trusted",
  inputs: [],
  usesFile: false,
  usesSelection: false,
  needsScheduleConsent: false,
  droppedTools: [],
  ghAw: true,
  compiled: true,
  sandbox: "worktree",
};

const list: ScriptList = {
  projectDir: "/work/app/.agents/scripts",
  projectDirExists: true,
  userDir: null,
  project: [workflow],
  user: [],
  errors: [],
};

async function render(extra: object[] = []) {
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: { getItem: () => null, setItem: () => {} } },
      {
        provide: SpacesStore,
        useValue: {
          all: () => ({
            spaces: [
              {
                space_id: "app",
                label: "app",
                number: 1,
                agent_status: "unknown",
                cwd: "/work/app",
              },
            ],
          }),
          panes: signal(new Map()),
          refresh: async () => undefined,
        },
      },
    ],
  });
  TestBed.overrideComponent(ScriptsView, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/scripts/scripts-view.html", "utf8"),
    },
  });
  TestBed.overrideComponent(ScriptEditor, {
    set: { templateUrl: undefined, styleUrl: undefined, template: "" },
  });
  tauri.answer("scripts_list", () => list);
  tauri.answer("list_machines", () => []);
  tauri.answer("schedules_list", () => ({
    paused: false,
    schedules: [
      {
        key: `script|/work/app|${WORKFLOW}|0 9 * * *|UTC`,
        kind: "script",
        cron: "0 9 * * *",
        timezone: "UTC",
        dir: "/work/app",
        mode: WORKFLOW,
        root: "/work/app",
        path: WORKFLOW,
        enabled: false,
      },
      ...extra,
    ],
  }));
  await TestBed.inject(Machines).refresh();
  const editor = TestBed.inject(EditorTabs);
  editor.openSpace("app");
  TestBed.tick();
  editor.openScripts();
  const fixture = TestBed.createComponent(ScriptsView);
  const el = fixture.nativeElement as HTMLElement;
  const show = async () => {
    fixture.detectChanges();
    await fixture.whenStable();
    await Promise.resolve();
    fixture.detectChanges();
  };
  await show();
  const find = <T extends Element = Element>(id: string) =>
    el.querySelector<T & HTMLElement>(`[data-testid=${id}]`);
  return { find, show };
}

describe("ScriptsView, gh-aw schedules", () => {
  beforeEach(() => TestBed.resetTestingModule());

  it("shows a workflow that also runs on GitHub as off and switches it on by its path", async () => {
    const { find, show } = await render();
    expect(find("schedule-next")!.textContent!.trim()).toBe("Next: Not scheduled");
    expect(find("schedule-reason")!.textContent).toContain("it also runs on GitHub");
    expect(find("schedule-sandbox")!.textContent).toContain("Sandbox profile: worktree");
    const box = find<HTMLInputElement>("schedule-switch")!;
    expect(box.checked).toBe(false);
    box.checked = true;
    box.dispatchEvent(new Event("change"));
    await show();
    expect(tauri.calls("set_script_schedule_enabled")).toEqual([
      { root: "/work/app", path: WORKFLOW, enabled: true },
    ]);
  });

  it("shows the event trigger, why it does not run and the last event that fired it", async () => {
    const { find } = await render([
      {
        key: `script|/work/app|${WORKFLOW}|github|when /nightly is written on an issue`,
        kind: "script",
        cron: "",
        timezone: "",
        github: "when /nightly is written on an issue",
        reason: "the repository has no GitHub remote",
        triggered_by: "/nightly on issue #7 by alice",
        dir: "/work/app",
        mode: WORKFLOW,
        root: "/work/app",
        path: WORKFLOW,
        enabled: false,
      },
    ]);
    expect(find("schedule-github")!.textContent).toContain(
      "when /nightly is written on an issue: the repository has no GitHub remote",
    );
    expect(find("schedule-triggered")!.textContent!.trim()).toBe(
      "Last trigger: /nightly on issue #7 by alice",
    );
  });
});
