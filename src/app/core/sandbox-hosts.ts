/**
 * One entry of `sandbox.hosts`: `valid_host` of poimen-core (`sandbox_hosts.rs`), with the reason
 * an entry is refused. `scripts/srt/host-entries.json` is the table of both.
 */
export type HostCheck = { host: string; reason?: never } | { host?: never; reason: string };

export function checkHost(entry: string): HostCheck {
  // ASCII only: `toLowerCase` would turn the Kelvin sign into a k.
  const text = entry.trim().replace(/[A-Z]/g, (c) => c.toLowerCase());
  const colon = text.indexOf(":");
  const port = colon < 0 ? null : text.slice(colon + 1);
  let host = colon < 0 ? text : text.slice(0, colon);
  if (host === "" && port === null) return { reason: "Enter a host name." };
  if (port !== null && (!/^[1-9][0-9]{0,4}$/.test(port) || Number(port) > 65535)) {
    return {
      reason: "The port must be a number from 1 to 65535; an IPv6 address is not taken.",
    };
  }
  host = host.replace(/\.$/, "");
  const name = host.startsWith("*.") ? host.slice(2) : host;
  const labels = name.split(".");
  const last = labels.at(-1)!;
  if (last === "localhost") return { reason: "A name of this computer (localhost) is not taken." };
  if (/^([0-9]+|0x[0-9a-f]*)$/.test(last)) return { reason: "An IP address is not taken." };
  if (labels.length < 2 && host.startsWith("*")) {
    return {
      reason: "A wildcard needs two labels after *., for example *.jfrog.io.",
    };
  }
  if (labels.length < 2) {
    return {
      reason: "The name needs a dot: host.domain, or *.domain with two labels.",
    };
  }
  if (name.length > 253 || !labels.every((l) => /^(?!-)[a-z0-9-]{1,63}(?<!-)$/.test(l))) {
    return {
      reason: "Only a host name or *.domain, optionally with :port (letters, digits, - and dots).",
    };
  }
  return { host: port === null ? host : `${host}:${port}` };
}
