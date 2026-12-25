import { Injectable, signal, type WritableSignal } from "@angular/core";
import type { SectionId } from "./change-sections";
import type { ChangesScope, FileClass } from "./changes";
import type { LineDraft } from "./line-drafts";

/** What the user chose or typed in the Changes tab of one directory. */
export interface ChangesDraft {
  readonly scope: WritableSignal<ChangesScope>;
  readonly commitMessage: WritableSignal<string>;
  readonly selected: WritableSignal<string | null>;
  /** The files picked with Shift-click (empty: only the opened file counts). */
  readonly picked: WritableSignal<ReadonlySet<string>>;
  /** The row a Shift-click extends from. */
  readonly anchor: WritableSignal<string | null>;
  /** The class the file list is limited to (null: all). */
  readonly classFilter: WritableSignal<FileClass | null>;
  /** The sections of the uncommitted scope that are collapsed. */
  readonly collapsed: WritableSignal<ReadonlySet<SectionId>>;
  /** What the list column shows when there is a review guide. */
  readonly list: WritableSignal<"files" | "guide">;
  /** The current reference of the guide, by position. */
  readonly guideAt: WritableSignal<{ step: number; ref: number } | null>;
  /** The last answer of `changes_guide` as JSON, to tell when the guide changed. */
  readonly guideRead: WritableSignal<string | null>;
  /** The open line comment boxes by file: they outlive the diff editor that shows them. */
  readonly lines: Map<string, LineDraft>;
}

export function emptyDraft(): ChangesDraft {
  return {
    scope: signal<ChangesScope>("base"),
    commitMessage: signal(""),
    selected: signal<string | null>(null),
    picked: signal<ReadonlySet<string>>(new Set()),
    anchor: signal<string | null>(null),
    classFilter: signal<FileClass | null>(null),
    collapsed: signal<ReadonlySet<SectionId>>(new Set()),
    list: signal<"files" | "guide">("files"),
    guideAt: signal<{ step: number; ref: number } | null>(null),
    guideRead: signal<string | null>(null),
    lines: new Map(),
  };
}

/**
 * The drafts of the Changes tabs by directory, in memory for the app session. A tab's view is
 * destroyed on a tab switch; its `Changes` works directly on the signals kept here, so there is
 * nothing to save or restore, and a commit that ends after the switch clears the message the next
 * view shows.
 */
@Injectable({ providedIn: "root" })
export class ChangesDrafts {
  private readonly byDir = new Map<string, ChangesDraft>();

  for(dir: string): ChangesDraft {
    let draft = this.byDir.get(dir);
    if (!draft) this.byDir.set(dir, (draft = emptyDraft()));
    return draft;
  }
}
