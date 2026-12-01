import {
  Injectable,
  effect,
  inject,
  Injector,
  signal,
  untracked,
  type EffectRef,
} from "@angular/core";
import { joinPath } from "../core/path";
import {
  TREE_DEFAULT_WIDTH,
  clampTreeWidth,
  type StoredPaneEditor,
} from "../core/pane-editor-layouts";
import { EditorTabs, moveItem, paneEditorPane } from "../core/editor-tabs";
import { UiState } from "../core/ui-state";
import { TreeView } from "../file-tree/file-tree-state";

export { TREE_DEFAULT_WIDTH, TREE_MAX_WIDTH, TREE_MIN_WIDTH } from "../core/pane-editor-layouts";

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
  /** The scroll position (px) per file path, kept with the layout (#1407). */
  readonly scroll = new Map<string, number>();
  /**
   * False until the stored layout is restored: nothing is stored before, so a first write does not
   * overwrite what is still to be read.
   */
  readonly ready = signal(false);
  private readonly onScroll: () => void;

  constructor(onScroll: () => void = () => {}) {
    this.onScroll = onScroll;
  }

  /** Another root: nothing of the old tree stays. */
  switchTo(root: string): void {
    this.root.set(root);
    this.tree.set(new TreeView(true));
    this.files.set([]);
    this.file.set(null);
    this.position.set(null);
    this.scroll.clear();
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

  /** Remembers where the view of `path` scrolled to (px). */
  setScroll(path: string, top: number): void {
    const at = Math.round(top);
    if (this.scroll.get(path) === at) return;
    this.scroll.set(path, at);
    this.onScroll();
  }

  scrollOf(path: string): number | null {
    return this.scroll.get(path) ?? null;
  }

  /**
   * Brings back what `stored` shows (#1407) once the root is known: the expanded folders, the tree
   * width, the file tabs and the active file. A file that no longer exists (`exists`) is dropped.
   * Without `stored` only the layout becomes ready to be stored.
   */
  async restore(
    root: string,
    stored: StoredPaneEditor | undefined,
    exists: (path: string) => Promise<boolean>,
  ): Promise<void> {
    if (!stored) {
      this.ready.set(true);
      return;
    }
    this.tree().expanded.set(new Set(stored.expanded));
    this.treeWidth.set(clampTreeWidth(stored.treeWidth));
    const tabs: FileTab[] = [];
    for (const { path, pinned } of stored.files) {
      const absolute = joinPath(root, path);
      if (await exists(absolute)) tabs.push({ path: absolute, pinned });
    }
    // Nothing the user opened meanwhile is replaced.
    if (this.root() === root && this.files().length === 0) {
      const kept = new Set(tabs.map((t) => t.path));
      const active = stored.active === null ? null : joinPath(root, stored.active);
      this.files.set(tabs);
      this.file.set(active !== null && kept.has(active) ? active : (tabs[0]?.path ?? null));
      for (const [path, top] of Object.entries(stored.scroll)) {
        const absolute = joinPath(root, path);
        if (kept.has(absolute)) this.scroll.set(absolute, top);
      }
    }
    this.ready.set(true);
  }

  /** What to store: `null` while there is no root or the stored layout is not restored yet. */
  stored(): StoredPaneEditor | null {
    const root = this.root();
    if (root === null || !this.ready()) return null;
    const below = joinPath(root, "");
    const relative = (path: string) => (path.startsWith(below) ? path.slice(below.length) : null);
    const files: { path: string; pinned: boolean }[] = [];
    for (const { path, pinned } of this.files()) {
      const rel = relative(path);
      if (rel !== null) files.push({ path: rel, pinned });
    }
    const active = this.file();
    const activeRel = active === null ? null : relative(active);
    const scroll: Record<string, number> = {};
    for (const file of files) {
      const top = this.scroll.get(joinPath(root, file.path));
      if (top !== undefined) scroll[file.path] = top;
    }
    return {
      root,
      files,
      active: files.some((f) => f.path === activeRel) ? activeRel : null,
      expanded: [...this.tree().expanded()],
      treeWidth: clampTreeWidth(this.treeWidth()),
      scroll,
    };
  }
}

interface Held {
  state: PaneEditorState;
  /** Stores the layout whenever it changes; destroyed with the state. */
  ref: EffectRef;
  /** The debounced store of a scroll position. */
  timer?: ReturnType<typeof setTimeout>;
}

/** Scroll positions are stored this long after the last one (ms). */
const SCROLL_SAVE_DELAY = 500;

/**
 * The state of each open pane editor, by pane; closing its tab drops it and its stored layout.
 * Each one stores its layout in the UI state as it changes (#1407).
 */
@Injectable({ providedIn: "root" })
export class PaneEditorStates {
  private readonly held = new Map<string, Held>();
  private readonly layouts = inject(UiState).paneEditors;
  private readonly injector = inject(Injector);

  constructor() {
    const editor = inject(EditorTabs);
    effect(() => {
      const open = new Set([...editor.openIds()].map(paneEditorPane));
      untracked(() => {
        for (const paneId of this.held.keys()) {
          if (!open.has(paneId)) this.forget(paneId);
        }
      });
    });
  }

  of(paneId: string): PaneEditorState {
    const existing = this.held.get(paneId);
    if (existing) return existing.state;
    const state = new PaneEditorState(() => this.storeSoon(paneId));
    // `of` can run inside another effect's flush: effects cannot be created in a reactive context.
    const ref = untracked(() =>
      effect(
        () => {
          const stored = state.stored();
          // `null` means "not yet": only a layout that is there replaces the stored one.
          if (stored) untracked(() => this.layouts.set(paneId, stored));
        },
        { injector: this.injector },
      ),
    );
    this.held.set(paneId, { state, ref });
    return state;
  }

  private storeSoon(paneId: string): void {
    const held = this.held.get(paneId);
    if (!held) return;
    clearTimeout(held.timer);
    held.timer = setTimeout(() => {
      const stored = held.state.stored();
      if (stored) this.layouts.set(paneId, stored);
    }, SCROLL_SAVE_DELAY);
  }

  private forget(paneId: string): void {
    const held = this.held.get(paneId);
    if (!held) return;
    clearTimeout(held.timer);
    held.ref.destroy();
    this.held.delete(paneId);
    this.layouts.set(paneId, null);
  }
}
