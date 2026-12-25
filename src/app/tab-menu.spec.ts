import { describe, expect, it, vi } from "vitest";
import { chatTab } from "./core/chat-tab-id";
import { paneEditorTab } from "./core/editor-tabs";
import { PANE_EDITOR_REMOTE_REASON } from "./core/pane-editor";
import { qualifyId, type Terminal } from "./core/snapshot";
import { runTabMenu, tabMenuItems } from "./tab-menu";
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

describe("Open as chat in the tab menu (#1845)", () => {
  const items = tabMenuItems(false, {
    shortcut: () => "",
    pane: (id) => ({ terminal_id: id, agent: id === "shell" ? undefined : "claude" }) as Terminal,
    unread: () => new Set(),
  });
  const offered = (tab: string) => itemsForTab(items, tab).some((i) => i.action === "open-chat");

  it("is offered for a pane whose agent has transcripts only", () => {
    expect(offered("t1")).toBe(true);
    expect(offered("shell")).toBe(false);
    expect(offered(chatTab("t1"))).toBe(false);
  });

  it("opens the chat tab of the pane and sends nothing else", () => {
    const editor = { split: vi.fn(), close: vi.fn(), openFlow: vi.fn(), openPinned: vi.fn() };
    const paneAction = vi.fn();
    runTabMenu(editor, "t1", "open-chat", paneAction);
    expect(editor.openPinned).toHaveBeenCalledWith(chatTab("t1"));
    expect(paneAction).not.toHaveBeenCalled();
  });
});

describe("Run verify in the tab menu (#2603)", () => {
  const items = tabMenuItems(false, {
    shortcut: () => "",
    pane: () => undefined,
    unread: () => new Set(),
  });
  const offered = (tab: string) =>
    itemsForTab(items, tab).filter((i) => i.action === "pane-verify");

  it("is offered for a pane only", () => {
    expect(offered("t1")).toMatchObject([{ label: "Run verify" }]);
    expect(offered(chatTab("t1"))).toEqual([]);
  });

  it("is passed to the pane action of that pane", () => {
    const editor = { split: vi.fn(), close: vi.fn(), openFlow: vi.fn(), openPinned: vi.fn() };
    const paneAction = vi.fn();
    runTabMenu(editor, "t1", "pane-verify", paneAction);
    expect(paneAction).toHaveBeenCalledWith("t1", "verify");
  });
});
