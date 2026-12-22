import { DestroyRef, Injectable, computed, effect, inject, signal, untracked } from "@angular/core";
import { PaneEditorStates } from "../pane-editor/pane-editor-state";
import { ScriptEditorState } from "../scripts/script-editor-state";
import { EditorDocuments } from "./editor-documents";
import {
  EditorTabs,
  SCRIPTS_TAB,
  changesDir,
  paneEditorPane,
  paneEditorTab,
  previewPath,
  previewTab,
} from "./editor-tabs";
import { PaneCloseGuard, QuitGuard } from "./quit-guard";
import { TauriBridge } from "./tauri";

export type UnsavedAnswer = "save" | "discard" | "cancel";

/** The open question: what happens to these dirty files. */
export interface UnsavedQuestion {
  paths: readonly string[];
  answer(answer: UnsavedAnswer): void;
}

/**
 * Nothing unsaved is lost without a choice (#1337): closing the last view of a dirty file (a preview
 * tab, a file tab of a pane editor, #1406) or the app asks Save, Discard or Cancel
 * (`UnsavedDialog`). A buffer goes with its last view; a script draft (#2422) with the Scripts tab.
 * Also marks the dirty tabs and tells the backend, which holds a close of the window or "Quit" back
 * while files are unsaved (`quit.rs`).
 */
@Injectable({ providedIn: "root" })
export class UnsavedChanges {
  private readonly docs = inject(EditorDocuments);
  private readonly editor = inject(EditorTabs);
  private readonly bridge = inject(TauriBridge);
  private readonly paneEditors = inject(PaneEditorStates);
  private readonly scripts = inject(ScriptEditorState);
  private readonly _question = signal<UnsavedQuestion | null>(null);
  readonly question = this._question.asReadonly();

  constructor() {
    this.editor.closeGuard = (ids) => this.closing(ids);
    inject(QuitGuard).check = () => this.ask(this.allDirty());
    inject(PaneCloseGuard).check = (paneIds) => this.editor.releasePaneEditors(paneIds);
    effect(() => {
      const dirty = this.docs.dirtyPaths();
      const ids = new Set(dirty.map(previewTab));
      if (this.scripts.dirtyPaths().length > 0) ids.add(SCRIPTS_TAB);
      for (const id of this.editor.openIds()) {
        if (changesDir(id) !== null && this.heldIn(id).some((p) => dirty.includes(p))) {
          ids.add(id);
        }
      }
      for (const id of this.editor.openIds()) {
        const paneId = paneEditorPane(id);
        if (paneId === null) continue;
        const state = this.paneEditors.of(paneId);
        const edited = state.files().filter((f) => dirty.includes(f.path));
        if (edited.length === 0) continue;
        ids.add(id);
        // An edit pins its file tab, so the next preview does not replace it.
        untracked(() => edited.forEach((f) => state.pin(f.path)));
      }
      untracked(() => this.editor.unsaved.set(ids));
    });
    const any = computed(() => this.allDirty().length > 0);
    // The backend starts with "nothing unsaved": only changes are sent.
    let told = false;
    effect(() => {
      const unsaved = any();
      if (unsaved === told) return;
      told = unsaved;
      void this.bridge.invoke("set_unsaved", { unsaved }).catch(() => undefined);
    });
    let unlisten: (() => void) | undefined;
    let destroyed = false;
    void this.bridge
      .listen("close-requested", () => void this.quit())
      .then((stop) => (destroyed ? stop() : (unlisten = stop)))
      .catch(() => undefined);
    inject(DestroyRef).onDestroy(() => {
      destroyed = true;
      unlisten?.();
    });
  }

  /** The window or "Quit": the app ends once nothing unsaved is left to decide. */
  private async quit(): Promise<void> {
    if (await this.ask(this.allDirty())) await this.bridge.invoke("app_quit");
    // Cancel: the question is answered, so the backend's 5 s deadline for it starts over.
    else await this.bridge.invoke("set_unsaved", { unsaved: this.allDirty().length > 0 });
  }

  /** The unsaved files of the editors and of the scripts view; a file in both is named once. */
  private allDirty(): string[] {
    return [...new Set([...this.docs.dirtyPaths(), ...this.scripts.dirtyPaths()])];
  }

  /** Shows `path` in the file tabs of the pane editor of `paneId` (see `PaneEditorState.open`). */
  openFile(paneId: string, path: string, pinned: boolean): void {
    const dirty = (file: string) => this.docs.dirtyPaths().includes(file);
    const replaced = this.paneEditors.of(paneId).open(path, pinned, dirty);
    if (replaced !== null) this.letGo([replaced], this.held([]), [paneEditorTab(paneId)]);
  }

  /** Closes file tabs of the pane editor of `paneId`, after asking about unsaved ones. */
  async closeFiles(paneId: string, paths: readonly string[]): Promise<boolean> {
    const closing = { paneId, paths };
    if (!(await this.ask(this.unheldDirty(paths, this.held([], closing))))) return false;
    this.letGo(paths, this.held([], closing), [paneEditorTab(paneId)]);
    this.paneEditors.of(paneId).remove(paths);
    return true;
  }

  /** The tabs `ids` are about to close: buffers without another view go. `null`: close at once. */
  private closing(ids: readonly string[]): Promise<boolean> | null {
    const paths = [...new Set(ids.flatMap((id) => this.pathsOf(id)))];
    const drafts = ids.includes(SCRIPTS_TAB) ? untracked(() => this.scripts.dirtyPaths()) : [];
    const dirty = [...new Set([...this.unheldDirty(paths, this.held(ids)), ...drafts])];
    if (dirty.length === 0) {
      this.letGo(paths, this.held(ids), ids);
      return null;
    }
    return this.ask(dirty).then((proceed) => {
      if (!proceed) return false;
      this.letGo(paths, this.held(ids), ids);
      // Still unsaved after the answer: discarded.
      drafts.forEach((path) => this.scripts.unsaved(path) && this.scripts.discard(path));
      return true;
    });
  }

  /** The files the tab `id` shows. */
  private pathsOf(id: string): string[] {
    const preview = previewPath(id);
    if (preview !== null) return [preview];
    if (changesDir(id) !== null) return this.heldIn(id);
    const paneId = paneEditorPane(id);
    if (paneId === null) return [];
    return this.paneEditors
      .of(paneId)
      .files()
      .map((f) => f.path);
  }

  /** The files held by the Changes tab `id` and, in a task space, by the views of its repositories. */
  private heldIn(id: string): string[] {
    return [...new Set(this.docs.viewsUnder(id).flatMap((view) => this.docs.heldBy(view)))];
  }

  /** The files that keep a view when the tabs `ids` and the file tabs `files` close. */
  private held(
    ids: readonly string[],
    files?: { paneId: string; paths: readonly string[] },
  ): ReadonlySet<string> {
    return untracked(
      () =>
        new Set(
          [...this.editor.openIds()]
            .filter((id) => !ids.includes(id))
            .flatMap((id) => {
              const paths = this.pathsOf(id);
              if (!files || id !== paneEditorTab(files.paneId)) return paths;
              return paths.filter((path) => !files.paths.includes(path));
            }),
        ),
    );
  }

  private unheldDirty(paths: readonly string[], held: ReadonlySet<string>): string[] {
    return paths.filter((path) => !held.has(path) && this.docs.dirtyPaths().includes(path));
  }

  /**
   * The views `views` let go of the files `paths`: a buffer no other view holds goes, a held one
   * loses them as its writer.
   */
  private letGo(
    paths: readonly string[],
    held: ReadonlySet<string>,
    views: readonly string[],
  ): void {
    const all = views.flatMap((view) =>
      changesDir(view) !== null ? this.docs.viewsUnder(view) : [view],
    );
    for (const path of paths) {
      if (!held.has(path)) this.docs.drop(path);
      else for (const view of all) this.docs.release(path, view);
      for (const view of all) this.docs.unhold(view, path);
    }
  }

  /** Brings a view of `path` to the front. */
  private show(path: string): void {
    if (!this.docs.dirtyPaths().includes(path) && this.scripts.unsaved(path)) {
      this.scripts.reveal(path);
      this.editor.openScripts();
      return;
    }
    if (!this.editor.openIds().has(previewTab(path))) {
      for (const id of this.editor.openIds()) {
        if (paneEditorPane(id) === null || !this.pathsOf(id).includes(path)) continue;
        this.paneEditors.of(paneEditorPane(id)!).file.set(path);
        this.editor.activate(id);
        return;
      }
    }
    this.editor.openPreview(path);
  }

  /**
   * Asks about the dirty files `paths`; `true` when the caller may go on. "Save" goes on only when
   * every file was written; else its view is shown. A second question while one is open is refused.
   */
  private async ask(paths: readonly string[]): Promise<boolean> {
    if (paths.length === 0) return true;
    if (this._question()) return false;
    const answer = await new Promise<UnsavedAnswer>((answer) =>
      this._question.set({ paths, answer }),
    );
    this._question.set(null);
    if (answer !== "save") return answer === "discard";
    for (const path of paths) {
      if (!(await this.save(path))) {
        this.show(path);
        return false;
      }
    }
    return true;
  }

  /** Writes what is unsaved of `path` the way its editor does; `false` when something is left. */
  private async save(path: string): Promise<boolean> {
    if (this.docs.dirtyPaths().includes(path)) {
      const result = await this.docs.save(path);
      if (result !== "saved" || this.docs.dirtyPaths().includes(path)) return false;
    }
    if (this.scripts.unsaved(path)) await this.scripts.save(path);
    return !this.scripts.unsaved(path);
  }
}
