// What a pane is called and where it is: pure helpers on a terminal of the snapshot.
import type { Terminal } from "./snapshot";

/** The directory to show for a pane. */
export function paneDir(pane: Terminal): string | undefined {
  return pane.foreground_cwd || pane.cwd || undefined;
}

/** Agent kind of a pane (`claude`, `codex`, ...); `undefined` for a plain terminal. */
export function agentKind(pane: Terminal): string | undefined {
  return pane.agent?.trim() || undefined;
}

/** The segments of a path, split at `/` and `\` (Windows cwds), without empty ones. */
export function pathSegments(path: string): string[] {
  return path.split(/[\\/]+/).filter(Boolean);
}

const basename = (path: string): string => pathSegments(path).pop() ?? path;

export function paneLabel(pane: Terminal): string {
  return (
    pane.terminal_title_stripped?.trim() ||
    pane.agent ||
    (pane.cwd ? basename(pane.cwd) : "") ||
    pane.terminal_id
  );
}

/**
 * Sidebar name of a pane row. The pane label wins when set (a rename); without one, an agent pane
 * shows its session title, and a plain terminal shows the tab label (`herdr tab list`, e.g.
 * "terminal"). The shell's terminal title (`user@host:~/path`) is never shown. With no label at
 * all, the directory name stands in.
 */
export function rowName(pane: Terminal, tabLabel?: string): string {
  if (agentKind(pane)) return pane.label?.trim() || paneLabel(pane);
  return (
    pane.label?.trim() ||
    tabLabel?.trim() ||
    (paneDir(pane) ? basename(paneDir(pane)!) : "") ||
    pane.terminal_id
  );
}
