// The linked issue of a space (#1478): the server keeps it, a task start sets it.
import type { TauriBridge } from "./tauri";

export interface SpaceIssue {
  number: number;
  url: string;
}

/**
 * The linked issue of a task start: the picked issue's URL, else (a number typed by hand) the one
 * of the GitHub repository of `dir`; `undefined` when there is no URL to open.
 */
export async function spaceIssue(
  bridge: TauriBridge,
  dir: string,
  issue: { nr: number; url: string },
): Promise<SpaceIssue | undefined> {
  if (/^https?:\/\//.test(issue.url)) return { number: issue.nr, url: issue.url };
  try {
    const repo = await bridge.invoke<{ host?: string; owner: string; name: string } | null>(
      "github_repo",
      {
        dir,
      },
    );
    if (!repo) return undefined;
    const url = `https://${repo.host ?? "github.com"}/${repo.owner}/${repo.name}/issues/${issue.nr}`;
    return { number: issue.nr, url };
  } catch {
    return undefined;
  }
}
