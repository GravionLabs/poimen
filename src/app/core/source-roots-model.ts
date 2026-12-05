/** A source root: a directory that holds the repositories of one organization (`sourceRoots[]`, #1715, ADR 0030). */
export interface SourceRoot {
  path: string;
  provider: SourceProvider;
  /** `https://github.com/<owner>` or `https://dev.azure.com/<org>/<project>`. */
  url: string;
}

export type SourceProvider = "github" | "azure-devops";

export const SOURCE_PROVIDERS: readonly { value: SourceProvider; label: string }[] = [
  { value: "github", label: "GitHub" },
  { value: "azure-devops", label: "Azure DevOps" },
];

/** The URL shape each provider takes, for hints and errors. */
export const URL_HINT: Record<SourceProvider, string> = {
  github: "https://github.com/<owner>",
  "azure-devops": "https://dev.azure.com/<org>/<project>",
};

/** The roots of a settings answer; malformed entries are skipped (the backend warns about them). */
export function parseSourceRoots(raw: unknown): SourceRoot[] {
  if (!Array.isArray(raw)) return [];
  return raw.flatMap((item): SourceRoot[] => {
    if (typeof item !== "object" || item === null) return [];
    const r = item as Record<string, unknown>;
    const { path, provider, url } = r;
    if (typeof path !== "string" || typeof url !== "string") return [];
    if (provider !== "github" && provider !== "azure-devops") return [];
    return [{ path, provider, url }];
  });
}

const GITHUB = /^https:\/\/github\.com\/[A-Za-z0-9_.-]+\/?$/;
const AZURE = /^https:\/\/dev\.azure\.com\/[^/\s]+\/[^/\s]+\/?$/;

/**
 * Why `url` does not fit `provider`; `null` when it does. The backend accepts more spellings
 * (legacy `visualstudio.com`, ssh) and stores `dev.azure.com/<org>/<project>`.
 */
export function urlError(provider: SourceProvider, url: string): string | null {
  const u = url.trim();
  if (u === "") return "A URL is required";
  if (provider === "github" ? GITHUB.test(u) : AZURE.test(u) || legacyAzure(u)) return null;
  return `Use ${URL_HINT[provider]}`;
}

function legacyAzure(url: string): boolean {
  return (
    /^https:\/\/[^/\s.]+\.visualstudio\.com\/[^/\s]+\/?$/.test(url) ||
    /^(ssh:\/\/)?[^/\s]*@?(vs-)?ssh\.dev\.azure\.com[:/]v3\/[^/\s]+\/[^/\s]+\/?$/.test(url)
  );
}

/** Why `path` cannot be a root; `null` when it can. */
export function pathError(path: string): string | null {
  const p = path.trim();
  if (p === "") return "A path is required";
  if (/^~([\\/]|$)/.test(p) || p.startsWith("/") || /^[A-Za-z]:[\\/]/.test(p)) return null;
  return "Use an absolute path or one starting with ~";
}

/** `path` for comparison: `~` resolved against `home`, one separator, no trailing slash. */
function comparable(path: string, home: string | null): string {
  let p = path.trim();
  if (home && /^~([\\/]|$)/.test(p)) p = home + p.slice(1);
  p = p.replaceAll("\\", "/");
  return p.length > 1 ? p.replace(/\/+$/, "") : p;
}

/** The root whose path is `dir` (so the Explorer folder is a root), by path; `undefined` otherwise. */
export function rootAt(
  dir: string,
  roots: readonly SourceRoot[],
  home: string | null,
): SourceRoot | undefined {
  const windows = !!home && /^[A-Za-z]:[\\/]/.test(home);
  const key = (s: string) => (windows ? comparable(s, home).toLowerCase() : comparable(s, home));
  const want = key(dir);
  return roots.find((r) => key(r.path) === want);
}

/** `path` as a root stores it: below `home` as `~/…`. */
export function tildePath(path: string, home: string | null): string {
  const p = comparable(path, null);
  const h = home ? comparable(home, null) : null;
  if (h && p === h) return "~";
  return h && p.startsWith(`${h}/`) ? `~${p.slice(h.length)}` : path;
}
