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

/** The keys (`owner/name#number`) of `keys` that belong to `repo`. */
export function keysOfRepo(keys: Iterable<string>, repo: string): string[] {
  return [...keys].filter((k) => k.startsWith(repo + "#"));
}

/** `keys` without the ones of `repo`. */
export function withoutRepo(keys: ReadonlySet<string>, repo: string): Set<string> {
  const hidden = new Set(keysOfRepo(keys, repo));
  return new Set([...keys].filter((k) => !hidden.has(k)));
}
