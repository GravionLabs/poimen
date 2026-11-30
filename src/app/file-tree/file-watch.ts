import type { TauriBridge } from "../core/tauri";

/** What `fs_list` (`src-tauri/src/files.rs`) sends for one entry. */
export interface FsEntry {
  name: string;
  kind: "dir" | "file" | "symlink";
  /** Excluded by the ignore rules of git. */
  ignored: boolean;
}

/** The `fs-changed` event: the entries of `dir` below `root` changed (the strings of the call). */
export interface FsChanged {
  root: string;
  dir: string;
}

/** `path` below `root` as `fs_list` and `fs_watch` take it; `""` is the root. */
export function relativeDir(root: string, path: string): string {
  return path === root ? "" : path.slice(root.replace(/[\\/]+$/, "").length + 1);
}

/**
 * One user of the watch of `dir` below `root` (`fs_watch` counts them). The returned function ends
 * it, after the watch answered; a refused watch needs no end. `ready` settles with that answer.
 */
export function watchDir(
  bridge: TauriBridge,
  root: string,
  dir: string,
): { ready: Promise<void>; stop: () => void } {
  const started = bridge.invoke("fs_watch", { root, dir }).then(
    () => true,
    () => false,
  );
  return {
    ready: started.then(() => undefined),
    stop: () =>
      void started.then(async (ok) => {
        if (ok) await bridge.invoke("fs_unwatch", { root, dir });
      }),
  };
}
