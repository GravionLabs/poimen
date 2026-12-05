import { Injectable, computed, inject, signal } from "@angular/core";
import { previewNotice, type FilePreviewData } from "../file-preview/preview-model";
import { TauriBridge } from "./tauri";

/** The version of a file on disk that a dirty buffer does not rest on (ADR 0024). */
export interface DiskVersion {
  kind: "changed" | "deleted" | "unreadable";
  /** The disk text; `null` when there is none to show. */
  text: string | null;
  hash: string | null;
  /** Why there is no text. */
  reason: string | null;
}

/** The buffer of one file. */
export interface EditorDocument {
  /** The text of the buffer, with `\n` line endings (the backend restores those of the file). */
  readonly text: string;
  /** The text of the version the buffer rests on; `null` when that is no file. */
  readonly saved: string | null;
  /** The hash of that version, sent with a save. */
  readonly hash: string | null;
  /** A change on disk that waits for the user's choice. */
  readonly conflict: DiskVersion | null;
  /** The id of the one view that may edit the buffer (#1405); `null`: none. */
  readonly writer: string | null;
  readonly saving: boolean;
  /** Why the last save failed. */
  readonly error: string | null;
}

export type SaveResult = "saved" | "conflict" | "failed";

/** What `preview_write` (`src-tauri/src/file_write.rs`) answers. */
type Written = { state: "saved"; hash: string } | { state: "conflict" };

/** The message of `preview_read` for a missing file. */
export const MISSING = "The file does not exist";

export function isDirty(doc: EditorDocument): boolean {
  return doc.text !== doc.saved;
}

const normalize = (text: string) => text.replace(/\r\n?/g, "\n");
const message = (error: unknown) => (error instanceof Error ? error.message : String(error));

/**
 * The buffers of the files open for viewing and editing, one per path and shared by all views of it
 * (ADR 0024): text, the version it rests on, dirty state, undo history and conflicts. A buffer
 * lives until `drop`; nothing is stored on disk.
 */
@Injectable({ providedIn: "root" })
export class EditorDocuments {
  private readonly bridge = inject(TauriBridge);
  private readonly docs = signal<ReadonlyMap<string, EditorDocument>>(new Map());
  /** The editor state with the undo history by path; only the view knows what it is. */
  private readonly histories = new Map<string, unknown>();
  /** The latest read per path: an older answer is dropped. */
  private readonly reads = new Map<string, number>();
  /** Finished saves per path: a read that crossed one is repeated. */
  private readonly writes = new Map<string, number>();
  /** The running save per path and the text it writes. */
  private readonly pending = new Map<string, { text: string; done: Promise<SaveResult> }>();

  /** The files each view (a tab id) shows without owning them, e.g. the diff of the Changes tab. */
  private readonly holds = signal<ReadonlyMap<string, readonly string[]>>(new Map());

  readonly dirtyPaths = computed(
    () => [...this.docs()].filter(([, doc]) => isDirty(doc)).map(([path]) => path),
    { equal: (a, b) => a.length === b.length && a.every((path, i) => path === b[i]) },
  );

  document(path: string): EditorDocument | undefined {
    return this.docs().get(path);
  }

  /**
   * Reads `path` from disk and brings its buffer up to date. `null` when a newer read replaced
   * this one; rejects when the file cannot be read.
   */
  async read(path: string): Promise<FilePreviewData | null> {
    const run = (this.reads.get(path) ?? 0) + 1;
    this.reads.set(path, run);
    for (;;) {
      const writes = this.writes.get(path) ?? 0;
      let data: FilePreviewData | undefined;
      let failure: { error: unknown } | undefined;
      try {
        data = await this.bridge.invoke<FilePreviewData>("preview_read", { path });
      } catch (error) {
        failure = { error };
      }
      if (this.reads.get(path) !== run) return null;
      if ((this.writes.get(path) ?? 0) !== writes) continue;
      if (failure || !data) {
        const reason = message(failure?.error ?? "The file could not be read");
        this.gone(path, reason.includes(MISSING) ? "deleted" : "unreadable", reason);
        throw failure?.error ?? new Error(reason);
      }
      if (data.state === "text") this.loaded(path, normalize(data.text), data.hash);
      else this.gone(path, "unreadable", previewNotice(data) ?? "The file is no longer text");
      return data;
    }
  }

  /** The disk holds `text`. A clean buffer takes it; a dirty one asks. */
  private loaded(path: string, text: string, hash: string): void {
    const doc = this.document(path);
    if (!doc) {
      this.put(path, {
        text,
        saved: text,
        hash,
        conflict: null,
        writer: null,
        saving: false,
        error: null,
      });
    } else if (hash === doc.hash) {
      this.patch(path, { conflict: null });
    } else if (this.pending.get(path)?.text !== text) {
      if (!isDirty(doc) || doc.text === text) {
        this.patch(path, { text, saved: text, hash, conflict: null, error: null });
      } else {
        this.patch(path, { conflict: { kind: "changed", text, hash, reason: null } });
      }
    }
  }

  /** There is no text on disk. A dirty buffer stays and asks; a clean one stays as it is. */
  private gone(path: string, kind: "deleted" | "unreadable", reason: string): void {
    const doc = this.document(path);
    if (!doc || !isDirty(doc)) return;
    // The user already chose to keep the buffer over the missing file.
    if (kind === "deleted" && doc.hash === null) return;
    this.patch(path, { conflict: { kind, text: null, hash: null, reason } });
  }

  /** The view `view` shows `path`: its tab guards the buffer when it closes. */
  hold(view: string, path: string): void {
    const held = this.holds().get(view) ?? [];
    if (held.includes(path)) return;
    this.holds.update((all) => new Map(all).set(view, [...held, path]));
  }

  unhold(view: string, path: string): void {
    const held = this.holds().get(view);
    if (!held?.includes(path)) return;
    this.holds.update((all) => {
      const next = new Map(all);
      const rest = held.filter((p) => p !== path);
      if (rest.length) next.set(view, rest);
      else next.delete(view);
      return next;
    });
  }

  /**
   * `view` and the views of the repositories below it: the Changes tab of a task space (#1329) shows
   * one view per repository, each holding its files under its own directory's id.
   */
  viewsUnder(view: string): string[] {
    return [...this.holds().keys()].filter((id) => id === view || id.startsWith(`${view}/`));
  }

  heldBy(view: string): readonly string[] {
    return this.holds().get(view) ?? [];
  }

  /** The user changed the text; `history` is the editor state that holds the undo history. */
  edit(path: string, text: string, history: unknown): void {
    const doc = this.document(path);
    if (!doc) return;
    this.histories.set(path, history);
    if (doc.text !== text) this.patch(path, { text });
  }

  history(path: string): unknown {
    return this.histories.get(path);
  }

  /** The view `view` becomes the one writer of the buffer, also in place of another. */
  claim(path: string, view: string): void {
    this.patch(path, { writer: view });
  }

  /** The view `view` stops writing; another writer stays. */
  release(path: string, view: string): void {
    if (this.document(path)?.writer === view) this.patch(path, { writer: null });
  }

  /** The buffer takes the disk version; the view makes that an edit of its undo history. */
  reload(path: string): void {
    const conflict = this.document(path)?.conflict;
    if (!conflict) return;
    if (conflict.kind === "unreadable") {
      this.drop(path);
      return;
    }
    const text = conflict.text ?? "";
    this.patch(path, { text, saved: text, hash: conflict.hash, conflict: null, error: null });
  }

  /** The buffer stays and now rests on the disk version: the next save replaces it. */
  keepMine(path: string): void {
    const conflict = this.document(path)?.conflict;
    if (!conflict) return;
    this.patch(path, { saved: conflict.text, hash: conflict.hash, conflict: null, error: null });
  }

  /** Writes the buffer. Never writes while a conflict waits for the user's choice. */
  async save(path: string): Promise<SaveResult> {
    for (let running = this.pending.get(path); running; running = this.pending.get(path)) {
      await running.done;
    }
    const doc = this.document(path);
    if (!doc || !isDirty(doc)) return "saved";
    if (doc.conflict) return "conflict";
    const done = this.write(path, doc.text, doc.hash);
    this.pending.set(path, { text: doc.text, done });
    return done;
  }

  private async write(
    path: string,
    text: string,
    expectedHash: string | null,
  ): Promise<SaveResult> {
    this.patch(path, { saving: true, error: null });
    let written: Written;
    try {
      written = await this.bridge.invoke<Written>("preview_write", { path, text, expectedHash });
    } catch (error) {
      this.pending.delete(path);
      this.patch(path, { saving: false, error: message(error) });
      return "failed";
    }
    this.pending.delete(path);
    if (written.state === "saved") {
      this.writes.set(path, (this.writes.get(path) ?? 0) + 1);
      this.patch(path, { saving: false, saved: text, hash: written.hash, conflict: null });
      return "saved";
    }
    this.patch(path, { saving: false });
    // The read finds what is on disk now and raises the conflict.
    await this.read(path).catch(() => undefined);
    return "conflict";
  }

  /** Forgets the buffer and its history: the last view of the file closed. */
  drop(path: string): void {
    this.histories.delete(path);
    this.docs.update((docs) => {
      if (!docs.has(path)) return docs;
      const next = new Map(docs);
      next.delete(path);
      return next;
    });
  }

  private put(path: string, doc: EditorDocument): void {
    this.docs.update((docs) => new Map(docs).set(path, doc));
  }

  private patch(path: string, change: Partial<EditorDocument>): void {
    const doc = this.document(path);
    if (doc) this.put(path, { ...doc, ...change });
  }
}
