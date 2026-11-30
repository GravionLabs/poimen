import type { Injector } from "@angular/core";
import { EditorTabs, tabPaneId } from "../core/editor-tabs";
import { PaneEditorOpener, type PaneFile } from "../core/pane-editor";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";

/**
 * "Open in pane editor" of the Files section's tree (ADR 0023): opens the file `path` (absolute) in the
 * editor of a pane of the space whose root holds it, the pane of the active tab first.
 */
export async function openInPaneEditor(
  injector: Injector,
  spaceId: string,
  path: string,
): Promise<void> {
  const tab = injector.get(EditorTabs).activeId();
  const active = tab === null ? null : tabPaneId(tab);
  const panes = [...injector.get(SpacesStore).panes().values()]
    .filter((pane) => pane.space_id === spaceId)
    .map((pane) => pane.terminal_id)
    .sort((a, b) => Number(b === active) - Number(a === active));
  const bridge = injector.get(TauriBridge);
  for (const pane of panes) {
    let file: PaneFile | null;
    try {
      file = await bridge.invoke<PaneFile | null>("fs_pane_file", { pane, path });
    } catch {
      // A pane without a directory has no root.
      continue;
    }
    if (file) {
      await injector.get(PaneEditorOpener).openFile(pane, file, {});
      return;
    }
  }
  injector
    .get(SpaceActions)
    .fail("Open in pane editor: no pane of the space has this file below its root");
}
