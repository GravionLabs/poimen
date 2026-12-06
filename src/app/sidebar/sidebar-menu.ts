import type { ShortcutAction } from "../core/shortcuts";
import type { MenuEntry, MenuGroup } from "../ui/context-menu/menu-model";

/** A row's context menu: `kind` says what was clicked, `action` what was picked. */
export interface SidebarMenuAction {
  kind: "workspace" | "pane";
  id: string;
  action:
    | "new-terminal"
    | "new-space"
    | "new-worktree-space"
    | "split-right"
    | "split-down"
    | "start-agent"
    | "resume-session"
    | "rename"
    | "restart"
    | "mark-unread"
    | "close"
    | "close-space"
    | "rename-space"
    | "pin-space"
    | "unpin-space"
    | "start-task"
    | "cleanup-tasks"
    | "show-changes"
    | "open-in-editor"
    | "open-editor";
}

/** One entry of a context menu. */
export interface SidebarMenuItem {
  action: SidebarMenuAction["action"];
  label: string;
  /** The shortcut of the command the entry runs; its chord is set by the sidebar (#1780). */
  shortcut?: ShortcutAction;
  /** The chord of `shortcut` as the keymap shows it; unset when the action is unbound (#1780). */
  chord?: string;
  /** Why the entry cannot be used (its machine is not connected, #693); set means disabled. */
  disabled?: string;
}

/** A group of context menu entries; `label` is the heading, `null` for the built-in group. */
export interface SidebarMenuGroup {
  id: string;
  label: string | null;
  items: SidebarMenuItem[];
}

/**
 * Groups of the context menu of a workspace row or a pane row: the built-in actions.
 */
export function sidebarMenuItems(
  kind: SidebarMenuAction["kind"],
  /** The space is in a repository: it offers to start a task. */
  repo = false,
  /** The terminal runs on an older PTY host: it offers a restart on the new one. */
  outdatedHost = false,
  /** The row is on a machine that is not connected: every entry is disabled with this reason. */
  blocked: string | null = null,
  /** The row is an agent that is done or idle and not unread (#725). */
  markable = false,
  /** Whether a local space is pinned (#710); `null` offers no pin entry (pane, remote space). */
  pinned: boolean | null = null,
  /** Why "Resume session..." is disabled (a remote machine, #986); `null` when it is offered. */
  resumeBlocked: string | null = null,
  /** Why "New space…" and "New worktree space…" are disabled (a remote space); `null`: offered. */
  createBlocked: string | null = null,
  /** Why "Open editor" of a pane is disabled (a remote machine, #1402); `null`: offered. */
  editorBlocked: string | null = null,
  /** A local multi-repo task space (#1440): the cleanup entry cleans up the task as a whole. */
  multiRepo = false,
): SidebarMenuGroup[] {
  const cleanup = {
    action: "cleanup-tasks" as const,
    label: multiRepo ? "Clean up task…" : "Clean up merged tasks",
  };
  const create = (action: "new-space" | "new-worktree-space", label: string) => ({
    action,
    label,
    ...(createBlocked ? { disabled: createBlocked } : {}),
  });
  const resume = {
    action: "resume-session" as const,
    label: "Resume session...",
    ...(resumeBlocked ? { disabled: resumeBlocked } : {}),
  };
  const builtin: SidebarMenuGroup = {
    id: "builtin",
    label: null,
    items:
      kind === "workspace"
        ? [
            {
              action: "new-terminal",
              label: "New pane",
              shortcut: "newTerminal",
            },
            create("new-space", "New space…"),
            // A remote space may be a git space we cannot see: the entry says why it is off.
            ...(repo || createBlocked ? [create("new-worktree-space", "New worktree space…")] : []),
            resume,
            ...(repo
              ? [
                  { action: "show-changes" as const, label: "Show changes" },
                  {
                    action: "start-task" as const,
                    label: "Start task from issue…",
                  },
                ]
              : []),
            ...(repo || multiRepo ? [cleanup] : []),
            { action: "open-in-editor" as const, label: "Open in editor" },
            ...(pinned === null
              ? []
              : [
                  pinned
                    ? { action: "unpin-space" as const, label: "Unpin space" }
                    : { action: "pin-space" as const, label: "Pin space" },
                ]),
            { action: "rename-space", label: "Rename space..." },
            { action: "close-space", label: "Close space" },
          ]
        : [
            ...(markable ? [{ action: "mark-unread" as const, label: "Mark as unread" }] : []),
            {
              action: "open-editor" as const,
              label: "Open editor",
              ...(editorBlocked ? { disabled: editorBlocked } : {}),
            },
            {
              action: "split-right",
              label: "Split right",
              shortcut: "splitRight",
            },
            {
              action: "split-down",
              label: "Split down",
              shortcut: "splitDown",
            },
            { action: "start-agent", label: "Start agent..." },
            resume,
            { action: "rename", label: "Rename..." },
            ...(outdatedHost
              ? [
                  {
                    action: "restart" as const,
                    label: "Restart terminal on the new host...",
                  },
                ]
              : []),
            { action: "close", label: "Close pane..." },
          ],
  };
  return [
    blocked
      ? {
          ...builtin,
          items: builtin.items.map((item) => ({ ...item, disabled: blocked })),
        }
      : builtin,
  ];
}

/** Where each entry of a space menu stands: its group, in the order of the group (#1778). */
const SPACE_MENU_ORDER: Record<"top" | "place" | "space", string[]> = {
  top: ["new-terminal", "new-space", "new-worktree-space", "resume-session"],
  place: [
    "show-changes",
    "start-task",
    "cleanup-tasks",
    "open-in-editor",
    "copy-path",
    "change-color",
  ],
  space: ["configure-space", "rename-space", "pin-space", "unpin-space", "toggle-details"],
};

/**
 * The space menu in one order: the actions without a heading, "Repository" (or "Folder" outside a
 * repository), "Space", and "Close space" alone at the end. `builtin` and `extra` give the entries,
 * each is placed by its id; an empty group is left out. `blocked` disables every entry.
 */
export function spaceMenuGroups(
  builtin: SidebarMenuGroup[],
  extra: MenuGroup[],
  blocked: string | null = null,
): MenuGroup[] {
  const all: MenuEntry[] = [
    ...builtin.flatMap((g) =>
      g.items.map((i) => ({
        id: i.action,
        label: i.label,
        ...(i.chord ? { shortcut: i.chord } : {}),
        disabled: i.disabled,
      })),
    ),
    ...extra.flatMap((g) => g.items),
  ].map((i) => (blocked ? { ...i, disabled: blocked } : i));
  const pick = (ids: string[]) => ids.flatMap((id) => all.filter((i) => i.id === id));
  const place = pick(SPACE_MENU_ORDER.place);
  const repo = place.some((i) => ["show-changes", "start-task", "cleanup-tasks"].includes(i.id));
  const groups: MenuGroup[] = [
    { id: "top", items: pick(SPACE_MENU_ORDER.top) },
    { id: "place", label: repo ? "Repository" : "Folder", items: place },
    { id: "space", label: "Space", items: pick(SPACE_MENU_ORDER.space) },
    { id: "close", items: pick(["close-space"]) },
  ];
  return groups.filter((g) => g.items.length > 0);
}

/** Where each entry of a pane menu stands: its group, in the order of the group (#1779). */
const PANE_MENU_ORDER: Record<"top" | "agent" | "pane", string[]> = {
  top: ["mark-unread", "split-right", "split-down"],
  agent: ["start-agent", "resume-session"],
  pane: ["rename", "open-editor", "restart"],
};

/**
 * The pane menu in one order: the actions without a heading, "Agent", "Pane", the snippets (`snippets`,
 * `null` when none are configured for the pane), and "Close pane" alone at the end. `builtin` gives
 * the entries, each is placed by its id; an empty group is left out.
 */
export function paneMenuGroups(
  builtin: SidebarMenuGroup[],
  snippets: MenuGroup | null,
): MenuGroup[] {
  const all: MenuEntry[] = builtin.flatMap((g) =>
    g.items.map((i) => ({
      id: i.action,
      label: i.label,
      ...(i.chord ? { shortcut: i.chord } : {}),
      disabled: i.disabled,
    })),
  );
  const pick = (ids: string[]) => ids.flatMap((id) => all.filter((i) => i.id === id));
  const groups: MenuGroup[] = [
    { id: "top", items: pick(PANE_MENU_ORDER.top) },
    { id: "agent", label: "Agent", items: pick(PANE_MENU_ORDER.agent) },
    { id: "pane", label: "Pane", items: pick(PANE_MENU_ORDER.pane) },
    ...(snippets ? [snippets] : []),
    { id: "close", items: pick(["close"]) },
  ];
  return groups.filter((g) => g.items.length > 0);
}

/**
 * The builtin groups with the chord of each entry that has a shortcut (#1780): `label` gives the
 * chord of an action (the keymap, settings over defaults); an empty chord leaves the entry bare.
 */
export function withChords(
  groups: SidebarMenuGroup[],
  label: (action: ShortcutAction) => string,
): SidebarMenuGroup[] {
  return groups.map((g) => ({
    ...g,
    items: g.items.map((i) => {
      const chord = i.shortcut ? label(i.shortcut) : "";
      return chord ? { ...i, chord } : i;
    }),
  }));
}
