import { Injectable, computed, inject, signal } from "@angular/core";
import type {
  FieldError,
  ScriptCreated,
  ScriptFile,
  ScriptPlace,
  ScriptSaved,
} from "../core/scripts";
import { TauriBridge } from "../core/tauri";

/** Which script a draft is of. */
export interface ScriptRef {
  /** The space directory of a project script; the commands resolve the file against it. */
  dir: string | null;
  place: ScriptPlace;
  file: string;
  path: string;
}

export interface Draft extends ScriptRef {
  /** The editor's text, with `\n` line endings. */
  text: string;
  /** The file as the editor last saw it on disk; `null` when it was removed. */
  base: string | null;
  /** The file has `\r\n` line endings, which a save keeps. */
  crlf: boolean;
  /** The file differs from `base` and the user has not chosen yet. */
  conflict: { disk: string | null } | null;
  /** The reasons of the last refused save. */
  errors: readonly FieldError[];
}

const lf = (text: string) => text.replace(/\r\n/g, "\n");
const onDisk = (draft: Draft) => (draft.crlf ? draft.text.replace(/\n/g, "\r\n") : draft.text);

export function isDirty(draft: Draft): boolean {
  return draft.base === null || draft.text !== lf(draft.base);
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * The scripts open in the editor of the Scripts tab (#1315). It outlives the view and the list, so
 * unsaved changes stay when either is read or shown again. A file is written only by `save`, with
 * the content the editor last saw as `base`, so a change made outside is never overwritten
 * without a choice.
 */
@Injectable({ providedIn: "root" })
export class ScriptEditorState {
  private readonly bridge = inject(TauriBridge);

  /** By path: the open script and those left with unsaved changes. */
  private readonly drafts = signal<ReadonlyMap<string, Draft>>(new Map());
  private readonly openPath = signal<string | null>(null);

  readonly current = computed(() => this.drafts().get(this.openPath() ?? "") ?? null);
  /** Why the last command failed. */
  readonly error = signal<string | null>(null);
  readonly busy = signal(false);
  /** Counts the writes, so the list is read again. */
  readonly written = signal(0);

  /** The scripts with unsaved changes; `UnsavedChanges` asks about them. */
  readonly dirtyPaths = computed(() =>
    [...this.drafts().values()].filter(isDirty).map((draft) => draft.path),
  );

  unsaved(path: string): boolean {
    const draft = this.drafts().get(path);
    return draft !== undefined && isDirty(draft);
  }

  async open(ref: ScriptRef): Promise<void> {
    this.error.set(null);
    if (this.drafts().has(ref.path)) {
      this.show(ref.path);
      return this.check();
    }
    try {
      const { text } = await this.read(ref);
      if (text === null) throw new Error(`${ref.path} does not exist any more`);
      this.put({
        ...ref,
        text: lf(text),
        base: text,
        crlf: text.includes("\r\n"),
        conflict: null,
        errors: [],
      });
      this.show(ref.path);
    } catch (e) {
      this.error.set(message(e));
    }
  }

  /** Shows the draft of `path`, for one that could not be saved. */
  reveal(path: string): void {
    if (this.drafts().has(path)) this.show(path);
  }

  /** The changes of `path` are given up. */
  discard(path: string): void {
    this.drop(path);
  }

  /** Back to the list; a draft with changes is kept. */
  close(): void {
    this.error.set(null);
    this.show(null);
  }

  edit(change: (text: string) => string): void {
    const draft = this.current();
    if (draft) this.put({ ...draft, text: change(draft.text) });
  }

  /** Reads the file (default: the open one) and notes a change made outside the editor. */
  async check(path = this.openPath()): Promise<void> {
    const draft = this.drafts().get(path ?? "");
    if (!draft) return;
    try {
      const { text: disk } = await this.read(draft);
      const now = this.drafts().get(draft.path);
      // Saved or reloaded while the file was read: that reading is old.
      if (!now || now.base !== draft.base) return;
      if (disk === now.base) this.put({ ...now, conflict: null });
      else if (disk !== null && disk === onDisk(now)) {
        this.put({ ...now, base: disk, conflict: null });
      } else this.put({ ...now, conflict: { disk } });
    } catch (e) {
      this.error.set(message(e));
    }
  }

  /** Writes the draft of `path` (default: the open one); it stays unsaved when that fails. */
  async save(path = this.openPath()): Promise<void> {
    const draft = this.drafts().get(path ?? "");
    if (!draft || draft.conflict) return;
    const content = onDisk(draft);
    await this.run(async () => {
      const result = await this.bridge.invoke<ScriptSaved>("scripts_save", {
        dir: draft.dir,
        place: draft.place,
        file: draft.file,
        text: content,
        base: draft.base,
      });
      // The text may have changed while the file was written.
      const now = this.drafts().get(draft.path);
      if (!now) return;
      if (result.status === "saved") {
        this.put({ ...now, base: content, conflict: null, errors: [] });
        this.written.update((n) => n + 1);
      } else if (result.status === "invalid") {
        this.put({ ...now, errors: result.errors });
      } else {
        this.put({ ...now, conflict: { disk: result.disk } });
      }
    }, draft.path);
  }

  /** Takes the file as it is on disk; a removed file closes the editor. */
  reload(): void {
    const draft = this.current();
    if (!draft?.conflict) return;
    const { disk } = draft.conflict;
    if (disk === null) {
      this.drop(draft.path);
      this.written.update((n) => n + 1);
      return;
    }
    this.put({
      ...draft,
      text: lf(disk),
      base: disk,
      crlf: disk.includes("\r\n"),
      conflict: null,
      errors: [],
    });
  }

  /** Keeps the editor's text; the next save replaces what is on disk now. */
  keepMine(): void {
    const draft = this.current();
    if (draft?.conflict) this.put({ ...draft, base: draft.conflict.disk, conflict: null });
  }

  /** A new script from the template, opened; a refusal is returned for the dialog's field. */
  async create(dir: string | null, place: ScriptPlace, name: string): Promise<ScriptCreated> {
    const result = await this.bridge.invoke<ScriptCreated>("scripts_create", { dir, place, name });
    if (result.status === "created") await this.added(dir, place, result);
    return result;
  }

  async duplicate(): Promise<void> {
    const draft = this.current();
    if (!draft) return;
    await this.run(async () => {
      const { dir, place, file } = draft;
      const result = await this.bridge.invoke<ScriptCreated>("scripts_duplicate", {
        dir,
        place,
        file,
      });
      if (result.status === "created") await this.added(dir, place, result);
      else this.error.set(result.reason);
    });
  }

  async delete(ref: ScriptRef): Promise<void> {
    await this.run(async () => {
      const { dir, place, file } = ref;
      await this.bridge.invoke("scripts_delete", { dir, place, file });
      this.drop(ref.path);
      this.written.update((n) => n + 1);
    });
  }

  private async added(
    dir: string | null,
    place: ScriptPlace,
    { file, path }: { file: string; path: string },
  ): Promise<void> {
    // A draft of a removed file of that name is not the new one.
    this.drop(path);
    this.written.update((n) => n + 1);
    await this.open({ dir, place, file, path });
  }

  private read({ dir, place, file }: ScriptRef): Promise<ScriptFile> {
    return this.bridge.invoke<ScriptFile>("scripts_read", { dir, place, file });
  }

  private async run(work: () => Promise<void>, path?: string): Promise<void> {
    if (this.busy()) return;
    this.busy.set(true);
    this.error.set(null);
    try {
      await work();
    } catch (e) {
      this.error.set(message(e));
      // A failure may come after the write.
      await this.check(path);
      this.written.update((n) => n + 1);
    } finally {
      this.busy.set(false);
    }
  }

  /** Shows `path`; the draft left behind is forgotten when it holds nothing of its own. */
  private show(path: string | null): void {
    const old = this.current();
    if (old && old.path !== path && !isDirty(old) && !old.conflict) this.drop(old.path);
    this.openPath.set(path);
  }

  private put(draft: Draft): void {
    this.drafts.update((all) => new Map(all).set(draft.path, draft));
  }

  private drop(path: string): void {
    this.drafts.update((all) => {
      const next = new Map(all);
      next.delete(path);
      return next;
    });
    if (this.openPath() === path) this.openPath.set(null);
  }
}
