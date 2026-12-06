/** Prefix of an organization view tab id; the rest is the path of the source root (#1719). */
const ORG_TAB_PREFIX = "org:";

/** The id of the organization view tab of the source root `path` (at most one per root). */
export function orgTab(path: string): string {
  return ORG_TAB_PREFIX + path;
}

/** The source root an organization view tab belongs to; `null` for any other tab. */
export function orgRoot(id: string): string | null {
  return id.startsWith(ORG_TAB_PREFIX) ? id.slice(ORG_TAB_PREFIX.length) : null;
}
