import { describe, expect, it } from "vitest";
import { paneEditorTab } from "./core/editor-tabs";
import { PANE_EDITOR_REMOTE_REASON } from "./core/pane-editor";
import { qualifyId } from "./core/snapshot";
import { tabMenuItems } from "./tab-menu";
import { itemsForTab } from "./ui/helix-candidates/tab-bar/tab-bar";

describe("Open editor in the tab menu (#1402)", () => {
  const items = tabMenuItems(false, {
    shortcut: (action) => (action === "openPaneEditor" ? "Ctrl+Shift+E" : ""),
    pane: () => undefined,
    unread: () => new Set(),
  });
  const entries = (tab: string) =>
    itemsForTab(items, tab).filter((i) => i.action === "pane-open-editor");

  it("is offered once for a local pane, with its shortcut", () => {
    expect(entries("t1")).toMatchObject([{ label: "Open editor", shortcut: "Ctrl+Shift+E" }]);
    expect(entries("t1")[0].disabled).toBeUndefined();
  });

  it("is disabled with the reason for a remote pane", () => {
    expect(entries(qualifyId("box", "t1")).map((i) => i.disabled)).toEqual([
      PANE_EDITOR_REMOTE_REASON,
    ]);
  });

  it("is not offered for a tab that is no pane", () => {
    expect(entries(paneEditorTab("t1"))).toEqual([]);
  });
});
