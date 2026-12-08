import { describe, expect, it } from "vitest";
import { chatItems } from "./chat-items";

describe("chatItems (#1845)", () => {
  it("makes every user text a prompt and every assistant text an answer", () => {
    const items = chatItems([
      { uuid: "a", role: "user", timestamp: null, blocks: [{ type: "text", text: "one" }] },
      { uuid: "b", role: "assistant", timestamp: null, blocks: [{ type: "text", text: "two" }] },
      { uuid: "c", role: "user", timestamp: null, blocks: [{ type: "text", text: "three" }] },
      { uuid: "d", role: "assistant", timestamp: null, blocks: [{ type: "text", text: "  " }] },
    ]);
    expect(items.map((i) => i.kind)).toEqual(["prompt", "answer", "prompt"]);
  });

  it("puts a result on its call and drops one whose call was cut off", () => {
    const items = chatItems([
      {
        uuid: "a",
        role: "user",
        timestamp: null,
        blocks: [{ type: "tool_result", tool_use_id: "gone", text: "x", is_error: false }],
      },
      {
        uuid: "b",
        role: "assistant",
        timestamp: null,
        blocks: [{ type: "tool_use", id: "t", name: "Bash", input: "ls" }],
      },
      {
        uuid: "c",
        role: "user",
        timestamp: null,
        blocks: [{ type: "tool_result", tool_use_id: "t", text: "no", is_error: true }],
      },
    ]);
    expect(items).toEqual([
      {
        kind: "tool",
        key: "b:0",
        name: "Bash",
        input: "ls",
        result: { text: "no", isError: true },
      },
    ]);
  });
});
