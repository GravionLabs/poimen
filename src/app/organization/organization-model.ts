import type { RepoInfo } from "../core/repo-info";
import type { RepoResult } from "../explorer/git-sync";
import type { RepoListItem } from "../explorer/repo-list-model";

/** Progress of "Fetch all" (`git-sync-progress` event of `git_fetch_all`). */
export interface FetchProgress {
  done: number;
  total: number;
  path: string;
}

const norm = (path: string): string => path.replace(/\\/g, "/").replace(/\/+$/, "");

/** The fetch result of `repo`, found by its clone path; `undefined` when it was not fetched. */
export function resultFor(
  repo: RepoListItem,
  results: readonly RepoResult[],
): RepoResult | undefined {
  if (!repo.cloned_path) return undefined;
  const want = norm(repo.cloned_path);
  return results.find((r) => norm(r.path) === want);
}

/** "main", "main ↑1 ↓2", with "dirty" when the working tree has changes; the text of a clone's git state. */
export function stateText(info: RepoInfo | undefined): string {
  if (!info) return "";
  const sync = [info.ahead ? `↑${info.ahead}` : "", info.behind ? `↓${info.behind}` : ""]
    .filter(Boolean)
    .join(" ");
  return [info.branch ?? "detached", sync].filter(Boolean).join(" ");
}

/** Text of one fetch result next to its row. */
export function resultText(result: RepoResult): string {
  switch (result.state) {
    case "updated":
      return "Fetched: updated";
    case "current":
      return "Fetched: up to date";
    case "failed":
      return `Fetch failed: ${result.reason.split("\n")[0]}`;
  }
}
