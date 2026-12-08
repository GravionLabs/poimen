/**
 * Whether the groups of `repo` are collapsed on the GitHub views (#1829). A repository chosen in
 * the repository filter is always shown expanded; its stored state stays as it is.
 */
export function repoCollapsed(
  collapsed: ReadonlySet<string>,
  filterRepo: string | null,
  repo: string,
): boolean {
  return filterRepo === null && collapsed.has(repo);
}

/** Whether the row `key` (`owner/name#number`) sits in a repository that is collapsed (#1829). */
export function keyHidden(
  key: string,
  collapsed: ReadonlySet<string>,
  filterRepo: string | null,
): boolean {
  return repoCollapsed(collapsed, filterRepo, key.slice(0, key.lastIndexOf("#")));
}

/** `keys` without the ones whose row is hidden (#1829): what selection and cursor may hold. */
export function shownKeys(
  keys: ReadonlySet<string>,
  collapsed: ReadonlySet<string>,
  filterRepo: string | null,
): Set<string> {
  return new Set([...keys].filter((k) => !keyHidden(k, collapsed, filterRepo)));
}

/**
 * Expands `repo` when it is stored as collapsed, so an action or an opened entry shows its rows
 * (#1829). Under a repository filter nothing is written: the repository is shown anyway.
 */
export function revealRepo(
  ui: {
    collapsedRepos(): ReadonlySet<string>;
    setRepoCollapsed(repo: string, collapsed: boolean): void;
  },
  filterRepo: string | null,
  repo: string,
): void {
  if (filterRepo === null && ui.collapsedRepos().has(repo)) ui.setRepoCollapsed(repo, false);
}
