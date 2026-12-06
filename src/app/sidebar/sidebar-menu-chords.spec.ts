import { describe, expect, it } from "vitest";
import {
  DEFAULT_SHORTCUTS,
  formatShortcut,
  type ShortcutAction,
  type Shortcuts,
} from "../core/shortcuts";
import { paneMenuGroups, sidebarMenuItems, spaceMenuGroups, withChords } from "./sidebar-menu";

/** The chord label of each action as `Keymap.label` gives it: the settings over the defaults. */
function labelOf(rebind: Partial<Shortcuts> = {}) {
  const shortcuts: Shortcuts = { ...DEFAULT_SHORTCUTS, ...rebind };
  return (action: ShortcutAction) => formatShortcut(shortcuts[action], false);
}

describe("sidebar menu chords (#1780)", () => {
  it("shows the chord of New pane on a space and of the split entries on a pane", () => {
    const label = labelOf();
    const space = spaceMenuGroups(withChords(sidebarMenuItems("workspace"), label), []);
    const pane = paneMenuGroups(withChords(sidebarMenuItems("pane"), label), null);
    const chord = (groups: typeof space, label: string) =>
      groups.flatMap((g) => g.items).find((i) => i.label === label)?.shortcut;
    expect(chord(space, "New pane")).toBe(label("newTerminal"));
    expect(chord(pane, "Split right")).toBe(label("splitRight"));
    expect(chord(pane, "Split down")).toBe(label("splitDown"));
    expect(chord(space, "Split right")).toBeUndefined();
  });

  it("shows the new chord of a rebound action and no chord for an unbound one", () => {
    const label = labelOf({ splitRight: "CmdOrCtrl+Alt+R", splitDown: "" });
    const pane = paneMenuGroups(withChords(sidebarMenuItems("pane"), label), null);
    const entry = (label: string) => pane.flatMap((g) => g.items).find((i) => i.label === label);
    expect(entry("Split right")?.shortcut).toBe(label("splitRight"));
    expect(entry("Split down")?.shortcut).toBeUndefined();
  });

  it("gives no chord to an entry without a shortcut", () => {
    const label = labelOf();
    const pane = paneMenuGroups(withChords(sidebarMenuItems("pane"), label), null);
    expect(
      pane.flatMap((g) => g.items).find((i) => i.label === "Rename...")?.shortcut,
    ).toBeUndefined();
  });
});
