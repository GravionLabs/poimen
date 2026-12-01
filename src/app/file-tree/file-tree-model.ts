import type { HxTreeNode } from "@gravionlabs/helix-ui";
import { statusLetter, type ChangeList, type ChangeStatus } from "../changes/changes";
import { naturalCompare } from "../core/natural-compare";
import type { FsEntry } from "./file-watch";

/** What was read of one directory. */
export type DirListing = { entries: readonly FsEntry[] } | { error: string };

/** The status of a changed file; `conflicted` outranks what git calls it. */
export type FileStatus = ChangeStatus | "conflicted";

/** The roll-up mark of a folder, the strongest of what changed below it. */
export type FolderMark = "untracked" | "added" | "modified" | "conflicted";

/** The status letter of a file, or of a folder for what changed below it. */
export function fileLetter(status: FileStatus): string {
  return status === "conflicted" ? "!" : statusLetter(status);
}

export interface GitMarks {
  files: ReadonlyMap<string, FileStatus>;
  folders: ReadonlyMap<string, FolderMark>;
}

export const NO_MARKS: GitMarks = { files: new Map(), folders: new Map() };

/** Entries of one directory shown before "Show more": what bounds the rows in the document. */
export const PAGE = 200;

/** The name being typed in a row: of a new entry in the directory `dir`, or of the entry `path`. */
export type TreeEdit =
  | { type: "new"; dir: string; kind: "file" | "dir" }
  | { type: "rename"; path: string };

/** What a row of the tree is. */
export type RowData =
  | { type: "entry"; entry: FsEntry; status?: FileStatus; mark?: FolderMark; editing?: boolean }
  /** The row of an entry that does not exist yet. */
  | { type: "new" }
  /** Shows the next entries of the directory `dir`. */
  | { type: "more"; dir: string };

/** `name` below the directory `dir`, both relative to the root (`""`), with `/`. */
export function childPath(dir: string, name: string): string {
  return dir ? `${dir}/${name}` : name;
}

/** Directories first, then by name in natural order. */
export function sortEntries(entries: readonly FsEntry[]): FsEntry[] {
  return [...entries].sort(
    (a, b) => Number(b.kind === "dir") - Number(a.kind === "dir") || naturalCompare(a.name, b.name),
  );
}

const RANK: Record<FolderMark, number> = {
  untracked: 0,
  added: 1,
  modified: 2,
  conflicted: 3,
};

/**
 * The marks of the tree whose root is `prefix` below the repository's top level (empty, or with a
 * trailing `/`), from the list of `changes_list`, whose paths are relative to the top level.
 */
export function gitMarks(list: ChangeList, prefix: string): GitMarks {
  const files = new Map<string, FileStatus>();
  const folders = new Map<string, FolderMark>();
  const mark = (path: string, value: FolderMark) => {
    const parts = path.split("/");
    for (let i = 1; i < parts.length; i++) {
      const folder = parts.slice(0, i).join("/");
      const had = folders.get(folder);
      if (!had || RANK[value] > RANK[had]) folders.set(folder, value);
    }
  };
  for (const file of list.files) {
    const status: FileStatus = file.conflicted ? "conflicted" : file.status;
    const value: FolderMark = file.conflicted
      ? "conflicted"
      : status === "added" || status === "untracked"
        ? status
        : "modified";
    if (file.path.startsWith(prefix)) {
      const path = file.path.slice(prefix.length);
      files.set(path, status);
      mark(path, value);
    }
    // A rename also changed the folder it left.
    if (file.status === "renamed" && file.old_path?.startsWith(prefix)) {
      mark(file.old_path.slice(prefix.length), "modified");
    }
  }
  return { files, folders };
}

/** The shown entries of a listing: the ignored ones only when asked for. */
function shown(listing: DirListing | undefined, showIgnored: boolean): FsEntry[] {
  if (!listing || "error" in listing) return [];
  return sortEntries(listing.entries.filter((e) => showIgnored || !e.ignored));
}

/** The directories to read and watch: the root and every expanded one that can be seen. */
export function wantedDirs(
  listings: ReadonlyMap<string, DirListing>,
  expanded: ReadonlySet<string>,
  showIgnored: boolean,
): string[] {
  const dirs = [""];
  // Grows while it is read: a listed directory adds its expanded children.
  for (const dir of dirs) {
    for (const entry of shown(listings.get(dir), showIgnored)) {
      const path = childPath(dir, entry.name);
      if (entry.kind === "dir" && expanded.has(path)) dirs.push(path);
    }
  }
  return dirs;
}

export interface TreeInput {
  listings: ReadonlyMap<string, DirListing>;
  expanded: ReadonlySet<string>;
  showIgnored: boolean;
  /** Keeps the loaded names that contain it (case ignored) and their folders. */
  query: string;
  /** How many entries a directory shows, `PAGE` without one. */
  limits: ReadonlyMap<string, number>;
  marks: GitMarks;
  /** Its row shows even when the filter or the page would hide it. */
  edit?: TreeEdit | null;
}

function isEdited(row: RowData): boolean {
  return row.type === "entry" && !!row.editing;
}

/** The nodes of the tree, keyed by the path relative to the root. */
export function treeNodes(input: TreeInput): HxTreeNode<RowData>[] {
  const query = input.query.trim().toLowerCase();
  const build = (dir: string): HxTreeNode<RowData>[] => {
    const nodes: HxTreeNode<RowData>[] = [];
    for (const entry of shown(input.listings.get(dir), input.showIgnored)) {
      const key = childPath(dir, entry.name);
      const folder = entry.kind === "dir";
      const expanded = folder && input.expanded.has(key);
      const children = expanded ? build(key) : [];
      const editing = input.edit?.type === "rename" && input.edit.path === key;
      const matches = entry.name.toLowerCase().includes(query);
      if (query && children.length === 0 && !matches && !editing) continue;
      nodes.push({
        key,
        label: entry.name,
        leaf: !folder,
        expanded,
        children,
        data: {
          type: "entry",
          entry,
          status: folder ? undefined : input.marks.files.get(key),
          mark: folder ? input.marks.folders.get(key) : undefined,
          editing,
        },
      });
    }
    const limit = input.limits.get(dir) ?? PAGE;
    // The new entry leads its directory and takes no place of the page.
    const added: HxTreeNode<RowData>[] =
      input.edit?.type === "new" && input.edit.dir === dir
        ? [{ key: childPath(dir, "\0new"), label: "", leaf: true, data: { type: "new" } }]
        : [];
    // A renamed row beyond the page shows with it.
    const end = Math.max(limit, nodes.findIndex((n) => isEdited(n.data!)) + 1);
    if (nodes.length <= end) return [...added, ...nodes];
    return [
      ...added,
      ...nodes.slice(0, end),
      {
        // No file name holds a NUL, so the key is no path.
        key: childPath(dir, "\0more"),
        label: `Show more (${nodes.length - end} left)`,
        leaf: true,
        data: { type: "more", dir },
      },
    ];
  };
  return build("");
}
