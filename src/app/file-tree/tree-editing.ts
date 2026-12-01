import { signal, type Injector } from "@angular/core";
import { SpaceActions } from "../core/space-actions";
import type { TauriBridge } from "../core/tauri";
import { childPath, type TreeEdit } from "./file-tree-model";
import type { TreeView } from "./file-tree-state";

/** Moves what is expanded and selected at or below `from` to its new path `to`. */
function renamed(view: TreeView, from: string, to: string): void {
  const moved = (path: string) =>
    path === from || path.startsWith(`${from}/`) ? to + path.slice(from.length) : path;
  view.expanded.update((dirs) => new Set([...dirs].map(moved)));
  view.selected.update((path) => (path === null ? null : moved(path)));
}

/**
 * The name typed in a row of the tree (#1426): a new file or folder, or a new name. The backend
 * (`file_ops.rs`) does the work and the watch of the directory shows it.
 */
export class TreeEditing {
  readonly edit = signal<TreeEdit | null>(null);
  readonly name = signal("");
  private busy = false;

  constructor(
    private readonly bridge: TauriBridge,
    private readonly injector: Injector,
  ) {}

  /** The accessible name of the field. */
  label(): string {
    const edit = this.edit();
    if (edit?.type !== "new") return "New name";
    return edit.kind === "dir" ? "Name of the new folder" : "Name of the new file";
  }

  start(edit: TreeEdit): void {
    this.name.set(edit.type === "rename" ? edit.path.slice(edit.path.lastIndexOf("/") + 1) : "");
    this.edit.set(edit);
  }

  cancel(): void {
    this.edit.set(null);
  }

  /**
   * Does what the field says. An empty or unchanged name only ends the edit; a refused name keeps
   * the field open and a toast says why.
   */
  async submit(root: string, view: TreeView): Promise<void> {
    const edit = this.edit();
    if (!edit || this.busy) return;
    const name = this.name();
    const old =
      edit.type === "rename" ? edit.path.slice(edit.path.lastIndexOf("/") + 1) : undefined;
    if (!name.trim() || name === old) return this.cancel();
    const dir =
      edit.type === "new" ? edit.dir : edit.path.slice(0, Math.max(edit.path.lastIndexOf("/"), 0));
    const path = childPath(dir, name);
    this.busy = true;
    try {
      if (edit.type === "new") {
        await this.bridge.invoke("fs_create", { root, path, kind: edit.kind });
        view.selected.set(path);
      } else {
        await this.bridge.invoke("fs_rename", { root, path: edit.path, name });
        renamed(view, edit.path, path);
      }
      if (this.edit() === edit) this.cancel();
    } catch (error) {
      const what = edit.type === "new" ? "create" : "rename";
      this.injector.get(SpaceActions).fail(`Cannot ${what} ${name}: ${String(error)}`);
    } finally {
      this.busy = false;
    }
  }
}
