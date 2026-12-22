// The ports a terminal listens on (#1376): what the space row and the tab show, and the URL a
// local port opens. The server reports them (`listening_ports`, #1375); a server without the
// field, or a terminal without a port, shows nothing.
import type { Terminal } from "./snapshot";

/** A listening port. A port of a machine has no localhost link: forwarding is out of scope (#958). */
export interface PortTag {
  port: number;
  /** The machine it listens on; unset for this computer. */
  machine?: string;
  label: string;
  /** What the open button says; unset for a remote port, which opens nothing. */
  open?: string;
}

/** How many ports the space card and the tab tooltip name; the rest is counted (#2433). */
export const PORT_LIMIT = 3;

/** The URL a local port opens in the browser. */
export function portUrl(port: number): string {
  return `http://localhost:${port}`;
}

function valid(port: unknown): port is number {
  return typeof port === "number" && Number.isInteger(port) && port > 0 && port <= 65535;
}

/** The ports of `panes`, once each per machine, sorted by machine and port. */
export function portTags(
  panes: readonly Pick<Terminal, "listening_ports" | "machine">[],
): PortTag[] {
  const seen = new Map<string, PortTag>();
  for (const pane of panes) {
    for (const port of pane.listening_ports ?? []) {
      if (!valid(port)) continue;
      const machine = pane.machine;
      const key = `${machine ?? ""}\u0000${port}`;
      if (seen.has(key)) continue;
      seen.set(
        key,
        machine === undefined
          ? { port, label: `:${port}`, open: `Open ${portUrl(port)}` }
          : { port, machine, label: `:${port} on ${machine}` },
      );
    }
  }
  return [...seen.values()].sort(
    (a, b) => (a.machine ?? "").localeCompare(b.machine ?? "") || a.port - b.port,
  );
}

/** The accessible name of a port tag. */
export function portName(tag: PortTag): string {
  return tag.machine === undefined
    ? `Port ${tag.port}`
    : `Port ${tag.port}, remote on ${tag.machine}`;
}

/**
 * The tooltip of a tab: the title with its first ports and the number of the others; a remote
 * port says that it is remote.
 */
export function withPorts(
  title: string,
  pane: Pick<Terminal, "listening_ports" | "machine"> | undefined,
): string {
  const tags = portTags(pane ? [pane] : []);
  if (!tags.length) return title;
  const text = tags
    .slice(0, PORT_LIMIT)
    .map((t) => (t.machine === undefined ? `${t.port}` : `${t.port} (remote)`))
    .join(", ");
  const rest = tags.length - PORT_LIMIT;
  return `${title} · listening on ${text}${rest > 0 ? ` and ${rest} more` : ""}`;
}
