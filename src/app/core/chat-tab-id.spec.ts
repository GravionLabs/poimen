// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
import { chatPane, chatTab } from "./chat-tab-id";
import { EditorTabs, tabKind, tabPaneId } from "./editor-tabs";

describe("chat tab ids (#1845)", () => {
  beforeAll(() => {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  });

  it("name their pane", () => {
    expect(chatPane(chatTab("t1"))).toBe("t1");
    expect(tabKind(chatTab("t1"))).toBe("chat");
    expect(tabPaneId(chatTab("t1"))).toBe("t1");
    expect(chatPane("t1")).toBeNull();
  });

  it("is one tab per pane that closes with it", () => {
    localStorage.clear();
    const editor = TestBed.inject(EditorTabs);
    editor.open("t1", true);
    editor.openPinned(chatTab("t1"));
    editor.openPinned(chatTab("t1"));
    expect([...editor.openIds()]).toEqual(["t1", chatTab("t1")]);
    editor.closePane("t1");
    expect([...editor.openIds()]).toEqual([]);
  });
});
