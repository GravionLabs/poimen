// @vitest-environment jsdom
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { afterEach, describe, expect, it, vi } from "vitest";
import { commentExtension, emptyInput, setDraft, type DraftInput } from "./comment-extension";

const handlers = { line: vi.fn(), save: vi.fn(), cancel: vi.fn(), finding: vi.fn() };
let view: EditorView;

function open(input: DraftInput = emptyInput()) {
  view = new EditorView({
    parent: document.body,
    state: EditorState.create({ doc: "a\nb\nc\n", extensions: [commentExtension(handlers)] }),
  });
  view.dispatch({ effects: setDraft.of({ start: 2, end: 2, input }) });
  return input;
}

const box = () => view.dom.querySelector<HTMLTextAreaElement>(".cm-comment-input")!;
const tick = () => new Promise<void>((r) => queueMicrotask(r));

async function type(text: string, cursor: number) {
  await tick();
  box().value = text;
  box().setSelectionRange(cursor, cursor);
  box().dispatchEvent(new Event("input"));
}

afterEach(() => view.destroy());

describe("the draft box", () => {
  it("keeps text, cursor and focus when a line is inserted above", async () => {
    open();
    await type("fix this", 3);
    const before = box();
    view.dispatch({ changes: { from: 0, insert: "x\n" } });
    await tick();
    expect(box()).toBe(before);
    expect(box().value).toBe("fix this");
    expect(box().selectionStart).toBe(3);
    expect(document.activeElement).toBe(box());
    expect(box().getAttribute("aria-label")).toBe("Comment on line 3");
  });

  it("keeps the text when the range is extended", async () => {
    const input = open();
    await type("fix this", 8);
    view.dispatch({ effects: setDraft.of({ start: 1, end: 2, input }) });
    expect(box().value).toBe("fix this");
    expect(box().placeholder).toBe("Comment on lines 1-2");
  });

  it("restores text and cursor in another editor", async () => {
    const input = open();
    await type("fix this", 3);
    view.destroy();
    open(input);
    await tick();
    expect(box().value).toBe("fix this");
    expect(box().selectionStart).toBe(3);
  });

  it("is empty for a new draft", async () => {
    open();
    await type("fix this", 8);
    view.dispatch({ effects: setDraft.of({ start: 3, end: 3, input: emptyInput() }) });
    expect(box().value).toBe("");
  });

  it("does not take the focus from another control when it is built again", async () => {
    const input = open();
    await type("fix this", 8);
    view.destroy();
    const other = document.body.appendChild(document.createElement("input"));
    other.focus();
    open(input);
    await tick();
    expect(document.activeElement).toBe(other);
    other.remove();
  });
});
