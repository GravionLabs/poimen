/** One repository of a source root (`repo.list`, #1717, ADR 0030 "Repository list and clone"). */
export interface RepoListItem {
  name: string;
  /** The directory below the root; differs from `name` when the name is not a safe one. */
  folder: string;
  cloned: boolean;
  cloned_path?: string;
  archived: boolean;
  description?: string;
}

/** The answer of `repo_list`. */
export interface RepoListResult {
  path: string;
  provider: string;
  url: string;
  /** The directory of the root on the server's machine. */
  dir: string;
  repos: RepoListItem[];
  /** The provider has more repositories than the list holds. */
  truncated: boolean;
}

/** The answer of `repo_clone`. */
export interface RepoCloneResult {
  path: string;
  cloned: boolean;
}

/** The repositories whose name or folder contains `query`, ignoring case. */
export function filterRepos(repos: readonly RepoListItem[], query: string): RepoListItem[] {
  const q = query.trim().toLowerCase();
  if (q === "") return [...repos];
  return repos.filter(
    (r) => r.name.toLowerCase().includes(q) || r.folder.toLowerCase().includes(q),
  );
}
