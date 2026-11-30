import { ChangeDetectionStrategy, Component, Injector, computed, inject } from "@angular/core";
import { EditorTabs, tabPaneId } from "../core/editor-tabs";
import { PaneEditorOpener, type PaneFile } from "../core/pane-editor";
import { joinPath } from "../core/path";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { FileTree, type OpenedFile } from "../file-tree/file-tree";
import { FileTreeStates } from "../file-tree/file-tree-state";
import { ActiveSpace } from "./active-space";

/**
 * The Files section of the space panel (#1425): the file tree of the space's own directory. A click
 * opens the preview tab of the file, a double click pins it (ADR 0023).
 */
@Component({
  selector: "app-space-panel-files",
  imports: [FileTree],
  templateUrl: "./files-section.html",
  styles: `
    :host {
      display: block;
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FilesSection {
  private readonly store = inject(SpacesStore);
  private readonly tabs = inject(EditorTabs);
  private readonly states = inject(FileTreeStates);
  protected readonly space = inject(ActiveSpace).space;
  private readonly injector = inject(Injector);

  /** The panes of the space, the one of the active tab first. */
  private readonly paneIds = computed(() => {
    const id = this.space()?.space_id;
    const ids = [...this.store.panes().values()]
      .filter((pane) => pane.space_id === id)
      .map((pane) => pane.terminal_id);
    const tab = this.tabs.activeId();
    const active = tab === null ? null : tabPaneId(tab);
    return ids.sort((a, b) => Number(b === active) - Number(a === active));
  });
  protected readonly paneEditorEntry = computed(() =>
    this.paneIds().length > 0 ? true : "The space has no pane",
  );

  /** What the tree of the space remembers while the app runs. */
  protected readonly view = computed(() => {
    const space = this.space();
    return this.states.view(JSON.stringify([space?.space_id, space?.cwd]));
  });

  /** Changes when the branch, the number of changed files or the upstream distance does. */
  protected readonly gitState = computed(() => {
    const id = this.space()?.space_id;
    const repo = this.store.spaces().find((n) => n.workspace.space_id === id)?.repo;
    return JSON.stringify([repo?.branch, repo?.dirty, repo?.ahead, repo?.behind]);
  });

  protected open({ path, pinned }: OpenedFile): void {
    const dir = this.space()?.cwd;
    if (dir) this.tabs.openPreview(joinPath(dir, path), pinned);
  }

  /** Opens the file in the editor of the first pane of the space whose root holds it (ADR 0023). */
  protected async openInPaneEditor(path: string): Promise<void> {
    const dir = this.space()?.cwd;
    if (!dir) return;
    // Asked for here only: the tree itself needs neither of them.
    const bridge = this.injector.get(TauriBridge);
    const actions = this.injector.get(SpaceActions);
    for (const pane of this.paneIds()) {
      let file: PaneFile | null;
      try {
        file = await bridge.invoke<PaneFile | null>("fs_pane_file", {
          pane,
          path: joinPath(dir, path),
        });
      } catch {
        // A pane without a directory has no root.
        continue;
      }
      if (file) {
        this.injector.get(PaneEditorOpener).openFile(pane, file, {});
        return;
      }
    }
    actions.fail("Open in pane editor: no pane of the space has this file below its root");
  }
}
