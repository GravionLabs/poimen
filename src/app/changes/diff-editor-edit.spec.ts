// @vitest-environment jsdom
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { EditorView } from "@codemirror/view";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorDocuments } from "../core/editor-documents";
import { tauri } from "../core/tauri.mock";
import { setDraft } from "./comment-extension";
import { DiffEditor } from "./diff-editor";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const FILE = "/r/a.ts";
let onDisk = "a\nb\nc\n";

beforeEach(() => {
  // jsdom has no layout: the merge view's spacer measuring has nothing to measure.
  vi.stubGlobal("requestAnimationFrame", () => 0);
  tauri.reset();
  TestBed.resetTestingModule();
  onDisk = "a\nb\nc\n";
  tauri.answer("preview_read", () => ({
    state: "text",
    text: onDisk,
    size: onDisk.length,
    hash: `h:${onDisk}`,
  }));
  tauri.answer("preview_write", (args) => {
    if (args?.["expectedHash"] !== `h:${onDisk}`) return { state: "conflict" };
    onDisk = args["text"] as string;
    return { state: "saved", hash: `h:${onDisk}` };
  });
});

async function settle(f: ComponentFixture<DiffEditor>) {
  for (let i = 0; i < 3; i++) {
    f.detectChanges();
    await new Promise<void>((r) => queueMicrotask(r));
    await f.whenStable();
  }
  f.detectChanges();
}

async function render(editPath: string | null = FILE, layout: "split" | "inline" = "split") {
  const f = TestBed.createComponent(DiffEditor);
  f.componentRef.setInput("old", "a\nb\nc\n");
  f.componentRef.setInput("new", "a\nB\nc\n");
  f.componentRef.setInput("path", "a.ts");
  f.componentRef.setInput("repoDir", "/r");
  f.componentRef.setInput("editPath", editPath);
  f.componentRef.setInput("layout", layout);
  onDisk = "a\nB\nc\n";
  document.body.append(f.nativeElement);
  await settle(f);
  const root = f.nativeElement as HTMLElement;
  const contents = root.querySelectorAll<HTMLElement>(".cm-content");
  const view = EditorView.findFromDOM(contents[contents.length - 1]!)!;
  return { f, root, view, docs: TestBed.inject(EditorDocuments) };
}

describe("editing the new side of the diff", () => {
  it("writes an edit to the shared buffer and shows the dirty mark", async () => {
    const { f, root, view, docs } = await render();
    view.dispatch({ changes: { from: 0, insert: "x" } });
    await settle(f);
    expect(docs.document(FILE)?.text).toBe("xa\nB\nc\n");
    expect(docs.dirtyPaths()).toEqual([FILE]);
    expect(root.querySelector("[data-testid=dirty]")).not.toBeNull();
  });

  it("updates the diff while typing", async () => {
    const { f, root, view } = await render();
    expect(root.querySelectorAll(".cm-changedLine, .cm-insertedLine").length).toBeGreaterThan(0);
    view.dispatch({
      changes: { from: 0, to: view.state.doc.length, insert: "a\nb\nc\n" },
    });
    await settle(f);
    expect(root.querySelector(".cm-changedLine")).toBeNull();
  });

  it("follows an edit of the same buffer made elsewhere", async () => {
    const { f, view, docs } = await render();
    docs.edit(FILE, "a\nB\nc\nd\n", undefined);
    await settle(f);
    expect(view.state.doc.toString()).toBe("a\nB\nc\nd\n");
  });

  it("saves through EditorDocuments", async () => {
    const { f, root, view, docs } = await render();
    view.dispatch({ changes: { from: 0, insert: "x" } });
    await settle(f);
    root.querySelector<HTMLButtonElement>("button.save")!.click();
    await settle(f);
    expect(tauri.calls("preview_write")).toHaveLength(1);
    expect(onDisk).toBe("xa\nB\nc\n");
    expect(docs.dirtyPaths()).toEqual([]);
    expect(root.querySelector("[data-testid=dirty]")).toBeNull();
  });

  it("is held by the Changes tab, so closing it asks about the unsaved edit", async () => {
    const { f, view, docs } = await render();
    view.dispatch({ changes: { from: 0, insert: "x" } });
    await settle(f);
    expect(docs.heldBy("changes:/r")).toEqual([FILE]);
    f.destroy();
    expect(docs.heldBy("changes:/r")).toEqual([FILE]);
  });

  it("is read-only without an edit path", async () => {
    const { f, root, view, docs } = await render(null);
    view.dispatch({ changes: { from: 0, insert: "x" } });
    await settle(f);
    expect(docs.document(FILE)).toBeUndefined();
    expect(root.querySelector("[data-testid=dirty]")).toBeNull();
    expect(view.state.readOnly).toBe(true);
  });

  it("is read-only while another view writes the buffer", async () => {
    const { f, view, docs } = await render();
    docs.claim(FILE, "preview:/r/a.ts");
    await settle(f);
    expect(view.state.readOnly).toBe(true);
  });

  it("edits inline too", async () => {
    const { f, view, docs } = await render(FILE, "inline");
    view.dispatch({ changes: { from: 0, insert: "x" } });
    await settle(f);
    expect(docs.document(FILE)?.text).toContain("xa");
  });

  it("keeps a comment on its text when a line is inserted above", async () => {
    const { f, root, view } = await render();
    f.componentRef.setInput("comments", [
      { id: "1", side: "new", start: 2, end: 2, text: "note", path: "a.ts" },
    ]);
    await settle(f);
    // The line the box sits below, and the lines marked as commented.
    const state = () => {
      const box = root.querySelector(".cm-comment-box")!;
      return {
        above: box.closest(".cm-widgetBuffer, .cm-line, .cm-content > *")?.previousElementSibling
          ?.textContent,
        marked: [...root.querySelectorAll(".cm-commented-line")].map((e) => e.textContent),
      };
    };
    expect(state().marked).toEqual(["B"]);
    view.dispatch({ changes: { from: 0, insert: "x\ny\n" } });
    await settle(f);
    // Decorated again from the lines the editor holds, not from what was mapped on the screen.
    view.dispatch({ effects: setDraft.of(null) });
    await settle(f);
    expect(state().marked).toEqual(["B"]);
    expect(state().above).toBe("B");
  });

  it("keeps a comment on its text when the comments input is pushed again after an edit", async () => {
    const { f, root, view } = await render();
    const comments = () => [
      {
        id: "1",
        side: "new" as const,
        start: 2,
        end: 2,
        text: "note",
        path: "a.ts",
      },
    ];
    f.componentRef.setInput("comments", comments());
    await settle(f);
    view.dispatch({ changes: { from: 0, insert: "x\ny\n" } });
    await settle(f);
    // A new array with the stored line numbers, as the parent passes it.
    f.componentRef.setInput("comments", comments());
    await settle(f);
    const marked = () => [...root.querySelectorAll(".cm-commented-line")].map((e) => e.textContent);
    expect(marked()).toEqual(["B"]);
  });

  it("gives the buffer back once its edit is saved, so another view can edit the file", async () => {
    const { f, root, view, docs } = await render();
    view.dispatch({ changes: { from: 0, insert: "x" } });
    await settle(f);
    expect(docs.document(FILE)?.writer).toBe("changes:/r");
    root.querySelector<HTMLButtonElement>("button.save")!.click();
    await settle(f);
    expect(docs.document(FILE)?.writer).toBeNull();
    // The next edit in the diff takes it again.
    view.dispatch({ changes: { from: 0, insert: "y" } });
    await settle(f);
    expect(docs.document(FILE)?.writer).toBe("changes:/r");
  });

  it("gives the buffer back when the editor goes with a clean buffer", async () => {
    const { f, view, docs } = await render();
    view.dispatch({ changes: { from: 0, insert: "x" } });
    await settle(f);
    view.dispatch({ changes: { from: 0, to: 1 } });
    // Destroyed before the effect that releases a clean buffer ran.
    f.destroy();
    expect(docs.document(FILE)?.writer).toBeNull();
    expect(docs.heldBy("changes:/r")).toEqual([]);
  });

  it("keeps comments and findings on their text after a save and a new read", async () => {
    const { f, root, view } = await render();
    let stored = [{ id: "1", side: "new" as const, start: 2, end: 2, text: "note", path: "a.ts" }];
    f.componentRef.setInput("comments", stored);
    f.componentRef.setInput("findings", [
      { id: "f", start: 2, end: 2, severity: "note", title: "t", why: "w", added: false },
    ]);
    f.componentInstance.commentsMoved.subscribe((moves) => {
      stored = stored.map((c) => ({ ...c, ...moves.find((m) => m.id === c.id) }));
    });
    await settle(f);
    view.dispatch({ changes: { from: 0, insert: "x\ny\n" } });
    await settle(f);
    root.querySelector<HTMLButtonElement>("button.save")!.click();
    await settle(f);
    // Refresh: the Changes tab reads the saved file, the parent passes the moved comments.
    f.componentRef.setInput("new", onDisk);
    await settle(f);
    expect(stored[0]).toMatchObject({ start: 4, end: 4 });
    f.componentRef.setInput("comments", stored);
    await settle(f);
    const marked = (selector: string) =>
      [...root.querySelectorAll(selector)].map((e) => e.textContent);
    expect(marked(".cm-commented-line")).toEqual(["B"]);
    expect(marked(".cm-finding-line")).toEqual(["B"]);
  });

  const draftBox = (root: HTMLElement) =>
    root.querySelector<HTMLTextAreaElement>(".cm-comment-input");

  function typeDraft(f: ComponentFixture<DiffEditor>, root: HTMLElement) {
    f.componentInstance.lineClicked("new", 2, false);
    const box = draftBox(root)!;
    box.value = "why B?";
    box.dispatchEvent(new Event("input"));
  }

  it("keeps the typed comment when a line is inserted above, and saves its new lines", async () => {
    const { f, root, docs } = await render();
    const added: unknown[] = [];
    f.componentInstance.commentAdded.subscribe((c) => added.push(c));
    typeDraft(f, root);
    docs.edit(FILE, "x\na\nB\nc\n", undefined);
    await settle(f);
    expect(draftBox(root)?.value).toBe("why B?");
    expect(draftBox(root)?.placeholder).toBe("Comment on line 3");
    root.querySelector<HTMLButtonElement>(".cm-comment-save")!.click();
    expect(added).toMatchObject([{ quote: "B", text: "why B?" }]);
  });

  it("keeps the typed comment when Shift-click extends the range", async () => {
    const { f, root } = await render();
    typeDraft(f, root);
    f.componentInstance.lineClicked("new", 3, true);
    expect(draftBox(root)?.value).toBe("why B?");
    expect(draftBox(root)?.placeholder).toBe("Comment on lines 2-3");
  });

  it("keeps the typed comment when a read-only diff is read again", async () => {
    const { f, root } = await render(null);
    typeDraft(f, root);
    f.componentRef.setInput("new", "x\na\nB\nc\n");
    await settle(f);
    expect(draftBox(root)?.value).toBe("why B?");
    expect(draftBox(root)?.placeholder).toBe("Comment on line 3");
  });

  it("keeps the typed comment when the layout changes or the editor is built anew", async () => {
    const first = await render(null);
    typeDraft(first.f, first.root);
    first.f.componentRef.setInput("layout", "inline");
    await settle(first.f);
    expect(draftBox(first.root)?.value).toBe("why B?");
    first.f.destroy();
    const second = await render(null);
    expect(draftBox(second.root)?.value).toBe("why B?");
  });

  it("forgets a cancelled comment", async () => {
    const { f, root } = await render(null);
    typeDraft(f, root);
    root.querySelector<HTMLButtonElement>(".cm-comment-cancel")!.click();
    f.componentRef.setInput("layout", "inline");
    await settle(f);
    expect(draftBox(root)).toBeNull();
  });
});
