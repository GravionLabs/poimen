import {
  ChangeDetectionStrategy,
  Component,
  DestroyRef,
  ElementRef,
  HostListener,
  Input,
  ViewChild,
  computed,
  afterRenderEffect,
  effect,
  inject,
  signal,
  untracked,
} from "@angular/core";
import { HxButton, HxSelectButton, HxMessage } from "@gravionlabs/helix-ui";
import { DiffEditor } from "../changes/diff-editor";
import { EditorDocuments, isDirty } from "../core/editor-documents";
import { ExternalEditor } from "../core/external-editor";
import { TauriBridge } from "../core/tauri";
import { UnsavedChanges } from "../core/unsaved-changes";
import { renderMarkdown } from "../github/markdown";
import { renderDiagrams } from "../github/markdown-diagrams";
import { MAX_TABLE_CELLS, MAX_TABLE_ROWS, parseTable, tableDelimiter } from "./csv";
import { CsvView } from "./csv-view";
import { ImageView } from "./image-view";
import {
  fileName,
  isMarkdown,
  previewNotice,
  type FilePreviewData,
  type PreviewChanged,
} from "./preview-model";
import { SourceView, type SourceEdit } from "./source-view";

type ViewMode = "rendered" | "source";

const count = (value: number) => value.toLocaleString("en-US");

/**
 * A preview tab (`preview:<path>`, #1004) of one file: Markdown rendered through the
 * sanitizing renderer of the GitHub views and CSV or TSV as a table (#1334), both with a toggle to
 * the source, other text as highlighted source, images through `ImageView`. Binary files, text over
 * 1 MiB and images over 20 MiB show a notice. It follows the file: the backend
 * watches it (`preview_watch`) and a `file-preview` event reads it again.
 *
 * "Edit" makes a text editable (#1337, ADR 0024). The buffer lives in `EditorDocuments`; Save
 * (Ctrl/Cmd+S) writes it, and a change on disk while it is dirty asks Reload, Keep mine or Compare.
 */
@Component({
  selector: "app-file-preview",
  imports: [HxButton, HxSelectButton, ImageView, SourceView, HxMessage, CsvView, DiffEditor],
  templateUrl: "./file-preview.html",
  styles: `
    :host {
      flex: 1;
      display: flex;
      flex-direction: column;
      min-height: 0;
      min-width: 0;
      background: var(--h-content-background);
    }
    header {
      display: flex;
      align-items: center;
      gap: var(--h-space-2);
      padding: var(--h-space-1) var(--h-space-2);
      border-bottom: 1px solid var(--h-content-border-color);
      font-size: var(--h-font-size-xs);
    }
    .file {
      min-width: 0;
      display: flex;
      gap: var(--h-space-2);
      white-space: nowrap;
    }
    .name {
      flex: none;
      font-weight: 600;
    }
    .dir {
      min-width: 0;
      overflow: hidden;
      text-overflow: ellipsis;
      color: var(--h-text-muted-color);
    }
    .spacer {
      flex: 1;
    }
    .limit {
      color: var(--h-text-muted-color);
    }
    .body {
      flex: 1;
      min-height: 0;
      display: flex;
      flex-direction: column;
    }
    .body :is(app-csv-view, app-source-view, app-image-view, app-diff-editor) {
      flex: 1;
    }
    .conflict {
      display: flex;
      flex-wrap: wrap;
      align-items: center;
      gap: var(--h-space-2);
      padding: var(--h-space-1) var(--h-space-2);
      border-bottom: 1px solid var(--h-content-border-color);
      font-size: var(--h-font-size-xs);
    }
    .save-error {
      margin: var(--h-space-1) var(--h-space-2);
    }
    .markdown {
      flex: 1;
      overflow: auto;
      padding: var(--h-space-3) var(--h-space-5);
      overflow-wrap: anywhere;
      font-size: var(--h-font-size-sm);
      line-height: 1.5;
    }
    .markdown :is(img) {
      max-width: 100%;
    }
    .markdown :is(pre) {
      overflow: auto;
      padding: var(--h-space-2);
      background: var(--term-bg);
      color: var(--term-fg);
    }
    .markdown :is(table) {
      border-collapse: collapse;
    }
    .markdown :is(th, td) {
      border: 1px solid var(--h-content-border-color);
      padding: calc(var(--h-space-1) * 0.5) var(--h-space-2);
    }
    .markdown ::ng-deep .mermaid-diagram {
      overflow: auto;
    }
    .markdown ::ng-deep .mermaid-error {
      color: var(--h-text-muted-color);
      white-space: pre-wrap;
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
export class FilePreview {
  private readonly bridge = inject(TauriBridge);
  private readonly editor = inject(ExternalEditor);
  private readonly documents = inject(EditorDocuments);

  protected readonly filePath = signal("");
  /** The absolute path of the file. A decorator input: the specs run without the compiler transform. */
  @Input({ required: true }) set path(value: string) {
    this.filePath.set(value);
  }

  protected readonly data = signal<FilePreviewData | null>(null);
  protected readonly error = signal<string | null>(null);
  protected readonly view = signal<ViewMode>("rendered");
  protected readonly viewOptions = computed(() => [
    { label: tableDelimiter(this.filePath()) ? "Table" : "Rendered", value: "rendered" },
    { label: "Source", value: "source" },
  ]);

  /** The buffer of the file; there is one once it was read as text. */
  protected readonly doc = computed(() => this.documents.document(this.filePath()));
  protected readonly dirty = computed(() => {
    const doc = this.doc();
    return !!doc && isDirty(doc);
  });
  /** The shown text: the buffer. A dirty one stays whatever happened to the file. */
  protected readonly text = computed(() => {
    const doc = this.doc();
    return doc && (this.data()?.state === "text" || this.dirty()) ? doc.text : null;
  });
  /** Why there is nothing to show but a message. */
  protected readonly problem = computed(() => (this.dirty() ? null : this.error()));
  protected readonly editing = computed(() => this.text() !== null && !!this.doc()?.editing);
  /** The disk version against the buffer, while "Compare" is open. */
  private readonly compare = signal(false);
  protected readonly comparison = computed(() => {
    const doc = this.doc();
    const disk = doc?.conflict?.text;
    return this.compare() && doc && typeof disk === "string" ? { disk, buffer: doc.text } : null;
  });
  protected readonly conflictText = computed(() => {
    switch (this.doc()?.conflict?.kind) {
      case "changed":
        return "The file changed on disk. Your changes are not saved.";
      case "deleted":
        return "The file was deleted. Your changes are not saved.";
      case "unreadable":
        return `${this.doc()?.conflict?.reason} Your changes are not saved.`;
      default:
        return null;
    }
  });

  protected readonly name = computed(() => fileName(this.filePath()));
  protected readonly dir = computed(() => this.filePath().slice(0, -this.name().length));
  protected readonly notice = computed(() => {
    const data = this.data();
    return data && !this.dirty() ? previewNotice(data) : null;
  });
  protected readonly imageData = computed(() => {
    const data = this.data();
    return data?.state === "image" ? data : null;
  });
  /** The parsed CSV or TSV text, `null` for any other file and for an empty one. */
  private readonly parsed = computed(() => {
    const text = this.text();
    const delimiter = tableDelimiter(this.filePath());
    return text !== null && delimiter ? parseTable(text, delimiter) : null;
  });
  /** Why there is no table although the file has records: the source only, said in the header. */
  protected readonly limit = computed(() => {
    const parsed = this.parsed();
    if (parsed === "too_many_rows") return `Over ${count(MAX_TABLE_ROWS)} rows: source only`;
    if (parsed === "too_many_cells") return `Over ${count(MAX_TABLE_CELLS)} cells: source only`;
    return null;
  });
  /** Markdown text or a table: the toggle is offered. */
  protected readonly canToggle = computed(() => {
    if (this.text() === null) return false;
    const parsed = this.parsed();
    return isMarkdown(this.filePath()) || (parsed !== null && typeof parsed !== "string");
  });
  protected readonly rendered = computed(() => this.canToggle() && this.view() === "rendered");
  /** The table, while it is shown. */
  protected readonly table = computed(() => {
    const parsed = this.parsed();
    return this.rendered() && typeof parsed !== "string" ? parsed : null;
  });
  protected readonly html = computed(() => {
    const text = this.text();
    return text !== null && this.rendered() && !this.table() ? renderMarkdown(text) : "";
  });

  /** The rendered Markdown, while it is shown. */
  private readonly markdown = signal<HTMLElement | null>(null);
  @ViewChild("markdown") set markdownRef(ref: ElementRef<HTMLElement> | undefined) {
    this.markdown.set(ref?.nativeElement ?? null);
  }

  constructor() {
    // Closing the tab or the app asks about this file's changes.
    inject(UnsavedChanges);
    let unlisten: (() => void) | undefined;
    let destroyed = false;
    void this.bridge
      .listen<PreviewChanged>("file-preview", (event) => {
        if (event.path === this.filePath()) void this.read();
      })
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    effect((onCleanup) => {
      const path = this.filePath();
      if (!path) return;
      untracked(() => {
        this.data.set(null);
        this.error.set(null);
        this.compare.set(false);
        // A file in editing comes back in its source.
        if (this.documents.document(path)?.editing) this.view.set("source");
        void this.bridge.invoke("preview_watch", { path });
        void this.read();
      });
      onCleanup(() => void this.bridge.invoke("preview_unwatch", { path }));
    });
    // Runs when the new text is in the page.
    afterRenderEffect(() => {
      this.html();
      if (this.markdown()) this.drawDiagrams();
    });
    // A theme or color scheme change sets attributes of `<html>`: the diagrams follow it.
    const colors = new MutationObserver(() => this.drawDiagrams());
    colors.observe(document.documentElement, { attributes: true });
    inject(DestroyRef).onDestroy(() => {
      colors.disconnect();
      destroyed = true;
      unlisten?.();
    });
  }

  private drawDiagrams(): void {
    const rendered = untracked(this.markdown);
    if (rendered) void renderDiagrams(rendered);
  }

  private async read(): Promise<void> {
    const path = this.filePath();
    try {
      const data = await this.documents.read(path);
      if (!data || path !== this.filePath()) return;
      this.data.set(data);
      this.error.set(null);
    } catch (e) {
      if (path !== this.filePath()) return;
      this.data.set(null);
      this.error.set(e instanceof Error ? e.message : String(e));
    }
  }

  /** "Edit" shows the source: that is where the text is edited. */
  protected toggleEdit(): void {
    const editing = !this.editing() || this.rendered();
    if (editing) this.view.set("source");
    this.documents.setEditing(this.filePath(), editing);
  }

  protected edit(change: SourceEdit): void {
    this.documents.edit(this.filePath(), change.text, change.history);
  }

  /** Read once per view: the view keeps its own state afterwards. */
  protected history(): unknown {
    return this.documents.history(this.filePath());
  }

  protected save(): void {
    void this.documents.save(this.filePath()).then((result) => {
      // A save that created the file again is not reported by the watch.
      if (result === "saved" && this.data()?.state !== "text") void this.read();
    });
  }

  protected reload(): void {
    this.compare.set(false);
    this.documents.reload(this.filePath());
    // What the file is now decides what is shown.
    void this.read();
  }

  protected keepMine(): void {
    this.compare.set(false);
    this.documents.keepMine(this.filePath());
  }

  protected toggleCompare(): void {
    this.compare.update((open) => !open);
  }

  @HostListener("keydown", ["$event"])
  protected onKey(event: KeyboardEvent): void {
    if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
    if (event.key.toLowerCase() !== "s" || !this.doc()) return;
    event.preventDefault();
    this.save();
  }

  protected openInEditor(): void {
    void this.editor.open(this.filePath());
  }

  /** Links in the rendered text open in the browser, never inside the app. */
  @HostListener("click", ["$event"])
  protected onLink(event: MouseEvent): void {
    const link = (event.target as HTMLElement).closest<HTMLAnchorElement>(".markdown a");
    if (!link) return;
    event.preventDefault();
    const href = link.getAttribute("href") ?? "";
    if (/^https?:/i.test(href)) void this.bridge.openUrl(href);
  }
}
