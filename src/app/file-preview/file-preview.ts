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
import {
  HxButton,
  HxMessage,
  HxSelectButton,
  HxSelectButtonOption,
  HxTooltip,
} from "@gravionlabs/helix-ui";
import { CommentsPanel } from "../changes/comments-panel";
import { DiffEditor } from "../changes/diff-editor";
import { LineComments, type NewComment } from "../changes/line-comments";
import { EditorDocuments } from "../core/editor-documents";
import { EditorTabs, previewTab } from "../core/editor-tabs";
import { ExternalEditor, joinPath } from "../core/external-editor";
import { SpacesStore } from "../core/spaces-store";
import { TauriBridge } from "../core/tauri";
import { UnsavedChanges } from "../core/unsaved-changes";
import { Icon, type IconName } from "../ui/icon/icon";
import { renderMarkdown } from "../github/markdown";
import { renderDiagrams } from "../github/markdown-diagrams";
import { MAX_TABLE_CELLS, MAX_TABLE_ROWS, parseTable, tableDelimiter } from "./csv";
import { ConflictBar } from "./conflict-bar";
import { CsvView } from "./csv-view";
import { DocumentSession } from "./document-session";
import { WriterBar } from "./writer-bar";
import { ImageView } from "./image-view";
import { fileName, isMarkdown, type PreviewChanged } from "./preview-model";
import { SourceView } from "./source-view";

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
  imports: [
    HxButton,
    HxSelectButton,
    HxSelectButtonOption,
    HxTooltip,
    Icon,
    ImageView,
    SourceView,
    WriterBar,
    HxMessage,
    CsvView,
    DiffEditor,
    ConflictBar,
    CommentsPanel,
  ],
  providers: [LineComments],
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
    /* Icon-only options as wide as the small icon buttons beside them (#1955). */
    .view {
      --h-togglebutton-content-sm-padding: var(--h-space-1);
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
  private readonly store = inject(SpacesStore);
  private readonly tabs = inject(EditorTabs);
  protected readonly lineComments = inject(LineComments);

  protected readonly filePath = signal("");
  /** The absolute path of the file. A decorator input: the specs run without the compiler transform. */
  @Input({ required: true }) set path(value: string) {
    this.filePath.set(value);
  }

  protected readonly view = signal<ViewMode>("rendered");
  /** The view switch: icon-only options, the label is the accessible name and the tooltip (#1955). */
  protected readonly viewOptions = computed(
    (): { label: string; value: ViewMode; icon: IconName }[] =>
      tableDelimiter(this.filePath())
        ? [
            { label: "Table", value: "rendered", icon: "table" },
            { label: "Source", value: "source", icon: "code" },
          ]
        : [
            { label: "Rendered", value: "rendered", icon: "eye" },
            { label: "Source", value: "source", icon: "code" },
          ],
  );
  protected iconOf(option: unknown): IconName {
    return (option as { icon: IconName }).icon;
  }

  /** The space directory (or repository of a task) the file lies in; `null` outside every one. */
  protected readonly worktree = computed(() => {
    const path = this.filePath();
    let best: string | null = null;
    for (const space of this.store.snapshot().spaces) {
      for (const dir of [space.cwd, ...(space.repos ?? []).map((r) => r.path)]) {
        const base = dir?.replace(/\/+$/, "");
        if (base && path.startsWith(`${base}/`) && base.length > (best?.length ?? 0)) best = base;
      }
    }
    return best;
  });
  /** The path below the worktree, as the comments of the Changes tab name files. */
  protected readonly relative = computed(() => {
    const dir = this.worktree();
    return dir ? this.filePath().slice(dir.length + 1) : "";
  });
  protected readonly fileComments = computed(() =>
    this.lineComments
      .pending()
      .filter((c) => c.path === this.relative())
      .map((c) => ({ ...c, path: this.filePath() })),
  );

  private readonly viewId = computed(() => previewTab(this.filePath()));
  protected readonly session = new DocumentSession(this.documents, this.filePath, this.viewId);

  protected readonly name = computed(() => fileName(this.filePath()));
  protected readonly dir = computed(() => this.filePath().slice(0, -this.name().length));
  /** The parsed CSV or TSV text, `null` for any other file and for an empty one. */
  private readonly parsed = computed(() => {
    const text = this.session.text();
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
    if (this.session.text() === null) return false;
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
    const text = this.session.text();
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
    effect(() => this.lineComments.follow(this.worktree() ?? ""));
    let unlisten: (() => void) | undefined;
    let destroyed = false;
    void this.bridge
      .listen<PreviewChanged>("file-preview", (event) => {
        if (event.path === this.filePath()) void this.session.read();
      })
      .then((stop) => (destroyed ? stop() : (unlisten = stop)));
    effect((onCleanup) => {
      const path = this.filePath();
      if (!path) return;
      untracked(() => {
        this.session.reset();
        // A file in editing comes back in its source.
        if (this.documents.document(path)?.writer === previewTab(path)) this.view.set("source");
        void this.bridge.invoke("preview_watch", { path });
        void this.session.read();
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

  /** "Edit" shows the source: that is where the text is edited. */
  protected toggleEdit(): void {
    const editing = !this.session.editing() || this.rendered();
    if (editing) this.takeOver();
    else this.session.release();
  }

  protected takeOver(): void {
    this.view.set("source");
    this.session.claim();
  }

  @HostListener("keydown", ["$event"])
  protected onKey(event: KeyboardEvent): void {
    if (!(event.ctrlKey || event.metaKey) || event.altKey || event.shiftKey) return;
    if (event.key.toLowerCase() !== "s" || !this.session.doc()) return;
    event.preventDefault();
    this.session.save();
  }

  /** A comment of the source view: its path is the file's, the worktree names it relative. */
  protected relativeComment(comment: NewComment): NewComment {
    return { ...comment, path: this.relative() };
  }

  protected openComment(path: string): void {
    const dir = this.worktree();
    if (dir) this.tabs.openPreview(joinPath(dir, path));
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
