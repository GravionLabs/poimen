import { describe, expect, it } from "vitest";
import { copiedText, type CopyView } from "./osc52";

const VIEW: CopyView = { mode: "control", live: true, visible: true };

describe("copiedText", () => {
  it.each(["c", "", "pc"])("decodes UTF-8 for the selection %j", (selection) => {
    expect(copiedText(`${selection};aGVsbG8gw7w=`, VIEW)).toBe("hello ü");
  });

  it.each([
    ["a read-only view", { mode: "observe" }],
    ["a snapshot", { live: false }],
    ["a hidden view", { visible: false }],
  ] as const)("copies nothing from %s", (_, change) => {
    expect(copiedText("c;aGVsbG8=", { ...VIEW, ...change })).toBeNull();
  });

  it.each([
    ["a query", "c;?"],
    ["invalid base64", "c;aGV*bG8="],
    ["bytes that are no UTF-8", "c;/w=="],
    ["an empty text", "c;"],
    ["no selection field", "aGVsbG8="],
    ["the primary selection", "p;aGVsbG8="],
  ])("copies nothing for %s", (_, payload) => {
    expect(copiedText(payload, VIEW)).toBeNull();
  });

  it("copies up to 1 MiB and nothing longer", () => {
    expect(copiedText(`c;${btoa("a".repeat(1_048_576))}`, VIEW)).toHaveLength(1_048_576);
    expect(copiedText(`c;${btoa("a".repeat(1_048_577))}`, VIEW)).toBeNull();
    expect(copiedText(`c;${btoa("a".repeat(2_000_000))}`, VIEW)).toBeNull();
  });
});
