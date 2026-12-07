// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import { ACTIVITY_ENTRIES } from "../core/activity-items";
import { POIMEN_COMMANDS } from "../core/command-palette";
import { EditorTabs, GITHUB_TAB, tabKind } from "../core/editor-tabs";
import { UI_STORAGE } from "../core/ui-state";

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

describe("GitHub entry points", () => {
  beforeEach(() => {
    TestBed.resetTestingModule();
    TestBed.configureTestingModule({ providers: [{ provide: UI_STORAGE, useValue: null }] });
  });

  it("opens one pinned github tab and only activates it afterwards", () => {
    const tabs = TestBed.inject(EditorTabs);
    expect(tabKind(GITHUB_TAB)).toBe("github");
    tabs.open("a", true);
    tabs.openGithub();
    tabs.open("b", true);
    tabs.openGithub();
    expect(tabs.tabs().filter((t) => t.paneId === GITHUB_TAB)).toEqual([
      { paneId: GITHUB_TAB, pinned: true },
    ]);
    expect(tabs.activeId()).toBe(GITHUB_TAB);
  });

  it("is offered by the activity bar (as a tab) and the command palette", () => {
    expect(ACTIVITY_ENTRIES.find((v) => v.id === "github")).toMatchObject({
      label: "GitHub",
      target: { kind: "tab", tab: "github" },
    });
    expect(POIMEN_COMMANDS).toContainEqual({ id: "openGithub", title: "Open GitHub" });
  });
});
