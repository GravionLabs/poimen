import type { Terminal } from "./snapshot";

/**
 * Why poimen did not remove the worktree of a finished worker, as the server says it on the
 * worktree's terminals (the `worktree_kept` token, #1556); `undefined` when there is nothing to say.
 */
export function keptWorktree(pane: Pick<Terminal, "tokens">): string | undefined {
  const reason = pane.tokens?.["worktree_kept"]?.trim();
  return reason ? `Worktree kept: ${reason}` : undefined;
}
