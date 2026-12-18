// The ask callback of poimen's `srt` (entry.mjs): which hosts the user added, and the file of the refused ones.
import fs from "node:fs";

/** A process that tries ever new hosts fills the file no further; poimen-server reads as many. */
export const MAX_HOSTS = 200;

/**
 * Whether one of `patterns` covers `host`: a host, or `*.domain` for the hosts below a domain, each optionally with
 * `:port`. The same rules as `allows` in poimen-core's sandbox_hosts.rs.
 */
export function allows(patterns, host, port) {
  return patterns.some((entry) => {
    const pattern = String(entry).trim().toLowerCase();
    // `[v6]:port`, `name:port`, or a name or a bare IPv6 address.
    const parts = /^\[([^\]]*)\](?::(\d+))?$/.exec(pattern) ?? /^([^:]*):(\d+)$/.exec(pattern);
    const name = parts ? parts[1] : pattern;
    if (parts?.[2] !== undefined && Number(parts[2]) !== port) return false;
    return name.startsWith("*.") ? host.endsWith(name.slice(1)) : host === name;
  });
}

/** `sandbox.hosts` of the config file; a missing or invalid file gives none. */
function userHosts(file) {
  try {
    const hosts = JSON.parse(fs.readFileSync(file, "utf8"))?.sandbox?.hosts;
    return Array.isArray(hosts) ? hosts.filter((h) => typeof h === "string") : [];
  } catch {
    return [];
  }
}

/** The callback of `SandboxManager.initialize` for the variables `env`. */
export function asker(env) {
  const denialsFile = env.POIMEN_SRT_DENIALS;
  const hostsFile = env.POIMEN_SRT_USER_HOSTS;
  const seen = new Set();
  return async ({ host, port }) => {
    const name = String(host)
      .replace(/^\[|\]$/g, "")
      .replace(/\.+$/, "")
      .toLowerCase();
    // Only what can be a name or an address: nothing else is matched or written.
    if (!/^[a-z0-9._:-]{1,253}$/.test(name) || !Number.isInteger(port)) return false;
    if (hostsFile && allows(userHosts(hostsFile), name, port)) return true;
    const key = `${name} ${port}`;
    if (denialsFile && !seen.has(key) && seen.size < MAX_HOSTS) {
      seen.add(key);
      try {
        fs.appendFileSync(denialsFile, `${JSON.stringify({ denied: name, port })}\n`, {
          mode: 0o600,
        });
      } catch (error) {
        console.error(`poimen: the refused host ${name} was not recorded: ${error.message}`);
      }
    }
    return false;
  };
}
