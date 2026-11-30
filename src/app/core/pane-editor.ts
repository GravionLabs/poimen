import { Injectable, inject } from "@angular/core";
import { EditorTabs, tabPaneId } from "./editor-tabs";
import { SettingsStore } from "./settings";
import { splitId, treeTerminals } from "./snapshot";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";

/** Why a pane on a machine has no pane editor. */
export const PANE_EDITOR_REMOTE_REASON = "Not available for a pane on a remote machine";

/** Why the pane `id` has no pane editor, or `null` when it has one. */
export function paneEditorUnavailable(id: string): string | null {
  return splitId(id).machine !== undefined ? PANE_EDITOR_REMOTE_REASON : null;
}

/** "Open editor" of a pane (#1402): its editor tab, placed as `paneEditor.placement` says. */
@Injectable({ providedIn: "root" })
export class PaneEditorOpener {
  private readonly editor = inject(EditorTabs);
  private readonly store = inject(SpacesStore);
  private readonly settings = inject(SettingsStore);
  private readonly actions = inject(SpaceActions);

  /** "Open Pane Editor": the editor of the pane the active tab is about. */
  openActive(): void {
    const tab = this.editor.activeId();
    this.open(tab === null ? null : tabPaneId(tab));
  }

  /** Without a pane, or for one on a machine, a notice says why nothing opens. */
  open(paneId: string | null): void {
    const pane = paneId === null ? undefined : this.store.panes().get(paneId);
    if (!pane) {
      this.actions.notify("Open Pane Editor: there is no focused pane");
      return;
    }
    const id = pane.terminal_id;
    const reason = paneEditorUnavailable(id);
    if (reason) {
      this.actions.notify(`Open Pane Editor: ${reason}`);
      return;
    }
    // A split tab shows its panes under the id of whichever leaf was opened.
    const tab = this.store.all().tabs.find((t) => t.tab_id === pane.tab_id);
    const shownAs = [id, ...treeTerminals(tab?.root)].find((leaf) => this.editor.groupOf(leaf));
    this.editor.openPaneEditor(
      id,
      shownAs ?? id,
      this.settings.settings().paneEditorPlacement === "same-group",
    );
  }
}
