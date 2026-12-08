/** Prefix of a chat tab id; the rest is the id of the pane whose conversation it shows (#1845). */
const CHAT_TAB_PREFIX = "poimen:chat:";

/** The id of the chat tab of `paneId` (at most one per pane). */
export function chatTab(paneId: string): string {
  return CHAT_TAB_PREFIX + paneId;
}

/** The pane a chat tab belongs to; `null` for any other tab. */
export function chatPane(id: string): string | null {
  return id.startsWith(CHAT_TAB_PREFIX) ? id.slice(CHAT_TAB_PREFIX.length) : null;
}
