import { ChangeDetectionStrategy, Component, computed, inject } from "@angular/core";
import { EditorTabs } from "../core/editor-tabs";
import { joinPath } from "../core/path";
import { SpacesStore } from "../core/spaces-store";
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
}
