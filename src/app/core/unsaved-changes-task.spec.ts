// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorDocuments } from "./editor-documents";
import { EditorTabs, changesTab } from "./editor-tabs";
import { tauri } from "./tauri.mock";
import { UnsavedChanges } from "./unsaved-changes";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("./tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const TASK = "/tasks/t";
const FILE = "/tasks/t/repo/a.ts";

describe("unsaved edits in the diff of a task space (#1338)", () => {
  beforeEach(() => {
    tauri.reset();
    TestBed.resetTestingModule();
  });

  function setup() {
    const docs = TestBed.inject(EditorDocuments);
    const tabs = TestBed.inject(EditorTabs);
    const unsaved = TestBed.inject(UnsavedChanges);
    docs.hold(changesTab("/tasks/t/repo"), FILE);
    tabs.openPinned(changesTab(TASK));
    return { docs, tabs, unsaved };
  }

  it("marks the task's Changes tab and asks before closing it", async () => {
    const { docs, tabs, unsaved } = setup();
    vi.spyOn(docs, "dirtyPaths").mockReturnValue([FILE]);
    TestBed.tick();
    expect(tabs.unsaved().has(changesTab(TASK))).toBe(true);
    const closing = tabs.closeGuard!([changesTab(TASK)]);
    expect(closing).not.toBeNull();
    expect(unsaved.question()?.paths).toEqual([FILE]);
    unsaved.question()!.answer("cancel");
    expect(await closing).toBe(false);
  });
});
