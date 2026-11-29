// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { CommandPalette } from "../core/command-palette";
import { EditorTabs } from "../core/editor-tabs";
import { Keymap } from "../core/keymap";
import { SpaceActions } from "../core/space-actions";
import { TaskStarter } from "../core/task-start";
import { TauriBridge } from "../core/tauri";
import { StartPage } from "./start-page";

function setup(pickDirectory: () => Promise<string | null> = async () => "/work/app") {
  const spaces = { ask: vi.fn(), fail: vi.fn() };
  const tasks = { start: vi.fn(async () => true) };
  const palette = { open: vi.fn() };
  const editor = { openSettings: vi.fn() };
  const keys = signal("Ctrl+Shift+P");
  TestBed.resetTestingModule();
  TestBed.configureTestingModule({
    providers: [
      { provide: TauriBridge, useValue: { pickDirectory } },
      { provide: SpaceActions, useValue: spaces },
      { provide: TaskStarter, useValue: tasks },
      { provide: CommandPalette, useValue: palette },
      { provide: EditorTabs, useValue: editor },
      { provide: Keymap, useValue: { label: () => keys() } },
    ],
  });
  TestBed.overrideComponent(StartPage, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/start-page/start-page.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(StartPage);
  fixture.detectChanges();
  const root = fixture.nativeElement as HTMLElement;
  const click = async (name: string) => {
    root.querySelector<HTMLButtonElement>(`button.${name}`)!.click();
    await fixture.whenStable();
  };
  return { spaces, tasks, palette, editor, keys, fixture, root, click };
}

describe("StartPage (#1444)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
      teardown: { destroyAfterEach: true },
    });
  });

  it("opens the space dialog on the picked repository", async () => {
    const { spaces, click } = setup();
    await click("add-repository");
    expect(spaces.ask).toHaveBeenCalledWith("/work/app");
  });

  it("opens the empty space dialog for a new space", async () => {
    const pick = vi.fn(async () => "/work/app");
    const { spaces, click } = setup(pick);
    await click("new-space");
    expect(spaces.ask).toHaveBeenCalledWith();
    expect(pick).not.toHaveBeenCalled();
  });

  it("starts a task in the picked repository", async () => {
    const { tasks, spaces, click } = setup();
    await click("start-task");
    expect(tasks.start).toHaveBeenCalledWith("/work/app");
    expect(spaces.ask).not.toHaveBeenCalled();
  });

  it("does nothing when the directory picker is cancelled", async () => {
    const { tasks, spaces, click } = setup(async () => null);
    await click("add-repository");
    await click("start-task");
    expect(spaces.ask).not.toHaveBeenCalled();
    expect(tasks.start).not.toHaveBeenCalled();
    expect(spaces.fail).not.toHaveBeenCalled();
  });

  it("says why the directory picker failed", async () => {
    const { tasks, spaces, click } = setup(async () => {
      throw new Error("no dialog");
    });
    await click("start-task");
    expect(spaces.fail).toHaveBeenCalledWith("Start task: Error: no dialog");
    expect(tasks.start).not.toHaveBeenCalled();
  });

  it("opens the Server settings for the agent setup and the command palette", async () => {
    const { editor, palette, click } = setup();
    await click("setup");
    expect(editor.openSettings).toHaveBeenCalledWith("server");
    await click("palette");
    expect(palette.open).toHaveBeenCalledOnce();
  });

  it("shows the shortcut of the palette, and none when it is unbound", () => {
    const { root, keys, fixture } = setup();
    expect(root.querySelector("kbd")?.textContent).toBe("Ctrl+Shift+P");
    keys.set("");
    fixture.detectChanges();
    expect(root.querySelector("kbd")).toBeNull();
  });
});
