import { Injectable, Injector, inject } from "@angular/core";
import { PaneEditorStates } from "../pane-editor/pane-editor-state";
import { EditorTabs, tabPaneId } from "./editor-tabs";
import { joinPath } from "./path";
import { SettingsStore } from "./settings";
import { splitId, treeTerminals } from "./snapshot";
import { SpaceActions } from "./space-actions";
import { SpacesStore } from "./spaces-store";
import { UnsavedChanges } from "./unsaved-changes";

/** Why a pane on a machine has no pane editor. */
export const PANE_EDITOR_REMOTE_REASON = "Not available for a pane on a remote machine";

/** Why the pane `id` has no pane editor, or `null` when it has one. */
export function paneEditorUnavailable(id: string): string | null {
  return splitId(id).machine !== undefined ? PANE_EDITOR_REMOTE_REASON : null;
}

/** A file below the root of a pane, as `fs_pane_file` answers it. */
export interface PaneFile {
  root: string;
  /** Relative to `root`. */
  path: string;
}

/** "Open editor" of a pane (#1402): its editor tab, placed as `paneEditor.placement` says. */
@Injectable({ providedIn: "root" })
export class PaneEditorOpener {
  private readonly editor = inject(EditorTabs);
  private readonly store = inject(SpacesStore);
  private readonly settings = inject(SettingsStore);
  private readonly actions = inject(SpaceActions);
  private readonly states = inject(PaneEditorStates);
  /** For `UnsavedChanges`, which a terminal that only offers file links does not need. */
  private readonly injector = inject(Injector);

  /** "Open Pane Editor": the editor of the pane the active tab is about. */
  openActive(): void {
    const tab = this.editor.activeId();
    this.open(tab === null ? null : tabPaneId(tab));
  }

  /**
   * Opens the editor of the pane on `file` (#1404), scrolled to `at` when it names a line. The
   * tree switches to the root of the file when it shows another one; unsaved files of the old root
   * need a choice first, and "Cancel" leaves the editor as it is. `false` when no editor opened.
   */
  async openFile(
    paneId: string,
    file: PaneFile,
    at: { line?: number; column?: number },
  ): Promise<boolean> {
    if (!this.open(paneId)) return false;
    const state = this.states.of(paneId);
    const unsaved = this.injector.get(UnsavedChanges);
    if (state.root() !== file.root) {
      const old = state.files().map((f) => f.path);
      if (!(await unsaved.closeFiles(paneId, old))) return true;
      state.switchTo(file.root);
    }
    const path = joinPath(file.root, file.path);
    unsaved.openFile(paneId, path, false);
    state.position.set(
      at.line === undefined ? null : { path, line: at.line, column: at.column ?? 1 },
    );
    return true;
  }

  /** Without a pane, or for one on a machine, a notice says why nothing opens (`false`). */
  open(paneId: string | null): boolean {
    const pane = paneId === null ? undefined : this.store.panes().get(paneId);
    if (!pane) {
      this.actions.notify("Open Pane Editor: there is no focused pane");
      return false;
    }
    const id = pane.terminal_id;
    const reason = paneEditorUnavailable(id);
    if (reason) {
      this.actions.notify(`Open Pane Editor: ${reason}`);
      return false;
    }
    // A split tab shows its panes under the id of whichever leaf was opened.
    const tab = this.store.all().tabs.find((t) => t.tab_id === pane.tab_id);
    const shownAs = [id, ...treeTerminals(tab?.root)].find((leaf) => this.editor.groupOf(leaf));
    this.editor.openPaneEditor(
      id,
      shownAs ?? id,
      this.settings.settings().paneEditorPlacement === "same-group",
    );
    return true;
  }
}
