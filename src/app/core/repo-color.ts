/**
 * The color mark of a repository on its space cards (#1433): derived from the git common dir, so a
 * main checkout and its worktrees share it, or chosen by the user (`repoColors` in config.json).
 */

/** The fixed palette; the order is the `--origin-<n>` theme token of each name (`styles.css`). */
export const REPO_COLORS = ["purple", "teal", "pink", "indigo", "amber", "cyan"] as const;

export type RepoColor = (typeof REPO_COLORS)[number];

/** `repoColors`: git common dir to the chosen color. */
export type RepoColors = Readonly<Record<string, RepoColor>>;

function isRepoColor(value: unknown): value is RepoColor {
  return REPO_COLORS.some((c) => c === value);
}

/** The valid entries of `repoColors`; anything else is dropped. */
export function parseRepoColors(raw: unknown): RepoColors {
  if (!raw || typeof raw !== "object" || Array.isArray(raw)) return {};
  return Object.fromEntries(
    Object.entries(raw).filter((e): e is [string, RepoColor] => isRepoColor(e[1])),
  );
}

/** The color of the repository without a choice: a stable hash (FNV-1a) of its common dir. */
export function derivedRepoColor(commonDir: string): RepoColor {
  let hash = 0x811c9dc5;
  for (let i = 0; i < commonDir.length; i++) {
    hash = Math.imul(hash ^ commonDir.charCodeAt(i), 0x01000193) >>> 0;
  }
  return REPO_COLORS[hash % REPO_COLORS.length];
}

/** The color shown for the repository: the user's choice, else the derived one. */
export function repoColor(commonDir: string, chosen: RepoColors = {}): RepoColor {
  return Object.hasOwn(chosen, commonDir) ? chosen[commonDir] : derivedRepoColor(commonDir);
}

/** `chosen` with the color of one repository set; `null` goes back to the derived color. */
export function withRepoColor(
  chosen: RepoColors,
  commonDir: string,
  color: RepoColor | null,
): RepoColors {
  const next = { ...chosen };
  if (color === null) delete next[commonDir];
  else next[commonDir] = color;
  return next;
}

/** The theme token of the color, readable in light and dark. */
export function repoColorToken(color: RepoColor): string {
  return `var(--origin-${REPO_COLORS.indexOf(color)})`;
}

/** The color as a label ("Teal"). */
export function repoColorLabel(color: RepoColor): string {
  return color[0].toUpperCase() + color.slice(1);
}
