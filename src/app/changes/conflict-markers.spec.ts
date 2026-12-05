import { describe, expect, it } from "vitest";
import { parseConflicts } from "./conflict-markers";

describe("parseConflicts", () => {
  it("finds a two-way block with its labels", () => {
    const text = ["a", "<<<<<<< HEAD", "mine", "=======", "theirs", ">>>>>>> feature/x", "b"].join(
      "\n",
    );
    expect(parseConflicts(text)).toEqual([
      {
        start: 2,
        base: null,
        separator: 4,
        end: 6,
        currentLabel: "HEAD",
        baseLabel: null,
        incomingLabel: "feature/x",
      },
    ]);
  });

  it("finds the base part of a diff3 block and several blocks", () => {
    const block = [
      "<<<<<<< ours",
      "1",
      "||||||| merged common ancestors",
      "0",
      "=======",
      "2",
      ">>>>>>> theirs",
    ];
    const found = parseConflicts([...block, "x", ...block].join("\n"));
    expect(found).toHaveLength(2);
    expect(found[0]).toMatchObject({
      start: 1,
      base: 3,
      separator: 5,
      end: 7,
      baseLabel: "merged common ancestors",
    });
    expect(found[1]).toMatchObject({ start: 9, base: 11, separator: 13, end: 15 });
  });

  it("handles CRLF text and markers without a label", () => {
    expect(parseConflicts("<<<<<<<\r\na\r\n=======\r\nb\r\n>>>>>>>\r\n")).toHaveLength(1);
  });

  it("restarts at a marker that looks nested", () => {
    const text = ["<<<<<<< a", "<<<<<<< b", "x", "=======", "y", ">>>>>>> c"].join("\n");
    expect(parseConflicts(text)).toMatchObject([{ start: 2, currentLabel: "b", end: 6 }]);
  });

  it("leaves out broken blocks", () => {
    expect(parseConflicts("<<<<<<< a\nx\n")).toEqual([]);
    expect(parseConflicts("<<<<<<< a\nx\n>>>>>>> b\n")).toEqual([]);
    expect(parseConflicts("=======\n>>>>>>> b\n")).toEqual([]);
    expect(parseConflicts("<<<<<<< a\n=======\n=======\n>>>>>>> b")).toEqual([]);
  });

  it("ignores indented markers and long runs", () => {
    expect(parseConflicts("  <<<<<<< a\n=======\n>>>>>>> b")).toEqual([]);
    expect(parseConflicts("<<<<<<<< a\n=======\n>>>>>>>> b")).toEqual([]);
    expect(parseConflicts("======== title\n")).toEqual([]);
  });

  it("treats a heading underline inside a block as text", () => {
    const text = ["<<<<<<< a", "Title", "=======", "=======", ">>>>>>> b"].join("\n");
    expect(parseConflicts(text)).toEqual([]);
  });
});
