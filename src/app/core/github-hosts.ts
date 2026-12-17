/**
 * The configured GitHub Enterprise Server hosts (setting `githubHosts`), kept at module level so
 * the pure URL guards used in templates can read them. `SettingsStore` keeps it current.
 */
let hosts: readonly string[] = [];

/** Replace the configured hosts; entries are compared case-insensitively. */
export function setGithubHosts(next: readonly string[]): void {
  hosts = next.map((h) => h.trim().toLowerCase()).filter((h) => h.length > 0);
}

/** Whether `url` is an https link on github.com or on a configured GitHub Enterprise Server host. */
export function isGithubHostUrl(url: string): boolean {
  let parsed: URL;
  try {
    parsed = new URL(url);
  } catch {
    return false;
  }
  if (parsed.protocol !== "https:") return false;
  const host = parsed.host.toLowerCase();
  return host === "github.com" || hosts.includes(host);
}
