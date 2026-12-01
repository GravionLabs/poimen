import { signal, type WritableSignal } from "@angular/core";

export const TREE_MIN_WIDTH = 140;
export const TREE_MAX_WIDTH = 600;
export const TREE_DEFAULT_WIDTH = 240;

/** A file tab of a pane editor, by its path relative to the root. */
export interface StoredFileTab {
  path: string;
  pinned: boolean;
}

/**
 * What a pane editor shows, kept across restarts (#1407): the root it showed, its file tabs, the
 * active file, the expanded folders, the tree width and the scroll position per file. No file
 * contents and no dirty buffers.
 */
export interface StoredPaneEditor {
  /** The root the paths are relative to; nothing is restored into another root. */
  root: string;
  files: StoredFileTab[];
  /** The active file, one of `files`; `null` for none. */
  active: string | null;
  /** The expanded folders, relative to the root. */
  expanded: string[];
  treeWidth: number;
  /** The scroll position (px) of a file, by its path in `files`. */
  scroll: Record<string, number>;
}

/** A path below the root: not empty, not absolute and without `..` segments. */
function isRelativePath(value: unknown): value is string {
  return (
    typeof value === "string" &&
    value !== "" &&
    !/^([\\/]|[A-Za-z]:)/.test(value) &&
    !value.split(/[\\/]/).includes("..")
  );
}

function parseEntry(value: unknown): StoredPaneEditor | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  const { root, files, active, expanded, treeWidth, scroll } = value as Record<string, unknown>;
  if (typeof root !== "string" || root === "") return undefined;

  const tabs: StoredFileTab[] = [];
  if (Array.isArray(files)) {
    for (const tab of files) {
      if (typeof tab !== "object" || tab === null) continue;
      const { path, pinned } = tab as Record<string, unknown>;
      if (!isRelativePath(path) || tabs.some((t) => t.path === path)) continue;
      tabs.push({ path, pinned: pinned === true });
    }
  }
  const known = (path: unknown): path is string =>
    typeof path === "string" && tabs.some((t) => t.path === path);

  const folders = Array.isArray(expanded) ? [...new Set(expanded.filter(isRelativePath))] : [];
  const width = typeof treeWidth === "number" && Number.isFinite(treeWidth) ? treeWidth : undefined;
  const offsets: Record<string, number> = {};
  if (typeof scroll === "object" && scroll !== null) {
    for (const [path, top] of Object.entries(scroll)) {
      if (known(path) && typeof top === "number" && Number.isFinite(top) && top >= 0) {
        offsets[path] = Math.round(top);
      }
    }
  }

  return {
    root,
    files: tabs,
    active: known(active) ? active : null,
    expanded: folders,
    treeWidth: clampTreeWidth(width ?? TREE_DEFAULT_WIDTH),
    scroll: offsets,
  };
}

/** A tree width within the minimum and maximum. */
export function clampTreeWidth(width: number): number {
  return Math.max(TREE_MIN_WIDTH, Math.min(TREE_MAX_WIDTH, Math.round(width)));
}

/** Reads the stored pane editors by pane id; malformed entries are dropped, `undefined` for none. */
export function parsePaneEditors(value: unknown): Record<string, StoredPaneEditor> | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  const out: Record<string, StoredPaneEditor> = {};
  for (const [paneId, entry] of Object.entries(value)) {
    const parsed = paneId === "" ? undefined : parseEntry(entry);
    if (parsed) out[paneId] = parsed;
  }
  return Object.keys(out).length ? out : undefined;
}

/** The pane editors of the layout by pane id (#1407): remembered, pruned for closed panes. */
export class PaneEditorLayouts {
  readonly stored: WritableSignal<Readonly<Record<string, StoredPaneEditor>>>;
  private readonly save: () => void;

  constructor(initial: Record<string, StoredPaneEditor> | undefined, save: () => void) {
    this.stored = signal(initial ?? {});
    this.save = save;
  }

  /** Remembers what the pane editor of `paneId` shows; `null` forgets it. Saves only on a change. */
  set(paneId: string, entry: StoredPaneEditor | null): void {
    const current = this.stored();
    if (
      entry === null
        ? !(paneId in current)
        : JSON.stringify(current[paneId]) === JSON.stringify(entry)
    ) {
      return;
    }
    const next = { ...current };
    if (entry) next[paneId] = entry;
    else delete next[paneId];
    this.stored.set(next);
    this.save();
  }

  /** Drops the entries of panes that are not `open`; saves only when something went. */
  prune(open: readonly string[]): void {
    const alive = new Set(open);
    const entries = Object.entries(this.stored());
    const keep = entries.filter(([id]) => alive.has(id));
    if (keep.length === entries.length) return;
    this.stored.set(Object.fromEntries(keep));
    this.save();
  }

  /** The value of the saved layout; `undefined` when nothing is stored. */
  saved(): Record<string, StoredPaneEditor> | undefined {
    return Object.keys(this.stored()).length ? { ...this.stored() } : undefined;
  }
}
