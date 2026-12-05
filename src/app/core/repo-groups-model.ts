/** A named list of repositories (`repoGroups[]`, wire shape of `repo_groups.rs`, ADR 0029). */
export interface RepoGroup {
  name: string;
  /** `owner/repo` entries; one that does not read so is kept as written. */
  repos: string[];
}

/** Where an entry of a group stands on this machine (`repo_group_states`). */
export type EntryState = "cloned" | "not-cloned" | "invalid" | "occupied";

/** A git repository below a folder (`scan_repo_folder`). */
export interface RepoCandidate {
  name: string;
  path: string;
  /** The GitHub `owner/repo` behind `origin`; `null` without one. */
  repo: string | null;
}

const SLUG = /^[A-Za-z0-9_.-]+\/[A-Za-z0-9_.-]+$/;

/** Whether `entry` reads as `owner/repo`. */
export function isSlug(entry: string): boolean {
  if (!SLUG.test(entry)) return false;
  return entry.split("/").every((p) => p !== "." && p !== "..");
}

/** The groups of a settings answer; malformed entries and repeated names are skipped. */
export function parseRepoGroups(raw: unknown): RepoGroup[] {
  if (!Array.isArray(raw)) return [];
  const seen = new Set<string>();
  return raw.flatMap((item): RepoGroup[] => {
    if (typeof item !== "object" || item === null) return [];
    const r = item as Record<string, unknown>;
    const name = typeof r["name"] === "string" ? r["name"].trim() : "";
    if (name === "" || seen.has(name)) return [];
    seen.add(name);
    const repos = Array.isArray(r["repos"])
      ? [...new Set(r["repos"].filter((x): x is string => typeof x === "string"))]
      : [];
    return [{ name, repos }];
  });
}

/** What the editor shows beside an entry. */
export function stateLabel(state: EntryState | undefined): string {
  switch (state) {
    case "not-cloned":
      return "not cloned";
    case "invalid":
      return "not owner/repo";
    case "occupied":
      return "path is not this clone";
    default:
      return "";
  }
}
