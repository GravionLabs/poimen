/** `terminal.processes` and `terminal.resources` as the bridge returns them (#1608, #1609). */

export interface TerminalProcess {
  pid: number;
  ppid: number;
  command: string;
  memory_bytes: number;
  memory_kind: "pss" | "rss";
  /** Percent of one core. */
  cpu_percent: number;
}

/** One sample of a terminal's tree. */
export interface ResourceSample {
  /** Milliseconds since the Unix epoch. */
  at_ms: number;
  memory_bytes: number;
  memory_kind: "pss" | "rss";
  cpu_percent: number;
}

/** The highest sample seen and the largest processes of the tree at that moment. */
export interface ResourcePeak extends ResourceSample {
  processes: TerminalProcess[];
}

export interface TerminalResourcesResult {
  interval_ms: number;
  capacity: number;
  samples: ResourceSample[];
  memory_peak?: ResourcePeak | null;
  cpu_peak?: ResourcePeak | null;
}

/** The error text of a server that does not know the request (an older server). */
export const UNKNOWN_METHOD = "unknown_method";

/** Whether a rejected bridge call means the server is too old to answer. */
export function isUnknownMethod(err: unknown): boolean {
  return String(err).includes(UNKNOWN_METHOD);
}

/** `12%` for a CPU load in percent of one core; one decimal below 10. */
export function cpuLabel(percent: number): string {
  return `${percent < 10 ? percent.toFixed(1) : Math.round(percent)}%`;
}
