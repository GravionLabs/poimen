import { DestroyRef, Injectable, computed, effect, inject, signal, untracked } from "@angular/core";
import { EditorDocuments } from "./editor-documents";
import { EditorTabs, previewPath, previewTab } from "./editor-tabs";
import { QuitGuard } from "./quit-guard";
import { TauriBridge } from "./tauri";

export type UnsavedAnswer = "save" | "discard" | "cancel";

/** The open question: what happens to these dirty files. */
export interface UnsavedQuestion {
  paths: readonly string[];
  answer(answer: UnsavedAnswer): void;
}

/**
 * Nothing unsaved is lost without a choice (#1337): closing a dirty tab or the app asks Save,
 * Discard or Cancel (`UnsavedDialog`). Also marks the dirty tabs and tells the backend, which
 * holds a close of the window or "Quit" back while files are unsaved (`quit.rs`).
 */
@Injectable({ providedIn: "root" })
export class UnsavedChanges {
  private readonly docs = inject(EditorDocuments);
  private readonly editor = inject(EditorTabs);
  private readonly bridge = inject(TauriBridge);
  private readonly _question = signal<UnsavedQuestion | null>(null);
  readonly question = this._question.asReadonly();

  constructor() {
    this.editor.closeGuard = (ids) => this.closing(ids);
    inject(QuitGuard).check = () => this.ask(this.docs.dirtyPaths());
    effect(() => {
      const ids = new Set(this.docs.dirtyPaths().map(previewTab));
      untracked(() => this.editor.unsaved.set(ids));
    });
    const any = computed(() => this.docs.dirtyPaths().length > 0);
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
    if (await this.ask(this.docs.dirtyPaths())) await this.bridge.invoke("app_quit");
  }

  /** The tabs `ids` are about to close: their buffers go with them. `null`: close at once. */
  private closing(ids: readonly string[]): Promise<boolean> | null {
    const paths = ids.map(previewPath).filter((path): path is string => path !== null);
    const drop = () => paths.forEach((path) => this.docs.drop(path));
    const dirty = paths.filter((path) => this.docs.dirtyPaths().includes(path));
    if (dirty.length === 0) {
      drop();
      return null;
    }
    return this.ask(dirty).then((proceed) => {
      if (proceed) drop();
      return proceed;
    });
  }

  /**
   * Asks about the dirty files `paths`; `true` when the caller may go on. "Save" goes on only when
   * every file was written; else its tab is shown. A second question while one is open is refused.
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
      const result = await this.docs.save(path);
      if (result !== "saved" || this.docs.dirtyPaths().includes(path)) {
        this.editor.openPreview(path);
        return false;
      }
    }
    return true;
  }
}
