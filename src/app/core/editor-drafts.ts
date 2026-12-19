import { Injectable, computed, inject, signal, type Signal } from "@angular/core";

/**
 * The unsaved entries of the settings editors and the project config form, by editor and entry.
 * They outlive the components, so leaving a page loses nothing; they live for the app session and
 * go on save or discard.
 */
@Injectable({ providedIn: "root" })
export class EditorDrafts {
  private readonly drafts = signal<ReadonlyMap<string, unknown>>(new Map());

  get<T>(editor: string, entry = ""): T | null {
    return (this.drafts().get(keyOf(editor, entry)) as T | undefined) ?? null;
  }

  /** `null` forgets the draft. */
  set<T>(editor: string, entry: string, value: T | null): void {
    this.drafts.update((all) => {
      const next = new Map(all);
      if (value === null) next.delete(keyOf(editor, entry));
      else next.set(keyOf(editor, entry), value);
      return next;
    });
  }
}

const keyOf = (editor: string, entry: string) => JSON.stringify([editor, entry]);

/** One draft of the store, read and written like a signal. */
export type DraftSlot<T> = Signal<T | null> & {
  set(value: T | null): void;
  update(change: (value: T | null) => T | null): void;
};

export interface DraftSlotOptions<T> {
  /** Which entry of the editor, for an editor that keeps more than one. */
  entry?: () => string;
  /** A kept draft that holds nothing of its own is forgotten when the editor is opened again. */
  unchanged?: (value: T) => boolean;
}

/** The draft of `editor` in the store. Call it where `inject` works. */
export function draftSlot<T>(editor: string, options: DraftSlotOptions<T> = {}): DraftSlot<T> {
  const drafts = inject(EditorDrafts);
  const entry = options.entry ?? (() => "");
  const read = computed(() => drafts.get<T>(editor, entry()));
  const set = (value: T | null) => drafts.set(editor, entry(), value);
  if (options.unchanged) {
    const kept = drafts.get<T>(editor, entry());
    if (kept !== null && options.unchanged(kept)) set(null);
  }
  return Object.assign(read, {
    set,
    update: (change: (value: T | null) => T | null) => set(change(drafts.get<T>(editor, entry()))),
  });
}

/** Whether two entries are written the same way. */
export function sameEntry(a: unknown, b: unknown): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/**
 * Where the entry a draft was started from is now: `null` for a new entry, `-1` when it was changed
 * or removed since, so the draft must not be written over it.
 */
export function entryIndex<T>(
  list: readonly T[],
  draft: { index: number | null; base: T },
): number | null {
  if (draft.index === null) return null;
  if (draft.index < list.length && sameEntry(list[draft.index], draft.base)) return draft.index;
  return list.findIndex((item) => sameEntry(item, draft.base));
}

export const STALE_DRAFT =
  "This entry was changed or removed since you started editing it. Cancel to discard your changes.";
