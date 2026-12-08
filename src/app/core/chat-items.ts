import type { TranscriptEntry } from "./transcripts";

/** One block of a conversation, as the chat tab shows it (#1845). `key` is stable while it grows. */
export type ChatItem =
  | { kind: "prompt" | "answer" | "thinking"; key: string; text: string }
  | {
      kind: "tool";
      key: string;
      name: string;
      input: string;
      /** `null` while the call has no result yet. */
      result: { text: string; isError: boolean } | null;
    };

/**
 * The messages of the main agent as chat items: every user text is a prompt, every assistant text
 * an answer, a tool call absorbs the result that answers it (by id) and a result without its call
 * (cut off at the start) is dropped.
 */
export function chatItems(entries: readonly TranscriptEntry[]): ChatItem[] {
  const items: ChatItem[] = [];
  const calls = new Map<string, Extract<ChatItem, { kind: "tool" }>>();
  entries.forEach((entry, at) => {
    entry.blocks.forEach((block, index) => {
      const key = `${entry.uuid || at}:${index}`;
      if (block.type === "tool_use") {
        const call = {
          kind: "tool" as const,
          key,
          name: block.name,
          input: block.input,
          result: null,
        };
        calls.set(block.id, call);
        items.push(call);
      } else if (block.type === "tool_result") {
        const call = calls.get(block.tool_use_id);
        if (call) call.result = { text: block.text, isError: block.is_error };
      } else if (block.text.trim()) {
        const kind =
          block.type === "thinking" ? "thinking" : entry.role === "user" ? "prompt" : "answer";
        items.push({ kind, key, text: block.text });
      }
    });
  });
  return items;
}
