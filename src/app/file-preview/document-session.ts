import { computed, signal, type Signal } from "@angular/core";
import { isDirty, type EditorDocuments } from "../core/editor-documents";
import { previewNotice, type FilePreviewData } from "./preview-model";
import type { SourceEdit } from "./source-view";

interface Read {
  path: string;
  data: FilePreviewData | null;
  error: string | null;
}

/**
 * What one view of a file shows and does with it (#1337, #1406): the read of the path, the shared
 * buffer of `EditorDocuments` on top of it, and the conflict actions. The preview tab and the pane
 * editor each have one; they differ in how they follow the file.
 */
export class DocumentSession {
  private readonly last = signal<Read | null>(null);
  private readonly current = computed(() => {
    const read = this.last();
    return read?.path === this.path() ? read : null;
  });
  private readonly compare = signal(false);

  readonly data = computed(() => this.current()?.data ?? null);
  /** The buffer of the file; there is one once it was read as text. */
  readonly doc = computed(() => this.documents.document(this.path()));
  readonly dirty = computed(() => {
    const doc = this.doc();
    return !!doc && isDirty(doc);
  });
  /** The shown text: the buffer. A dirty one stays whatever happened to the file. */
  readonly text = computed(() => {
    const doc = this.doc();
    return doc && (this.data()?.state === "text" || this.dirty()) ? doc.text : null;
  });
  /** Why there is nothing to show but a message. */
  readonly problem = computed(() => (this.dirty() ? null : (this.current()?.error ?? null)));
  readonly notice = computed(() => {
    const data = this.data();
    return data && !this.dirty() ? previewNotice(data) : null;
  });
  readonly imageData = computed(() => {
    const data = this.data();
    return data?.state === "image" ? data : null;
  });
  readonly editing = computed(() => this.text() !== null && !!this.doc()?.editing);
  /** The disk version against the buffer, while "Compare" is open. */
  readonly comparison = computed(() => {
    const doc = this.doc();
    const disk = doc?.conflict?.text;
    return this.compare() && doc && typeof disk === "string" ? { disk, buffer: doc.text } : null;
  });

  constructor(
    private readonly documents: EditorDocuments,
    private readonly path: Signal<string>,
  ) {}

  /** Another file shows: nothing of the last view of the old one stays. */
  reset(): void {
    this.last.set(null);
    this.compare.set(false);
  }

  async read(): Promise<void> {
    const path = this.path();
    try {
      const data = await this.documents.read(path);
      if (data && path === this.path()) this.last.set({ path, data, error: null });
    } catch (e) {
      if (path !== this.path()) return;
      this.last.set({ path, data: null, error: e instanceof Error ? e.message : String(e) });
    }
  }

  edit(change: SourceEdit): void {
    this.documents.edit(this.path(), change.text, change.history);
  }

  /** Read once per view: the view keeps its own state afterwards. */
  history(): unknown {
    return this.documents.history(this.path());
  }

  save(): void {
    void this.documents.save(this.path()).then((result) => {
      // A save that created the file again is not reported by every watch.
      if (result === "saved" && this.data()?.state !== "text") void this.read();
    });
  }

  reload(): void {
    this.compare.set(false);
    this.documents.reload(this.path());
    // What the file is now decides what is shown.
    void this.read();
  }

  keepMine(): void {
    this.compare.set(false);
    this.documents.keepMine(this.path());
  }

  toggleCompare(): void {
    this.compare.update((open) => !open);
  }
}
