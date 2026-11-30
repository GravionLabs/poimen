import { signal } from "@angular/core";
import type { TauriBridge, Unlisten } from "../core/tauri";
import type { DirListing } from "./file-tree-model";
import { watchDir, type FsChanged, type FsEntry } from "./file-watch";

/** One read and watched directory; replaced, never reused, once it is released. */
interface Watched {
  root: string;
  dir: string;
  released: boolean;
  /** Ends the watch; unset until it was asked for. */
  stop?: () => void;
  /** The latest read: an older answer is dropped. */
  read: number;
}

/**
 * The listings of the directories a tree wants (#1425), over `fs_list` and `fs_watch`: a directory
 * is watched before it is read, read again after each `fs-changed` of it, and unwatched and
 * forgotten once it is not wanted any more.
 */
export class DirListings {
  /** What was read, by directory relative to the root. */
  readonly dirs = signal<ReadonlyMap<string, DirListing>>(new Map());
  private readonly watched = new Map<string, Watched>();
  private readonly listening: Promise<Unlisten | undefined>;

  /** `changed` is called after each change on disk below the shown root. */
  constructor(
    private readonly bridge: TauriBridge,
    changed: () => void,
  ) {
    this.listening = bridge
      .listen<FsChanged>("fs-changed", ({ root, dir }) => {
        const entry = this.watched.get(dir);
        if (entry?.root !== root) return;
        void this.load(entry);
        changed();
      })
      .catch(() => undefined);
  }

  /** Reads and watches exactly the directories `wanted` below `root`. */
  sync(root: string, wanted: readonly string[]): void {
    const keep = new Set(wanted);
    for (const [dir, entry] of this.watched) {
      if (entry.root !== root || !keep.has(dir)) this.release(entry);
    }
    for (const dir of wanted) if (!this.watched.has(dir)) this.open(root, dir);
  }

  /** Reads a failed directory again, with a new watch. */
  retry(dir: string): void {
    const entry = this.watched.get(dir);
    if (!entry) return;
    this.release(entry);
    this.open(entry.root, dir);
  }

  destroy(): void {
    for (const entry of this.watched.values()) this.release(entry);
    void this.listening.then((stop) => stop?.());
  }

  private open(root: string, dir: string): void {
    const entry: Watched = { root, dir, released: false, read: 0 };
    this.watched.set(dir, entry);
    void this.listening.then(async () => {
      if (entry.released) return;
      const watch = watchDir(this.bridge, root, dir);
      entry.stop = watch.stop;
      // Without a watch the listing still shows; it only does not follow the disk.
      await watch.ready;
      await this.load(entry);
    });
  }

  private release(entry: Watched): void {
    entry.released = true;
    this.watched.delete(entry.dir);
    this.dirs.update((dirs) => {
      if (!dirs.has(entry.dir)) return dirs;
      const next = new Map(dirs);
      next.delete(entry.dir);
      return next;
    });
    entry.stop?.();
  }

  private async load(entry: Watched): Promise<void> {
    if (entry.released) return;
    const read = ++entry.read;
    const { root, dir } = entry;
    let listing: DirListing;
    try {
      // Dot files are shown: git's ignore rules, not the name, decide what is noise.
      const args = { root, dir, hidden: true };
      listing = { entries: (await this.bridge.invoke<FsEntry[]>("fs_list", args)) ?? [] };
    } catch (error) {
      listing = { error: String(error) };
    }
    if (entry.released || read !== entry.read) return;
    this.dirs.update((dirs) => new Map(dirs).set(dir, listing));
  }
}
