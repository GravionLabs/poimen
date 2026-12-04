/** `pinnedScripts`: repository root to the names of the pinned scripts, in order. */
export type PinnedScriptsMap = Readonly<Record<string, readonly string[]>>;

/** One button of the space toolbar (#1317). */
export interface PinnedButton {
  name: string;
  description: string | null;
  /** Why the button is disabled (the reason of #1094); `null` when a click runs the script. */
  reason: string | null;
}

/** The repository root of a `projectDir` (`<root>/.agents/scripts`); `null` without one. */
export function scriptRoot(projectDir: string | null | undefined): string | null {
  if (!projectDir) return null;
  const root = projectDir.replace(/[\\/]\.agents[\\/]scripts[\\/]?$/, "");
  return root === projectDir ? null : root;
}

/**
 * The `pinnedScripts` key of a list: its repository root, for a space of a machine
 * `<machine>::<root>` (the root as the machine names it, #1097); `null` without a project directory.
 */
export function pinKey(
  machine: string | null | undefined,
  projectDir: string | null | undefined,
): string | null {
  const root = scriptRoot(projectDir);
  return root && machine ? `${machine}::${root}` : root;
}

/** The valid entries of `pinnedScripts`: lists of distinct, non-empty names. */
export function parsePinnedScripts(raw: unknown): PinnedScriptsMap {
  if (typeof raw !== "object" || raw === null || Array.isArray(raw)) return {};
  const out: Record<string, string[]> = {};
  for (const [root, names] of Object.entries(raw)) {
    if (!Array.isArray(names)) continue;
    const list = [
      ...new Set(names.filter((n): n is string => typeof n === "string" && n.trim() !== "")),
    ];
    if (list.length > 0) out[root] = list;
  }
  return out;
}

/** `pinned` with `name` appended to the list of `root`; unchanged when it is there. */
export function withPinned(pinned: PinnedScriptsMap, root: string, name: string): PinnedScriptsMap {
  const list = pinned[root] ?? [];
  return list.includes(name) ? pinned : { ...pinned, [root]: [...list, name] };
}

/** `pinned` without `name` in the list of `root`; a list that becomes empty is dropped. */
export function withoutPinned(
  pinned: PinnedScriptsMap,
  root: string,
  name: string,
): PinnedScriptsMap {
  const rest = (pinned[root] ?? []).filter((n) => n !== name);
  const others = Object.fromEntries(Object.entries(pinned).filter(([r]) => r !== root));
  return rest.length > 0 ? { ...others, [root]: rest } : others;
}

/** The pinned names that are not among the `available` ones: gone, invalid or hidden scripts. */
export function missingPinned(names: readonly string[], available: readonly string[]): string[] {
  return names.filter((n) => !available.includes(n));
}
