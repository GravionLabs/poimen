import { commandView } from "../space-panel/project-rail";
import type { EditorTabs } from "./editor-tabs";
import type { ShortcutAction } from "./shortcuts";
import type { UiState } from "./ui-state";

/** The terminal font changes by this many points per zoom step. */
const ZOOM_STEP = 1;

/** Runs an action that only changes the window layout; `false` when `action` is another one. */
export function runViewAction(
  ui: UiState,
  views: { toggle(id: string): void; togglePanel(): void },
  action: ShortcutAction,
): boolean {
  const view = commandView(action);
  if (view) {
    views.toggle(view);
    return true;
  }
  switch (action) {
    case "toggleSidebar":
      ui.toggleSidebar();
      break;
    case "toggleOutput":
      ui.togglePanel();
      break;
    case "toggleSpacePanel":
      views.togglePanel();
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

type Tabs = Pick<EditorTabs, "activeId" | "close" | "closeAll" | "split" | "cycle">;

/**
 * Runs an action on the tabs of the editor area or the panes of the active one (`stepPane`);
 * `false` when `action` is another one.
 */
export function runTabAction(
  tabs: Tabs,
  stepPane: (delta: 1 | -1) => void,
  action: ShortcutAction,
): boolean {
  const active = tabs.activeId();
  switch (action) {
    case "closeTab":
      if (active) tabs.close(active);
      break;
    case "closeAll":
      tabs.closeAll();
      break;
    case "splitRight":
      if (active) tabs.split(active, "row");
      break;
    case "splitDown":
      if (active) tabs.split(active, "column");
      break;
    case "nextTab":
      tabs.cycle(1);
      break;
    case "previousTab":
      tabs.cycle(-1);
      break;
    case "focusNextPane":
      stepPane(1);
      break;
    case "focusPreviousPane":
      stepPane(-1);
      break;
    default:
      return false;
  }
  return true;
}
