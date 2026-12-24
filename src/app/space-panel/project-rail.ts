import type { TemplateRef } from "@angular/core";
import type { HxActivityBarItem } from "@gravionlabs/helix-app/workbench";
import type { ShortcutAction } from "../core/shortcuts";

/** The command that toggles each view, for the shortcut in the tooltip. */
export const VIEW_COMMANDS: Readonly<Record<string, ShortcutAction>> = {
  files: "toggleProjectFiles",
  changes: "toggleProjectChanges",
  checks: "toggleProjectChecks",
};

/** The view a command toggles. */
export function commandView(action: string): string | undefined {
  return Object.keys(VIEW_COMMANDS).find((id) => VIEW_COMMANDS[id] === action);
}

/** Where the shortcut label comes from: the keymap of the app. */
interface ShortcutLabels {
  label(action: ShortcutAction): string | null | undefined;
}

/**
 * The rail at the right window edge (#1562, #1632): one item per visible view. The bar sits
 * straight in the shell's `activity-end` slot, so the shell's child rules frame it like the left
 * bar. The tooltip names the shortcut while one is bound.
 */
export function projectRail(keymap: ShortcutLabels) {
  return {
    items(
      views: readonly { id: string; title: string }[],
      icons: ReadonlyMap<string, TemplateRef<unknown>>,
    ): HxActivityBarItem[] {
      return views.flatMap((view): HxActivityBarItem[] => {
        const icon = icons.get(view.id);
        if (!icon) return [];
        const action = VIEW_COMMANDS[view.id];
        const shortcut = action ? keymap.label(action) : null;
        return [
          {
            id: view.id,
            label: shortcut ? `${view.title} (${shortcut})` : view.title,
            icon,
            position: "top",
          },
        ];
      });
    },
  };
}
