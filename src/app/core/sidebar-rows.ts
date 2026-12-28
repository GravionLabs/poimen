// The configurable layout of the sidebar rows (`sidebar.rows`): its types, defaults and token names.

/** Row types whose layout the user configures (`sidebar.rows`). */
export type RowType = "workspace" | "agent" | "terminal";

/** A token on a row line, with optional emphasis. */
export interface TokenSpec {
  token: string;
  bold?: boolean;
  dim?: boolean;
}

/** Lines of a row, each a list of tokens. */
export type RowLines = TokenSpec[][];

export type SidebarRows = Record<RowType, RowLines>;

const line = (...tokens: string[]): TokenSpec[] => tokens.map((token) => ({ token }));

/**
 * The default rows. The workspace lines are the header of a card (dot, name, state text for the
 * states that need a word) and its details line (branch, directory, markers, #1075); a user's own
 * `sidebar.rows.workspace` replaces them.
 */
export const DEFAULT_SIDEBAR_ROWS: SidebarRows = {
  workspace: [
    line("state_icon", "name", "state_text"),
    line("branch", "dir", "dirty", "sync", "issue", "pr", "memory", "cpu"),
  ],
  agent: [
    line("state_icon", "name", "state_text"),
    line("agent", "title", "started_by", "branch", "dir", "memory", "cpu"),
  ],
  terminal: [
    line("state_icon", "name", "state_text"),
    line("agent", "title", "started_by", "branch", "dir", "memory", "cpu"),
  ],
};

/** Built-in token names (besides `$<name>`). */
export const ROW_TOKENS = [
  "state_icon",
  "name",
  "state_text",
  "agent",
  "title",
  "branch",
  "dirty",
  "sync",
  "issue",
  "pr",
  "notification",
  "dir",
  "tab",
  "started_by",
  "memory",
  "cpu",
] as const;

/** Whether `name` is a built-in token or `$<name>` with a herdr token name. */
export function isRowToken(name: string): boolean {
  return (ROW_TOKENS as readonly string[]).includes(name) || /^\$\S+$/.test(name);
}
