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
import { HxMessage } from "@gravionlabs/helix-ui";
import { TauriBridge } from "../core/tauri";
import { ImageView } from "../file-preview/image-view";
import { fileName, previewNotice, type FilePreviewData } from "../file-preview/preview-model";
import { SourceView } from "../file-preview/source-view";
import { relativeDir, watchDir, type FsChanged } from "../file-tree/file-watch";
import type { FilePosition } from "./pane-editor-state";

/**
 * One file of a pane editor, read only: its source in the CodeMirror view of the preview, an image,
 * or the preview's notice for a binary or too large file. It follows the file through the watch of
 * its folder: `preview_watch` has one user per path, the preview tab.
 */
@Component({
  selector: "app-pane-editor-file",
  imports: [HxMessage, ImageView, SourceView],
  templateUrl: "./file-view.html",
  styles: `
    :host {
      display: flex;
      flex-direction: column;
      min-height: 0;
      min-width: 0;
    }
    .name {
      padding: var(--h-space-1) var(--h-space-2);
      border-bottom: 1px solid var(--h-content-border-color);
      font-size: var(--h-font-size-xs);
      font-weight: 600;
      overflow: hidden;
      text-overflow: ellipsis;
      white-space: nowrap;
    }
    :is(app-source-view, app-image-view) {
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

  private readonly wanted = signal<FilePosition | null>(null);
  /** Where to scroll to, once the file it names is shown. */
  @Input() set position(value: FilePosition | null) {
    this.wanted.set(value);
  }
  /** The view scrolled to `position`. */
  @Output() readonly positioned = new EventEmitter<void>();

  protected readonly data = signal<FilePreviewData | null>(null);
  /** The file `data` is of: until it is read, the view may still hold the one before. */
  private readonly loaded = signal<string | null>(null);
  protected readonly target = computed(() => {
    const wanted = this.wanted();
    return wanted && wanted.path === this.loaded() ? wanted : null;
  });
  protected readonly error = signal<string | null>(null);
  protected readonly name = computed(() => fileName(this.filePath()));
  protected readonly notice = computed(() => {
    const data = this.data();
    return data ? previewNotice(data) : null;
  });
  protected readonly text = computed(() => {
    const data = this.data();
    return data?.state === "text" ? data.text : null;
  });
  protected readonly image = computed(() => {
    const data = this.data();
    return data?.state === "image" ? data : null;
  });
  private sequence = 0;

  constructor() {
    let watched: FsChanged | null = null;
    let unlisten: (() => void) | undefined;
    let destroyed = false;
    void this.bridge
      .listen<FsChanged>("fs-changed", (event) => {
        if (event.root === watched?.root && event.dir === watched.dir) void this.read();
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
        this.loaded.set(null);
        this.data.set(null);
        this.error.set(null);
        void this.read();
      });
      onCleanup(watch.stop);
    });
    inject(DestroyRef).onDestroy(() => {
      destroyed = true;
      unlisten?.();
    });
  }

  private async read(): Promise<void> {
    const path = this.filePath();
    const turn = ++this.sequence;
    try {
      const data = await this.bridge.invoke<FilePreviewData>("preview_read", { path });
      if (turn !== this.sequence) return;
      this.data.set(data);
      this.loaded.set(path);
      this.error.set(null);
    } catch (e) {
      if (turn !== this.sequence) return;
      this.data.set(null);
      this.error.set(e instanceof Error ? e.message : String(e));
    }
  }
}
