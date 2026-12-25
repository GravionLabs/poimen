import { canMarkUnread } from "./core/attention";
import { olderHost, supportsFlow, type Terminal } from "./core/snapshot";
import type { ShortcutAction } from "./core/shortcuts";
import type { TabBarMenuItem } from "./ui/helix-candidates/tab-bar/tab-bar";
import { tabKind, type EditorTabs } from "./core/editor-tabs";
import { chatTab } from "./core/chat-tab-id";
import { PANE_EDITOR_REMOTE_REASON, paneEditorUnavailable } from "./core/pane-editor";

/** What the tab menu needs from the app. */
export interface TabMenuContext {
  shortcut: (action: ShortcutAction) => string;
  pane: (id: string) => Terminal | undefined;
  unread: () => ReadonlySet<string>;
}

/** The entries of the context menu of a group's tabs; `single` disables the splits. */
export function tabMenuItems(single: boolean, ctx: TabMenuContext): TabBarMenuItem[] {
  const isPane = (id: string) => tabKind(id) === "pane";
  return [
    {
      action: "split-right",
      label: "Split right",
      shortcut: ctx.shortcut("splitRight"),
      disabled: single,
    },
    {
      action: "split-down",
      label: "Split down",
      shortcut: ctx.shortcut("splitDown"),
      disabled: single,
    },
    { action: "close", label: "Close" },
    {
      action: "open-flow",
      label: "Open agent flow",
      appliesTo: (id) => isPane(id) && supportsFlow(ctx.pane(id)),
    },
    {
      action: "open-chat",
      label: "Open as chat",
      appliesTo: (id) => isPane(id) && supportsFlow(ctx.pane(id)),
    },
    {
      action: "pane-open-editor",
      label: "Open editor",
      shortcut: ctx.shortcut("openPaneEditor"),
      appliesTo: (id) => isPane(id) && paneEditorUnavailable(id) === null,
    },
    {
      action: "pane-open-editor",
      label: "Open editor",
      disabled: PANE_EDITOR_REMOTE_REASON,
      appliesTo: (id) => isPane(id) && paneEditorUnavailable(id) !== null,
    },
    { action: "pane-split-right", label: "New pane to the right" },
    { action: "pane-split-down", label: "New pane below" },
    { action: "pane-start-agent", label: "Start agent..." },
    { action: "pane-resume-session", label: "Resume session...", appliesTo: isPane },
    { action: "pane-verify", label: "Run verify", appliesTo: isPane },
    {
      action: "pane-mark-unread",
      label: "Mark as unread",
      appliesTo: (id) => isPane(id) && canMarkUnread(ctx.pane(id), ctx.unread()),
    },
    { action: "pane-rename", label: "Rename pane..." },
    { action: "pane-save-layout", label: "Save current tab as layout…", appliesTo: isPane },
    {
      action: "pane-restart",
      label: "Restart terminal on the new host...",
      appliesTo: (id) => isPane(id) && olderHost(ctx.pane(id)) !== null,
    },
    { action: "pane-close", label: "Close pane..." },
  ];
}

/** Runs a pick of that menu; `paneAction` gets the entries that act on the pane itself. */
export function runTabMenu(
  editor: Pick<EditorTabs, "split" | "close" | "openFlow" | "openPinned">,
  id: string,
  action: string,
  paneAction: (id: string, action: string) => void,
): void {
  if (action === "split-right") editor.split(id, "row");
  else if (action === "split-down") editor.split(id, "column");
  else if (action === "close") editor.close(id);
  else if (action === "open-flow") editor.openFlow(id);
  else if (action === "open-chat") editor.openPinned(chatTab(id));
  else if (action.startsWith("pane-") && tabKind(id) === "pane")
    paneAction(id, action.slice("pane-".length));
}
