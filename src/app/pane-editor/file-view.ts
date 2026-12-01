import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  EventEmitter,
  Input,
  Output,
  computed,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxButton, HxMessage } from "@gravionlabs/helix-ui";
import { DiffEditor } from "../changes/diff-editor";
import { EditorDocuments } from "../core/editor-documents";
import { paneEditorTab } from "../core/editor-tabs";
import { TauriBridge } from "../core/tauri";
import { ConflictBar } from "../file-preview/conflict-bar";
import { DocumentSession } from "../file-preview/document-session";
import { ImageView } from "../file-preview/image-view";
import { fileName } from "../file-preview/preview-model";
import { SourceView } from "../file-preview/source-view";
import { WriterBar } from "../file-preview/writer-bar";
import { relativeDir, watchDir, type FsChanged } from "../file-tree/file-watch";
import type { FilePosition } from "./pane-editor-state";

/**
 * One file of a pane editor: its source in the CodeMirror view of the preview, editable after "Edit"
 * as there (the buffer lives in `EditorDocuments`, #1406), an image, or the preview's notice for a
 * binary or too large file. It follows the file through the watch of
 * its folder: `preview_watch` has one user per path, the preview tab.
 */
@Component({
  selector: "app-pane-editor-file",
  imports: [ConflictBar, DiffEditor, HxButton, HxMessage, ImageView, SourceView, WriterBar],
  templateUrl: "./file-view.html",
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      min-height: 0;
      min-width: 0;
    }
    header {
      display: flex;
      align-items: center;
      gap: var(--h-space-2);
      padding: var(--h-space-1) var(--h-space-2);
      border-bottom: 1px solid var(--h-content-border-color);
      font-size: var(--h-font-size-xs);
    }
    .name {
      flex: 1;
      min-width: 0;
      font-weight: 600;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    :is(app-source-view, app-image-view, app-diff-editor) {
      flex: 1;
    }
    .note {
      margin: auto;
      max-width: 420px;
      text-align: center;
      color: var(--h-text-muted-color);
    }
  `,
  changeDetection: ChangeDetectionStrategy.OnPush,
})
export class PaneEditorFile {
  private readonly bridge = inject(TauriBridge);

  // Decorator inputs: the specs run without Angular's compiler transform.
  protected readonly filePath = signal("");
  private readonly rootDir = signal("");
  /** The absolute path of the file, below `root`. */
  @Input({ required: true }) set path(value: string) {
    this.filePath.set(value);
  }
  @Input({ required: true }) set root(value: string) {
    this.rootDir.set(value);
  }

  private readonly documents = inject(EditorDocuments);
  private readonly pane = signal("");
  /** The pane of the editor that shows the file. */
  @Input({ required: true }) set paneId(value: string) {
    this.pane.set(value);
  }
  private readonly viewId = computed(() => paneEditorTab(this.pane()));
  protected readonly session = new DocumentSession(this.documents, this.filePath, this.viewId);

  private readonly wanted = signal<FilePosition | null>(null);
  /** Where to scroll to, once the file it names is shown. */
  @Input() set position(value: FilePosition | null) {
    this.wanted.set(value);
  }
  /** The view scrolled to `position`. */
  @Output() readonly positioned = new EventEmitter<void>();
  protected readonly top = signal<number | null>(null);
  /** Where the view scrolls to once its text is shown: the position stored for the file (#1407). */
  @Input() set scroll(value: number | null) {
    this.top.set(value);
  }
  /** The scroll position (px) of the view, as the user leaves it. */
  @Output() readonly scrolled = new EventEmitter<number>();

  protected readonly target = computed(() => {
    const wanted = this.wanted();
    // Until the file is read, the view may not hold its text yet.
    return wanted && wanted.path === this.filePath() && this.session.data() ? wanted : null;
  });
  protected readonly name = computed(() => fileName(this.filePath()));

  constructor() {
    let watched: FsChanged | null = null;
    let unlisten: (() => void) | undefined;
    let destroyed = false;
    void this.bridge
      .listen<FsChanged>("fs-changed", (event) => {
        if (event.root === watched?.root && event.dir === watched.dir) void this.session.read();
      })
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    effect((onCleanup) => {
      const path = this.filePath();
      const root = this.rootDir();
      if (!path || !root) return;
      const dir = relativeDir(root, path.slice(0, path.lastIndexOf("/")) || "/");
      watched = { root, dir };
      const watch = watchDir(this.bridge, root, dir);
      untracked(() => {
        this.session.reset();
        void this.session.read();
      });
      onCleanup(watch.stop);
    });
    inject(DestroyRef).onDestroy(() => {
      destroyed = true;
      unlisten?.();
    });
  }

  protected toggleEdit(): void {
    if (this.session.editing()) this.session.release();
    else this.session.claim();
  }
}
