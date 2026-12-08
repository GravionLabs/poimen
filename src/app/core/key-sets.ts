// Sets of keys the UI state persists (expanded groups of the Runs view).

/** How many expanded groups and runs of the Runs view are kept; the oldest fall off. */
export const EXPANDED_RUNS_LIMIT = 200;

/** Distinct non-empty strings, the newest {@link EXPANDED_RUNS_LIMIT}; `undefined` when none. */
export function parseKeys(value: unknown): string[] | undefined {
  if (!Array.isArray(value)) return undefined;
  const keys = [...new Set(value.filter((k): k is string => typeof k === "string" && k !== ""))];
  return keys.length ? keys.slice(-EXPANDED_RUNS_LIMIT) : undefined;
}

/** `keys` with `key` added last (keeping the newest {@link EXPANDED_RUNS_LIMIT}) or removed. */
export function withKey(keys: ReadonlySet<string>, key: string, add: boolean): ReadonlySet<string> {
  const rest = [...keys].filter((k) => k !== key);
  return new Set(add ? [...rest, key].slice(-EXPANDED_RUNS_LIMIT) : rest);
}

/** The collapsed node numbers per repository; repositories without numbers are left out. */
export function parseIssueNumbers(value: unknown): Record<string, number[]> | undefined {
  if (typeof value !== "object" || value === null || Array.isArray(value)) return undefined;
  const entries = Object.entries(value)
    .map(([repo, nrs]): [string, number[]] => [
      repo,
      Array.isArray(nrs) ? nrs.filter((n): n is number => Number.isInteger(n)) : [],
    ])
    .filter(([, nrs]) => nrs.length > 0);
  return entries.length ? Object.fromEntries(entries) : undefined;
}
