import { EditorState } from "@codemirror/state";
import { describe, expect, it } from "vitest";
import { selectionRange } from "./comment-extension";

const range = (doc: string, anchor: number, head: number) =>
  selectionRange(EditorState.create({ doc, selection: { anchor, head } }));

describe("selectionRange", () => {
  it("is null for a cursor", () => {
    expect(range("a\nb", 1, 1)).toBeNull();
  });

  it("sends the whole line of a selection within one line and marks the selection", () => {
    expect(range("one\ntwo three\nfour", 8, 13)).toEqual({
      start: 2,
      end: 2,
      quote: "two three",
      selected: "three",
    });
  });

  it("covers every line a selection touches", () => {
    expect(range("one\ntwo\nthree", 1, 9)).toEqual({
      start: 1,
      end: 3,
      quote: "one\ntwo\nthree",
      selected: "ne\ntwo\nt",
    });
  });

  it("does not cover the line a selection ends at the start of", () => {
    expect(range("one\ntwo\nthree", 0, 8)).toEqual({
      start: 1,
      end: 2,
      quote: "one\ntwo",
      selected: null,
    });
  });
});
