// @vitest-environment jsdom
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { DiffEditor } from "./diff-editor";
import type { DiffLayout } from "./changes";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
beforeEach(() => tauri.reset());
afterEach(() => TestBed.resetTestingModule());

const TEXT = "a\nb\nc\nd\ne";

function render(layout: DiffLayout, reveal: { line: number } | null, editPath?: string) {
  const f = TestBed.createComponent(DiffEditor);
  f.componentRef.setInput("old", "");
  f.componentRef.setInput("new", TEXT);
  f.componentRef.setInput("path", "src/a.ts");
  f.componentRef.setInput("layout", layout);
  if (editPath) f.componentRef.setInput("editPath", editPath);
  f.componentRef.setInput("reveal", reveal);
  f.detectChanges();
  return f;
}

/** The editor of the new side: the only one inline, the second one side by side. */
function newSide(f: ComponentFixture<DiffEditor>): EditorView {
  const all = (f.nativeElement as HTMLElement).querySelectorAll<HTMLElement>(".cm-editor");
  return EditorView.findFromDOM(all[all.length - 1])!;
}

function cursor(f: ComponentFixture<DiffEditor>): { line: number; column: number } {
  const { state } = newSide(f);
  const head = state.selection.main.head;
  const line = state.doc.lineAt(head);
  return { line: line.number, column: head - line.from };
}

function set(f: ComponentFixture<DiffEditor>, name: string, value: unknown): void {
  f.componentRef.setInput(name, value);
  f.detectChanges();
}

describe.each<DiffLayout>(["inline", "split"])("revealing a line, %s", (layout) => {
  it("puts the cursor at the start of the line of the new side", () => {
    const f = render(layout, { line: 4 });
    expect(cursor(f)).toEqual({ line: 4, column: 0 });
    set(f, "reveal", { line: 2 });
    expect(cursor(f)).toEqual({ line: 2, column: 0 });
  });

  it("goes to the last line for a line beyond the end", () => {
    const f = render(layout, { line: 99 });
    expect(cursor(f)).toEqual({ line: 5, column: 0 });
  });

  it("applies the request again to new content", () => {
    const f = render(layout, { line: 3 });
    set(f, "path", "src/b.ts");
    set(f, "new", "1\n2\n3\n4");
    expect(cursor(f)).toEqual({ line: 3, column: 0 });
  });

  it("applies the request again after a rebuild", () => {
    const f = render(layout, { line: 4 });
    set(f, "layout", layout === "inline" ? "split" : "inline");
    expect(cursor(f)).toEqual({ line: 4, column: 0 });
  });

  it("reveals the same line again for a new request", () => {
    const f = render(layout, { line: 4 });
    newSide(f).dispatch({ selection: { anchor: 0 } });
    set(f, "reveal", { line: 4 });
    expect(cursor(f)).toEqual({ line: 4, column: 0 });
  });

  it("opens at the top without a request", () => {
    const f = render(layout, null);
    expect(cursor(f)).toEqual({ line: 1, column: 0 });
  });
});

describe("revealing a line of an editable diff", () => {
  /** Two new files share the empty old text, so the content arrives without a rebuild. */
  async function open() {
    tauri.answer("read_document", () => new Promise(() => {}));
    const f = render("split", null, "/repo/src/a.ts");
    set(f, "editPath", "/repo/src/b.ts");
    set(f, "path", "src/b.ts");
    set(f, "reveal", { line: 7 });
    return f;
  }
  const ARRIVED = "1\n2\n3\n4\n5\n6\n7\n8";

  it("applies the request when the content arrives", async () => {
    const f = await open();
    const view = newSide(f);
    set(f, "new", ARRIVED);
    expect(newSide(f)).toBe(view);
    expect(cursor(f)).toEqual({ line: 7, column: 0 });
  });

  it("leaves the cursor of an unfocused editor when the file is read again", async () => {
    const f = await open();
    set(f, "new", ARRIVED);
    newSide(f).dispatch({ selection: { anchor: 2 } });
    set(f, "new", `${ARRIVED}\n9`);
    expect(cursor(f)).toEqual({ line: 2, column: 0 });
  });

  it("keeps the cursor on a second read of the file the editor opened with", () => {
    tauri.answer("read_document", () => new Promise(() => {}));
    const f = render("split", { line: 4 }, "/repo/src/a.ts");
    newSide(f).dispatch({ selection: { anchor: 2 } });
    set(f, "new", `${TEXT}\nf`);
    expect(cursor(f)).toEqual({ line: 2, column: 0 });
  });
});
