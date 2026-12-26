// @vitest-environment jsdom
import { signal } from "@angular/core";
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { By } from "@angular/platform-browser";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { goToNextChunk } from "@codemirror/merge";
import { EditorView } from "@codemirror/view";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { Attention } from "../core/attention";
import { SpacesStore } from "../core/spaces-store";
import { tauri } from "../core/tauri.mock";
import { UI_STORAGE, type UiStorage } from "../core/ui-state";
import type { ChangeList, ChangedFile } from "./changes";
import { ChangesView } from "./changes-view";
import { DiffEditor } from "./diff-editor";
import type { GuideFile } from "./guide";
import { LineComments } from "./line-comments";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("@codemirror/merge", async (original) => {
  const real = await original<typeof import("@codemirror/merge")>();
  return { ...real, goToNextChunk: vi.fn(real.goToNextChunk) };
});

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
  // jsdom has no layout, which CodeMirror asks for when it measures a shown editor.
  Range.prototype.getClientRects = () => [] as unknown as DOMRectList;
});

function file(path: string): ChangedFile {
  return {
    path,
    old_path: null,
    status: "modified",
    additions: 1,
    deletions: 0,
    binary: false,
    staged: false,
    conflicted: false,
  };
}

const LIST: ChangeList = {
  base: "origin/release/next",
  scope: "base",
  from: "abc123",
  files: [file("src/a.ts"), file("src/b.ts")],
};

const GUIDE: GuideFile = {
  version: 1,
  sha: "2222222",
  source: "write-review-guide",
  summary: "Two steps.",
  steps: [
    {
      title: "First",
      text: "One.",
      refs: [{ file: "docs/gone.md" }, { file: "src/b.ts", line: 5 }],
    },
    {
      title: "Second",
      text: "Two.",
      refs: [{ file: "src/a.ts", line: 3 }, { file: "src/b.ts" }],
    },
  ],
};

const TEXT = "1\n2\n3\n4\n5\n6\n7\n8";

const storage: UiStorage = { getItem: () => null, setItem: () => {} };

type View = ComponentFixture<ChangesView>;

beforeEach(() => tauri.reset());
afterEach(() => {
  vi.clearAllMocks();
  TestBed.resetTestingModule();
  document.body.replaceChildren();
});

async function settle(f: View): Promise<void> {
  for (let i = 0; i < 3; i++) {
    f.detectChanges();
    await vi.dynamicImportSettled();
    await f.whenStable();
  }
  f.detectChanges();
}

async function render(): Promise<View> {
  tauri.answer("changes_list", () => structuredClone(LIST));
  tauri.answer("changes_file", () => ({ state: "text", old: "1", new: TEXT }));
  tauri.answer("changes_findings", () => null);
  tauri.answer("changes_guide", () => ({
    state: "ok",
    head: "2222222",
    stale: false,
    // As from the backend: every read is a new object.
    guide: structuredClone(GUIDE),
  }));
  TestBed.configureTestingModule({
    providers: [
      { provide: UI_STORAGE, useValue: storage },
      { provide: SpacesStore, useValue: { panes: signal(new Map()) } },
      { provide: Attention, useValue: new Attention() },
    ],
  });
  const f = TestBed.createComponent(ChangesView);
  f.componentRef.setInput("dir", "/repo");
  document.body.appendChild(f.nativeElement);
  await settle(f);
  return f;
}

const root = (f: View) => f.nativeElement as HTMLElement;

const button = (f: View, text: string) =>
  [...root(f).querySelectorAll<HTMLElement>("button")].find((b) => b.textContent!.trim() === text)!;

async function press(f: View, key: string, target = root(f), init: KeyboardEventInit = {}) {
  const event = new KeyboardEvent("keydown", { key, bubbles: true, cancelable: true, ...init });
  target.dispatchEvent(event);
  await settle(f);
  return event;
}

async function showGuide(): Promise<View> {
  const f = await render();
  button(f, "Guide").click();
  await settle(f);
  return f;
}

const current = (f: View) =>
  [...root(f).querySelectorAll("app-guide-panel [aria-current]")].map((e) => e.textContent!.trim());

/** The editor of the new side of the open diff. */
function newSide(f: View): EditorView {
  const all = root(f).querySelectorAll<HTMLElement>("app-diff-editor .cm-editor");
  return EditorView.findFromDOM(all[all.length - 1])!;
}

function cursorLine(f: View): number {
  const { state } = newSide(f);
  return state.doc.lineAt(state.selection.main.head).number;
}

const read = () =>
  tauri.invoke.mock.calls
    .filter(([command]) => command === "changes_file")
    .map(([, args]) => (args as { path: string }).path);

describe("walking the guide", () => {
  it("opens references in order across steps with n and p, clamped at both ends", async () => {
    const f = await showGuide();
    await press(f, "n");
    expect(current(f)).toEqual(["src/b.ts:5"]);
    expect(read().at(-1)).toBe("src/b.ts");
    expect(cursorLine(f)).toBe(5);
    await press(f, "p");
    expect(current(f)).toEqual(["src/b.ts:5"]);
    await press(f, "n");
    expect(current(f)).toEqual(["src/a.ts:3"]);
    expect(read().at(-1)).toBe("src/a.ts");
    expect(cursorLine(f)).toBe(3);
    await press(f, "n");
    await press(f, "n");
    expect(current(f)).toEqual(["src/b.ts"]);
    expect(cursorLine(f)).toBe(1);
    await press(f, "p");
    expect(current(f)).toEqual(["src/a.ts:3"]);
    expect(goToNextChunk).not.toHaveBeenCalled();
  });

  it("opens the first reference with p when none is current", async () => {
    const f = await showGuide();
    await press(f, "p");
    expect(current(f)).toEqual(["src/b.ts:5"]);
  });

  it("works from a row of the guide list, not from other buttons, fields or chords", async () => {
    const f = await showGuide();
    const other = button(f, "Refresh");
    await press(f, "n", other);
    for (const chord of [{ ctrlKey: true }, { metaKey: true }, { altKey: true }]) {
      await press(f, "n", root(f), chord);
    }
    const field = document.createElement("textarea");
    root(f).appendChild(field);
    expect((await press(f, "n", field)).defaultPrevented).toBe(false);
    const editable = document.createElement("div");
    editable.setAttribute("contenteditable", "true");
    root(f).appendChild(editable);
    expect((await press(f, "n", editable)).defaultPrevented).toBe(false);
    expect(current(f)).toEqual([]);
    const row = root(f).querySelector<HTMLElement>("app-guide-panel button:not([disabled])")!;
    await press(f, "n", row);
    expect(current(f)).toEqual(["src/b.ts:5"]);
  });

  it("jumps between changes while Files is shown", async () => {
    const f = await render();
    await press(f, "n");
    expect(goToNextChunk).toHaveBeenCalledTimes(1);
  });

  it("reveals the current reference again on a click", async () => {
    const f = await showGuide();
    button(f, "src/b.ts:5").click();
    await settle(f);
    expect(cursorLine(f)).toBe(5);
    newSide(f).dispatch({ selection: { anchor: 0 } });
    button(f, "src/b.ts:5").click();
    await settle(f);
    expect(cursorLine(f)).toBe(5);
  });

  it("keeps the cursor when the same guide is read again", async () => {
    const f = await showGuide();
    await press(f, "n");
    newSide(f).dispatch({ selection: { anchor: 0 } });
    button(f, "Refresh").click();
    await settle(f);
    expect(cursorLine(f)).toBe(1);
  });

  it("takes line comments on a file opened from the guide", async () => {
    const f = await showGuide();
    await press(f, "n");
    // jsdom has no layout, so a click on a gutter cannot tell its line.
    const editor = f.debugElement.query(By.directive(DiffEditor)).componentInstance as DiffEditor;
    editor.lineClicked("new", 5, false);
    await settle(f);
    const box = root(f).querySelector<HTMLTextAreaElement>(".cm-comment-draft textarea")!;
    box.value = "why?";
    box.dispatchEvent(new Event("input", { bubbles: true }));
    button(f, "Add comment").click();
    await settle(f);
    const pending = f.debugElement.injector.get(LineComments).pending();
    expect(pending).toMatchObject([{ path: "src/b.ts", side: "new", start: 5, end: 5 }]);
    expect(root(f).querySelector("app-comments-panel")!.textContent).toContain("src/b.ts");
  });
});
