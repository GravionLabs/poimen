import { Injectable, inject } from "@angular/core";
import { EditorTabs } from "../core/editor-tabs";
import { ExternalEditor } from "../core/external-editor";
import { PaneEditorOpener, paneEditorUnavailable, type PaneFile } from "../core/pane-editor";
import { SettingsStore } from "../core/settings";
import { TauriBridge } from "../core/tauri";
import { plainGroups, type MenuGroup } from "../ui/context-menu/menu-model";
import type { FileLinkTarget, ResolvedFile } from "./file-links";

/**
 * The entries of the menu a link to a file opens: the editor, the pane editor (#1404, not for a
 * pane on a machine), the preview tab (#1004), and for a changed file the Changes tab. Constants:
 * the menu takes the same groups on every check.
 */
const OPEN = { id: "open", label: "Open in editor" };
const PANE_EDITOR = { id: "pane-editor", label: "Open in pane editor" };
const PREVIEW = { id: "preview", label: "Preview" };
const CHANGES = { id: "changes", label: "Show in Changes" };
const menus = (entries: { id: string; label: string }[]) => ({
  plain: plainGroups(entries),
  changed: plainGroups([...entries, CHANGES]),
});
const LOCAL_MENUS = menus([OPEN, PANE_EDITOR, PREVIEW]);
const REMOTE_MENUS = menus([OPEN, PREVIEW]);

export function fileLinkMenu(changed: boolean, paneId: string): MenuGroup[] {
  const of = paneEditorUnavailable(paneId) ? REMOTE_MENUS : LOCAL_MENUS;
  return changed ? of.changed : of.plain;
}

/** What clicking a file path in a terminal does (#1003). */
@Injectable({ providedIn: "root" })
export class FileLinkActions {
  private readonly bridge = inject(TauriBridge);
  private readonly editor = inject(ExternalEditor);
  private readonly tabs = inject(EditorTabs);
  private readonly settings = inject(SettingsStore);
  private readonly paneEditors = inject(PaneEditorOpener);

  /** The files the `paths` of a line name, `null` for what is not an existing file. */
  resolve(dir: string, paths: string[]): Promise<(ResolvedFile | null)[]> {
    return this.bridge.invoke<(ResolvedFile | null)[]>("resolve_file_links", { dir, paths });
  }

  /**
   * A Cmd/Ctrl+click on a link of the pane `paneId`. With `fileLinks.open` = `pane-editor` the
   * file opens there and the answer is `null`; else it says whether the file is changed, for the
   * menu to show.
   */
  async click(paneId: string, target: FileLinkTarget): Promise<boolean | null> {
    const inPaneEditor = this.settings.settings().fileLinksOpen === "pane-editor";
    if (inPaneEditor && !paneEditorUnavailable(paneId)) {
      await this.openInPaneEditor(paneId, target);
      return null;
    }
    return this.isChanged(target);
  }

  /** Whether the file is one of the changes of its worktree (against the base). */
  async isChanged(target: FileLinkTarget): Promise<boolean> {
    const repo = target.file.repo;
    if (!repo) return false;
    try {
      const list = await this.bridge.invoke<{ files: { path: string }[] }>("changes_list", {
        dir: repo.root,
        scope: "base",
      });
      return list.files.some((f) => f.path === repo.rel);
    } catch {
      return false;
    }
  }

  open(target: FileLinkTarget): void {
    void this.editor.open(target.file.path, { line: target.line, column: target.column });
  }

  /**
   * Opens the file at its position in the editor of the pane; a file outside the pane's root, or
   * one the backend cannot place, opens in the preview tab.
   */
  async openInPaneEditor(paneId: string, target: FileLinkTarget): Promise<void> {
    let file: PaneFile | null = null;
    try {
      file = await this.bridge.invoke<PaneFile | null>("fs_pane_file", {
        pane: paneId,
        path: target.file.path,
      });
    } catch {
      // The preview below shows the file, or says why it cannot.
    }
    if (!file || !(await this.paneEditors.openFile(paneId, file, target))) this.preview(target);
  }

  /** The entry `id` of the menu (`fileLinkMenu`) for `target`, a link of the pane `paneId`. */
  pick(id: string, target: FileLinkTarget, paneId: string): void {
    if (id === "changes") this.showInChanges(target);
    else if (id === "preview") this.preview(target);
    else if (id === "pane-editor") void this.openInPaneEditor(paneId, target);
    else this.open(target);
  }

  /** Opens the read-only preview tab of the file. */
  preview(target: FileLinkTarget): void {
    this.tabs.openPreview(target.file.path);
  }

  showInChanges(target: FileLinkTarget): void {
    const repo = target.file.repo;
    if (repo) this.tabs.openChanges(repo.root, repo.rel);
  }
}
