import { Injectable, effect, inject, signal, untracked } from "@angular/core";
import { EditorTabs, moveItem, paneEditorPane } from "../core/editor-tabs";
import { TreeView } from "../file-tree/file-tree-state";

export const TREE_MIN_WIDTH = 140;
export const TREE_MAX_WIDTH = 600;
export const TREE_DEFAULT_WIDTH = 240;

/** A place in a file the view scrolls to once; `line` and `column` start at 1. */
export interface FilePosition {
  /** The absolute path of the file, as `PaneEditorState.file` has it. */
  path: string;
  line: number;
  column: number;
}

/** A file tab. A preview tab (not pinned) is replaced by the next preview. */
export interface FileTab {
  path: string;
  pinned: boolean;
}

/** What a pane editor shows; it outlives the view, which exists only while its tab is active. */
export class PaneEditorState {
  /** The root the tree shows; `null` until the pane's root is known. */
  readonly root = signal<string | null>(null);
  /** What the tree remembers; ignored files show here until the user hides them. */
  readonly tree = signal(new TreeView(true));
  /** The file tabs, in their order. */
  readonly files = signal<readonly FileTab[]>([]);
  /** The file of the active tab, shown on the right. */
  readonly file = signal<string | null>(null);
  /** Where the shown file scrolls to; `null` once it did. */
  readonly position = signal<FilePosition | null>(null);
  readonly treeOpen = signal(true);
  readonly treeWidth = signal(TREE_DEFAULT_WIDTH);

  /** Another root: nothing of the old tree stays. */
  switchTo(root: string): void {
    this.root.set(root);
    this.tree.set(new TreeView(true));
    this.files.set([]);
    this.file.set(null);
    this.position.set(null);
  }

  /**
   * Shows the file `path` in its tab. A new one replaces the preview tab, unless that one is
   * `dirty`, or is appended; `pinned` keeps it. Returns the file that lost its tab to it.
   */
  open(path: string, pinned: boolean, dirty: (path: string) => boolean): string | null {
    this.file.set(path);
    const files = this.files();
    if (files.some((f) => f.path === path)) {
      if (pinned) this.pin(path);
      return null;
    }
    const tab = { path, pinned };
    const at = files.findIndex((f) => !f.pinned && !dirty(f.path));
    this.files.set(at < 0 ? [...files, tab] : files.map((f, i) => (i === at ? tab : f)));
    return at < 0 ? null : files[at].path;
  }

  pin(path: string): void {
    if (!this.files().some((f) => f.path === path && !f.pinned)) return;
    this.files.update((files) => files.map((f) => (f.path === path ? { ...f, pinned: true } : f)));
  }

  /** Closes tabs; the neighbor to the right (else left) of the active one takes its place. */
  remove(paths: readonly string[]): void {
    const files = this.files();
    const rest = files.filter((f) => !paths.includes(f.path));
    const active = this.file();
    if (active !== null && paths.includes(active)) {
      const at = files.findIndex((f) => f.path === active);
      const next = files.slice(at + 1).find((f) => rest.includes(f)) ?? rest.at(-1);
      this.file.set(next?.path ?? null);
    }
    this.files.set(rest);
  }

  move(from: number, to: number): void {
    this.files.update((files) => moveItem(files, from, to));
  }
}

/** The state of each open pane editor, by pane; closing its tab drops it. Not persisted (#1407). */
@Injectable({ providedIn: "root" })
export class PaneEditorStates {
  private readonly states = new Map<string, PaneEditorState>();

  constructor() {
    const editor = inject(EditorTabs);
    effect(() => {
      const open = new Set([...editor.openIds()].map(paneEditorPane));
      untracked(() => {
        for (const paneId of this.states.keys()) {
          if (!open.has(paneId)) this.states.delete(paneId);
        }
      });
    });
  }

  of(paneId: string): PaneEditorState {
    let state = this.states.get(paneId);
    if (!state) this.states.set(paneId, (state = new PaneEditorState()));
    return state;
  }
}
