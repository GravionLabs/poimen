// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { ensureSyntaxTree } from "@codemirror/language";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, beforeEach, describe, expect, it } from "vitest";
import { ScriptSourceEditor } from "./script-source-editor";
import { FakeTauriBridge } from "../../testing/fake-tauri-bridge";
import { TauriBridge } from "../core/tauri";

const tauri = new FakeTauriBridge();

beforeAll(() => {
  // jsdom has no layout; CodeMirror measures text through ranges.
  const empty = {
    length: 0,
    item: () => null,
    [Symbol.iterator]: [][Symbol.iterator],
  };
  Range.prototype.getClientRects = () => empty as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
  try {
    getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  } catch {
    // already initialized by the shared setup
  }
});
beforeEach(() => {
  TestBed.configureTestingModule({ providers: [{ provide: TauriBridge, useValue: tauri }] });
});
afterEach(() => TestBed.resetTestingModule());

const FILE = "---\nname: a\ntools: [Read]\n---\n\n# Prompt\n";

function open(text = FILE) {
  const f = TestBed.createComponent(ScriptSourceEditor);
  f.componentRef.setInput("text", text);
  const edits: string[] = [];
  f.componentInstance.edited.subscribe((t) => edits.push(t));
  f.detectChanges();
  const view = EditorView.findFromDOM(f.nativeElement as HTMLElement)!;
  return { f, view, edits };
}

describe("script source editor", () => {
  it("shows the text with line numbers", () => {
    const { f, view } = open();
    expect(view.state.doc.toString()).toBe(FILE);
    expect((f.nativeElement as HTMLElement).querySelector(".cm-lineNumbers")).not.toBeNull();
  });

  it("reports the edit of the user", () => {
    const { view, edits } = open();
    view.dispatch({
      changes: { from: 0, insert: "x" },
      userEvent: "input.type",
    });
    expect(edits).toEqual([`x${FILE}`]);
  });

  it("takes a new text from outside without reporting it", () => {
    const { f, view, edits } = open();
    f.componentRef.setInput("text", "other\n");
    f.detectChanges();
    expect(view.state.doc.toString()).toBe("other\n");
    expect(edits).toEqual([]);
  });

  it("keeps the cursor when the text is the same", () => {
    const { f, view } = open();
    view.dispatch({ selection: { anchor: 8 } });
    f.componentRef.setInput("text", FILE);
    f.detectChanges();
    expect(view.state.selection.main.head).toBe(8);
    view.dispatch({
      changes: { from: 0, insert: "x" },
      userEvent: "input.type",
    });
    f.componentRef.setInput("text", `x${FILE}`);
    f.detectChanges();
    expect(view.state.selection.main.head).toBe(9);
  });

  it("treats CRLF text as the same text", () => {
    const { f, view } = open();
    view.dispatch({ selection: { anchor: 8 } });
    f.componentRef.setInput("text", FILE.replace(/\n/g, "\r\n"));
    f.detectChanges();
    expect(view.state.selection.main.head).toBe(8);
  });

  it("parses the front matter as YAML and the body as Markdown", () => {
    const { view } = open();
    const tree = ensureSyntaxTree(view.state, view.state.doc.length, 5000)!;
    const names = new Set<string>();
    tree.iterate({ enter: (n) => void names.add(n.name) });
    expect(names).toContain("Frontmatter");
    expect(names).toContain("Pair");
    expect(names).toContain("ATXHeading1");
  });
});
