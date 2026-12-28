// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
import { SourceView } from "./source-view";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  // jsdom has no layout; CodeMirror measures text through ranges.
  const empty = { length: 0, item: () => null, [Symbol.iterator]: [][Symbol.iterator] };
  Range.prototype.getClientRects = () => empty as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
beforeEach(() => tauri.reset());
afterEach(() => TestBed.resetTestingModule());

function open(editable: boolean) {
  const f = TestBed.createComponent(SourceView);
  f.componentRef.setInput("text", "one\ntwo\nthree\ntwo");
  f.componentRef.setInput("path", "/repo/a.txt");
  f.componentRef.setInput("editable", editable);
  f.detectChanges();
  const root = f.nativeElement as HTMLElement;
  const content = root.querySelector<HTMLElement>(".cm-content")!;
  const press = (key: string, init: KeyboardEventInit = {}) => {
    const event = new KeyboardEvent("keydown", {
      key,
      bubbles: true,
      cancelable: true,
      ...init,
    });
    content.dispatchEvent(event);
    return event;
  };
  return { f, root, press };
}

const panel = (root: HTMLElement) => root.querySelector<HTMLElement>(".cm-panel.cm-search");

describe("name of the source", () => {
  it("names the text after its file, read-only or editable, also after a switch", () => {
    const { f, root } = open(false);
    const label = () => root.querySelector(".cm-content")!.getAttribute("aria-label");
    expect(label()).toBe("Source of a.txt");
    f.componentRef.setInput("editable", true);
    f.detectChanges();
    expect(label()).toBe("Source of a.txt");
  });
});

describe("find, replace and go to line in the source", () => {
  it("opens the find panel on Ctrl+F with a replace field only while editing", () => {
    const editing = open(true);
    const event = editing.press("f", { ctrlKey: true });
    expect(event.defaultPrevented).toBe(true);
    expect(panel(editing.root)).not.toBeNull();
    expect(editing.root.querySelector("input[name=replace]")).not.toBeNull();
    TestBed.resetTestingModule();

    const reading = open(false);
    reading.press("f", { ctrlKey: true });
    expect(panel(reading.root)).not.toBeNull();
    expect(reading.root.querySelector("input[name=replace]")).toBeNull();
  });

  it("opens the panel with Ctrl+Alt+F and replaces a match", () => {
    const { f, root, press } = open(true);
    const edits: string[] = [];
    f.componentInstance.edited.subscribe((e) => edits.push(e.text));
    press("f", { ctrlKey: true, altKey: true });
    const find = root.querySelector<HTMLInputElement>("input[name=search]")!;
    find.value = "two";
    find.dispatchEvent(new Event("change", { bubbles: true }));
    const replace = root.querySelector<HTMLInputElement>("input[name=replace]")!;
    replace.value = "2";
    replace.dispatchEvent(new Event("change", { bubbles: true }));
    root.querySelector<HTMLButtonElement>("button[name=replaceAll]")!.click();
    expect(edits).toEqual(["one\n2\nthree\n2"]);
  });

  it("opens the go to line dialog on Ctrl+G and moves the cursor", async () => {
    const { root, press } = open(false);
    press("g", { ctrlKey: true });
    const dialog = root.querySelector<HTMLElement>(".cm-goto-line")!;
    expect(dialog).not.toBeNull();
    dialog.querySelector<HTMLInputElement>("input[name=line]")!.value = "3";
    dialog.querySelector("form")!.dispatchEvent(new Event("submit", { cancelable: true }));
    await vi.waitFor(() => expect(root.querySelector(".cm-goto-line")).toBeNull());
    const state = EditorView.findFromDOM(root.querySelector<HTMLElement>(".cm-editor")!)!.state;
    expect(state.doc.lineAt(state.selection.main.head).text).toBe("three");
  });

  it("closes only the panel on Escape and passes Escape on without one", () => {
    const { f, root, press } = open(true);
    const outside = vi.fn();
    (f.nativeElement as HTMLElement).parentElement!.addEventListener("keydown", outside);
    press("f", { ctrlKey: true });
    outside.mockClear();
    const closing = press("Escape");
    expect(panel(root)).toBeNull();
    expect(closing.defaultPrevented).toBe(true);
    expect(outside).not.toHaveBeenCalled();
    press("Escape");
    expect(outside).toHaveBeenCalledTimes(1);
    outside.mockClear();
    press("f", { ctrlKey: true });
    outside.mockClear();
    const field = root.querySelector<HTMLInputElement>("input[name=search]")!;
    field.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape", bubbles: true }));
    expect(panel(root)).toBeNull();
    expect(outside).not.toHaveBeenCalled();
  });
});
