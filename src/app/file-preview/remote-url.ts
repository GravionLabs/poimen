import { Injectable, inject } from "@angular/core";
import { TauriBridge } from "../core/tauri";
import { plainGroups, type MenuGroup } from "../ui/context-menu/menu-model";

/** What `remote_source` reads: the pushed upstream commit and the file in it (#1325). */
export interface RemoteSource {
  /** `https://github.com/<owner>/<repo>`; `null` for another forge. */
  base: string | null;
  /** The commit the upstream branch points to; `null` without an upstream. */
  sha: string | null;
  /** The path of the file in that commit (follows a rename). */
  path: string | null;
  /** The text of the file in that commit; `null` when it is not there. */
  text: string | null;
}

export type RemoteLink = { url: string } | { reason: string };

/** The GitHub blob URL of the lines `start` to `end` (1-based) at the pinned commit. */
export function remoteUrl(
  source: Pick<RemoteSource, "base" | "sha" | "path">,
  start: number,
  end: number,
): string | null {
  const { base, sha, path } = source;
  if (!base || !sha || !path) return null;
  const encoded = path.split("/").map(encodeURIComponent).join("/");
  const lines = end > start ? `#L${start}-L${end}` : `#L${start}`;
  return `${base}/blob/${sha}/${encoded}${lines}`;
}

/**
 * The link of the lines, or the reason there is none: no upstream, another forge, a file that is
 * not in the pushed commit, or lines that differ between the working tree and that commit.
 */
export function remoteLink(
  source: RemoteSource | null,
  current: readonly string[],
  start: number,
  end: number,
): RemoteLink {
  if (!source) return { reason: "Reading the upstream…" };
  if (!source.sha) return { reason: "The branch has no upstream" };
  if (!source.base) return { reason: "Only GitHub remotes are supported" };
  if (source.text === null) return { reason: "The file is not in a pushed commit" };
  const pushed = source.text.split("\n");
  for (let line = start; line <= end; line++) {
    if (current[line - 1] === undefined || current[line - 1] !== pushed[line - 1]) {
      return { reason: "The lines differ from the pushed commit" };
    }
  }
  const url = remoteUrl(source, start, end);
  return url ? { url } : { reason: "The file is not in a pushed commit" };
}

/** `path:line` or `path:start-end`. */
export function pathAtLines(path: string, start: number, end: number): string {
  return end > start ? `${path}:${start}-${end}` : `${path}:${start}`;
}

/** The entries of the menu on a line number. */
export function lineMenuGroups(inRepo: boolean, remote: RemoteLink): MenuGroup[] {
  const noRepo = "Not in a git repository";
  return plainGroups([
    { id: "path", label: "Copy path:line", testId: "line-copy-path" },
    {
      id: "relative",
      label: "Copy relative path:line",
      disabled: inRepo ? false : noRepo,
      testId: "line-copy-relative",
    },
    {
      id: "remote",
      label: "Copy remote URL",
      disabled: !inRepo ? noRepo : "reason" in remote ? remote.reason : false,
      testId: "line-copy-remote",
    },
  ]);
}

/** Reads the remote source of a file through the backend; never rejects. */
@Injectable({ providedIn: "root" })
export class RemoteSources {
  private readonly bridge = inject(TauriBridge);

  read(dir: string, path: string): Promise<RemoteSource> {
    return this.bridge
      .invoke<RemoteSource>("remote_source", { dir, path })
      .catch(() => ({ base: null, sha: null, path: null, text: null }));
  }
}
