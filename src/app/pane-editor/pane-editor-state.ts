import { Injectable, effect, inject, signal, untracked } from "@angular/core";
import { EditorTabs, paneEditorPane } from "../core/editor-tabs";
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

/** What a pane editor shows; it outlives the view, which exists only while its tab is active. */
export class PaneEditorState {
  /** The root the tree shows; `null` until the pane's root is known. */
  readonly root = signal<string | null>(null);
  /** What the tree remembers; ignored files show here until the user hides them. */
  readonly tree = signal(new TreeView(true));
  /** The file shown on the right. */
  readonly file = signal<string | null>(null);
  /** Where the shown file scrolls to; `null` once it did. */
  readonly position = signal<FilePosition | null>(null);
  readonly treeOpen = signal(true);
  readonly treeWidth = signal(TREE_DEFAULT_WIDTH);

  /** Another root: nothing of the old tree stays. */
  switchTo(root: string): void {
    this.root.set(root);
    this.tree.set(new TreeView(true));
    this.file.set(null);
    this.position.set(null);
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
