import {
  ChangeDetectionStrategy,
  Component,
  EventEmitter,
  Injector,
  Input,
  Output,
  computed,
  inject,
  signal,
} from "@angular/core";
import { HxButton } from "@gravionlabs/helix-ui";
import { EditorTabs } from "../core/editor-tabs";
import { ExternalEditor } from "../core/external-editor";
import { PaneActions } from "../core/pane-actions";
import { joinPath } from "../core/path";
import { SpaceActions } from "../core/space-actions";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { copyText } from "../sidebar/card-menu";
import { ContextMenu } from "../ui/context-menu/context-menu";
import type { MenuEntry, MenuGroup } from "../ui/context-menu/menu-model";
import { DialogShell } from "../ui/dialog-shell/dialog-shell";
import type { TreeEdit } from "./file-tree-model";
import type { FsEntry } from "./file-watch";
import { openInPaneEditor } from "./open-in-pane-editor";

/** What the menu is about: an entry of the tree, or with an empty path its root. */
export interface MenuTarget {
  /** Relative to the root, with `/`. */
  path: string;
  kind: FsEntry["kind"];
  /** The file has a git status. */
  changed: boolean;
  at: { x: number; y: number };
}

/**
 * The entries for `target`. Folders open in a terminal, files preview; `paneEditor` offers the pane
 * editor (a string: disabled for that reason).
 */
export function fileMenu(target: MenuTarget, paneEditor: boolean | string): MenuGroup[] {
  const entry = (id: string, label: string): MenuEntry => ({ id, label });
  const root = target.path === "";
  const folder = target.kind === "dir";
  const open: MenuEntry[] = [];
  if (folder) {
    open.push(entry("terminal", "Open in Terminal"));
  } else {
    open.push(entry("preview", "Preview"));
    if (paneEditor !== false) {
      const disabled = typeof paneEditor === "string" ? paneEditor : false;
      open.push({ ...entry("pane-editor", "Open in pane editor"), disabled });
    }
  }
  open.push(entry("external", "Open in external editor"));
  if (!folder && target.changed) open.push(entry("changes", "Show in Changes"));
  const groups: MenuGroup[] = [
    { id: "new", items: [entry("new-file", "New File"), entry("new-folder", "New Folder")] },
  ];
  if (!root) {
    groups.push({ id: "edit", items: [entry("rename", "Rename"), entry("delete", "Delete…")] });
  }
  const copy = [entry("copy-path", "Copy Path")];
  if (!root) copy.push(entry("copy-relative", "Copy Relative Path"));
  groups.push({ id: "copy", items: copy }, { id: "open", items: open });
  return groups;
}

/**
 * The context menu of one entry of the file tree (#1426) and the confirmation of its delete. The
 * tree renders it while a menu or the question is open; `done` closes it.
 */
@Component({
  selector: "app-file-tree-actions",
  imports: [ContextMenu, DialogShell, HxButton],
  templateUrl: "./file-tree-actions.html",
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class FileTreeActions {
  private readonly bridge = inject(TauriBridge);
  private readonly tabs = inject(EditorTabs);
  private readonly editor = inject(ExternalEditor);
  private readonly panes = inject(PaneActions);
  private readonly actions = inject(SpaceActions);
  private readonly store = inject(SpacesStore);
  private readonly injector = inject(Injector);

  /** Decorator inputs: the specs run without the compiler transform. */
  @Input({ required: true }) root = "";
  @Input({ required: true }) set target(value: MenuTarget) {
    this.shown.set(value);
    this.confirming.set(false);
  }
  /** The space whose panes "Open in pane editor" uses; without one the entry is left out. */
  @Input() set paneSpace(value: string | undefined) {
    this.space.set(value);
  }
  /** "New File", "New Folder" or "Rename": the tree takes the name in a row. */
  @Output() readonly edit = new EventEmitter<TreeEdit>();
  @Output() readonly done = new EventEmitter<void>();

  protected readonly shown = signal<MenuTarget | null>(null);
  protected readonly confirming = signal(false);
  private readonly space = signal<string | undefined>(undefined);
  private readonly paneEntry = computed((): boolean | string => {
    const space = this.space();
    if (space === undefined) return false;
    const found = [...this.store.panes().values()].some((pane) => pane.space_id === space);
    return found || "The space has no pane";
  });
  protected readonly groups = computed(() => {
    const target = this.shown();
    return target ? fileMenu(target, this.paneEntry()) : [];
  });

  /** A menu that closes after "Delete…" leaves the question open. */
  protected closed(): void {
    if (!this.confirming()) this.done.emit();
  }

  protected pick(id: string): void {
    const target = this.shown()!;
    const { path } = target;
    const folder = target.kind === "dir";
    const absolute = path ? joinPath(this.root, path) : this.root;
    switch (id) {
      case "delete":
        return this.confirming.set(true);
      case "new-file":
      case "new-folder": {
        const dir = folder ? path : path.slice(0, Math.max(path.lastIndexOf("/"), 0));
        this.edit.emit({ type: "new", dir, kind: id === "new-file" ? "file" : "dir" });
        break;
      }
      case "rename":
        this.edit.emit({ type: "rename", path });
        break;
      case "copy-path":
        copyText(absolute, this.actions);
        break;
      case "copy-relative":
        copyText(path, this.actions);
        break;
      case "terminal":
        void this.openTerminal(absolute);
        break;
      case "preview":
        this.tabs.openPreview(absolute);
        break;
      case "pane-editor":
        void openInPaneEditor(this.injector, this.space()!, absolute);
        break;
      case "external":
        void this.editor.open(absolute);
        break;
      case "changes":
        void this.showInChanges(this.root, path);
        break;
    }
    this.done.emit();
  }

  protected async remove(): Promise<void> {
    const { path } = this.shown()!;
    const root = this.root;
    this.done.emit();
    try {
      await this.bridge.invoke("fs_trash", { root, path });
    } catch (error) {
      this.actions.fail(`Cannot delete ${path}: ${String(error)}`);
    }
  }

  private async openTerminal(dir: string): Promise<void> {
    const pane = await this.panes.openTerminalIn(dir);
    if (pane) this.tabs.open(pane.terminal_id, true);
  }

  /** The Changes tab lists paths below the top level of the repository. */
  private async showInChanges(root: string, path: string): Promise<void> {
    try {
      const prefix = await this.bridge.invoke<string>("repo_prefix", { dir: root });
      this.tabs.openChanges(root, `${prefix ?? ""}${path}`);
    } catch (error) {
      this.actions.fail(`Cannot show ${path} in Changes: ${String(error)}`);
    }
  }
}
