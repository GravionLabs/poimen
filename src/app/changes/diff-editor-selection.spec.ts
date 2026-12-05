// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { DiffEditor } from "./diff-editor";
import type { NewComment } from "./line-comments";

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

function render() {
  const f = TestBed.createComponent(DiffEditor);
  f.componentRef.setInput("old", "a\nb\nc");
  f.componentRef.setInput("new", "a\nbeta gamma\nc");
  f.componentRef.setInput("path", "src/a.ts");
  f.detectChanges();
  const sent: NewComment[] = [];
  f.componentInstance.selectionSent.subscribe((c) => sent.push(c));
  const root = f.nativeElement as HTMLElement;
  const content = root.querySelectorAll<HTMLElement>(".cm-content")[1];
  const view = EditorView.findFromDOM(content)!;
  return { f, root, sent, content, view };
}

const entries = (root: HTMLElement) =>
  [...root.querySelectorAll<HTMLElement>("[role=menuitem], .menu-item")].map((e) =>
    e.textContent!.trim(),
  );

describe("a selection in the diff", () => {
  it("has no menu entries without a selection", () => {
    const { f, root, content } = render();
    content.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    f.detectChanges();
    expect(root.querySelector("app-context-menu")).toBeNull();
  });

  it("offers Add as comment and Send to agent", () => {
    const { f, root, content, view } = render();
    view.dispatch({ selection: { anchor: 7, head: 12 } });
    const event = new MouseEvent("contextmenu", { bubbles: true, cancelable: true });
    content.dispatchEvent(event);
    f.detectChanges();
    expect(event.defaultPrevented).toBe(true);
    expect(entries(root)).toEqual([
      expect.stringContaining("Add as comment"),
      expect.stringContaining("Send to agent"),
    ]);
  });

  it("opens the draft box for the selected lines", () => {
    const { f, root, content, view } = render();
    view.dispatch({ selection: { anchor: 4, head: 8 } });
    content.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    f.detectChanges();
    root.querySelector<HTMLElement>('[data-testid="selection-add"]')!.click();
    f.detectChanges();
    const box = root.querySelector<HTMLTextAreaElement>(".cm-comment-draft textarea")!;
    expect(box.placeholder).toBe("Comment on line 2");
  });

  it("sends the whole line with the selection marked, from the menu and the shortcut", () => {
    const { f, root, sent, content, view } = render();
    view.dispatch({ selection: { anchor: 7, head: 12 } });
    content.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
    f.detectChanges();
    root.querySelector<HTMLElement>('[data-testid="selection-send"]')!.click();
    const expected = {
      path: "src/a.ts",
      side: "new",
      start: 2,
      end: 2,
      quote: "beta gamma",
      selected: "gamma",
      text: "",
    };
    expect(sent).toEqual([expected]);
    const key = new KeyboardEvent("keydown", {
      key: "k",
      ctrlKey: true,
      shiftKey: true,
      bubbles: true,
      cancelable: true,
    });
    content.dispatchEvent(key);
    expect(key.defaultPrevented).toBe(true);
    expect(sent).toEqual([expected, expected]);
  });
});
