import type { TemplateRef } from "@angular/core";
import type { HxActivityBarItem } from "@gravionlabs/helix-desktop";

/** The id of the one item; #1632 adds one per view. */
export const PROJECT_ITEM_ID = "project";

/** Where the shortcut label comes from: the keymap of the app. */
interface ShortcutLabels {
  label(action: "toggleSpacePanel"): string | null | undefined;
}

/**
 * The rail at the right window edge (#1562). The bar sits straight in the shell's `activity-end`
 * slot, so the shell's child rules frame it like the left bar. The tooltip names the shortcut
 * while one is bound.
 */
export function projectRail(keymap: ShortcutLabels) {
  return {
    id: PROJECT_ITEM_ID,
    items(icon: TemplateRef<unknown>): HxActivityBarItem[] {
      const shortcut = keymap.label("toggleSpacePanel");
      return [
        {
          id: PROJECT_ITEM_ID,
          label: shortcut ? `Project (${shortcut})` : "Project",
          icon,
          position: "top",
        },
      ];
    },
  };
}
