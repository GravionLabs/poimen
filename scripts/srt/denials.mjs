// The ask callback of poimen's `srt` (entry.mjs): which hosts the user added, and the file of the refused ones.
import fs from "node:fs";

/** A process that tries ever new hosts fills the file no further; poimen-server reads as many. */
export const MAX_HOSTS = 200;

/**
 * One entry of `sandbox.hosts`, or null when it is none. The same rules as `valid_host` in poimen-core's
 * sandbox_hosts.rs; host-entries.json is the table of both.
 */
export function hostEntry(entry) {
  // ASCII only: `toLowerCase` turns the Kelvin sign into a `k`.
  const text = String(entry)
    .trim()
    .replace(/[A-Z]/g, (c) => c.toLowerCase());
  const parts = /^(\*\.)?([a-z0-9.-]+?)\.?(?::([1-9][0-9]{0,4}))?$/.exec(text);
  if (!parts) return null;
  const [, wildcard = "", name, port] = parts;
  const labels = name.split(".");
  const valid =
    name.length <= 253 &&
    labels.length >= 2 &&
    labels.every((l) => /^(?!-)[a-z0-9-]{1,63}(?<!-)$/.test(l)) &&
    !/^([0-9]+|0x[0-9a-f]*)$/.test(labels.at(-1)) &&
    labels.at(-1) !== "localhost" &&
    (port === undefined || Number(port) <= 65535);
  return valid
    ? { wildcard: wildcard !== "", name, port: port === undefined ? undefined : Number(port) }
    : null;
}

/** Whether one of `patterns` covers `host` and `port`; what is no entry covers nothing. */
export function allows(patterns, host, port) {
  return patterns.some((text) => {
    const entry = hostEntry(text);
    if (!entry || (entry.port !== undefined && entry.port !== port)) return false;
    return entry.wildcard ? host.endsWith(`.${entry.name}`) : host === entry.name;
  });
}

/**
 * `text` with its `//` and block comments blanked, strings kept: the config file may hold comments, as
 * `without_comments` in poimen-core's jsonc.rs reads it. An unterminated block comment stays.
 */
function withoutComments(text) {
  return text.replace(/"(?:\\[\s\S]|[^"\\])*"|\/\/[^\n]*|\/\*[\s\S]*?\*\//g, (part) =>
    part.startsWith('"') ? part : " ",
  );
}

/** `sandbox.hosts` of the config file; a missing or invalid file gives none. */
function userHosts(file) {
  try {
    const hosts = JSON.parse(withoutComments(fs.readFileSync(file, "utf8")))?.sandbox?.hosts;
    return Array.isArray(hosts) ? hosts.filter((h) => typeof h === "string") : [];
  } catch {
    return [];
  }
}

/**
 * Keeps `host` out of the TLS termination of `manager` (the library's `SandboxManager`). The settings terminate the
 * hosts of the user's secrets and exclude every other allowed one; a host the user allows while the sandbox runs is
 * allowed by no rule there, so it would be terminated without this.
 */
export function tunnel(manager, host) {
  const config = manager.getConfig();
  const tls = config?.network?.tlsTerminate;
  const exclude = tls?.excludeDomains ?? [];
  if (!tls || exclude.includes(host)) return;
  const network = {
    ...config.network,
    tlsTerminate: { ...tls, excludeDomains: [...exclude, host] },
  };
  manager.updateConfig({ ...config, network });
}

/** The callback of `SandboxManager.initialize` for the variables `env`; `allowed` learns each user's host it allows. */
export function asker(env, allowed = () => {}) {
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
    if (hostsFile && allows(userHosts(hostsFile), name, port)) {
      allowed(name);
      return true;
    }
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
