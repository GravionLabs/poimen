import type { ShortcutAction } from "./shortcuts";
import type { UiState } from "./ui-state";

/** The terminal font changes by this many points per zoom step. */
const ZOOM_STEP = 1;

/** Runs an action that only changes the window layout; `false` when `action` is another one. */
export function runViewAction(ui: UiState, action: ShortcutAction): boolean {
  switch (action) {
    case "toggleSidebar":
      ui.toggleSidebar();
      break;
    case "toggleOutput":
      ui.togglePanel();
      break;
    case "toggleSpacePanel":
      ui.spacePanel.toggle();
      break;
    case "zoomIn":
      ui.zoomBy(ZOOM_STEP);
      break;
    case "zoomOut":
      ui.zoomBy(-ZOOM_STEP);
      break;
    case "zoomReset":
      ui.zoomBy(null);
      break;
    default:
      return false;
  }
  return true;
}
