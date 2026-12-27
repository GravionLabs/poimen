// @vitest-environment jsdom
import { EditorState } from "@codemirror/state";
import { EditorView } from "@codemirror/view";
import { afterEach, describe, expect, it, vi } from "vitest";
import {
  commentExtension,
  emptyInput,
  setDraft,
  setFindings,
  type DraftInput,
  type FindingMark,
} from "./comment-extension";

const handlers = {
  line: vi.fn(),
  save: vi.fn(),
  cancel: vi.fn(),
  finding: vi.fn(),
};
let view: EditorView;

function open(input: DraftInput = emptyInput()) {
  view = new EditorView({
    parent: document.body,
    state: EditorState.create({
      doc: "a\nb\nc\n",
      extensions: [commentExtension(handlers)],
    }),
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
    view.dispatch({
      effects: setDraft.of({ start: 3, end: 3, input: emptyInput() }),
    });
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

describe("the box of a review thread", () => {
  const mark = (over: Partial<FindingMark> = {}): FindingMark => ({
    id: "thread:T1",
    start: 2,
    end: 2,
    severity: "thread",
    title: "@octocat · 3d",
    why: "<b>Sort first.</b>",
    added: false,
    ...over,
  });

  function show(m: FindingMark): string[] {
    handlers.finding.mockClear();
    view = new EditorView({
      parent: document.body,
      state: EditorState.create({
        doc: "a\nb\nc\n",
        extensions: [commentExtension(handlers)],
      }),
    });
    view.dispatch({ effects: setFindings.of([m]) });
    const walker = document.createTreeWalker(view.contentDOM, NodeFilter.SHOW_TEXT);
    const texts: string[] = [];
    while (walker.nextNode()) texts.push(walker.currentNode.textContent ?? "");
    return texts;
  }
  const send = () => view.dom.querySelector("button")!;

  it("says what it is, shows the text as plain text and sends the thread", () => {
    const texts = show(mark());
    expect(texts).toContain("review thread · Line 2");
    expect(texts).toContain("@octocat · 3d");
    expect(texts).toContain("<b>Sort first.</b>");
    expect(send().textContent).toBe("Send to agent");
    send().click();
    expect(handlers.finding.mock.calls).toEqual([["thread:T1"]]);
  });

  it("cannot be sent twice", () => {
    show(mark({ added: true }));
    expect(send().textContent).toBe("Added to comments");
    expect(send().disabled).toBe(true);
  });

  it("leaves the head of a finding as it was", () => {
    expect(show(mark({ id: "0", severity: "note" }))).toContain("note · Line 2");
  });
});
