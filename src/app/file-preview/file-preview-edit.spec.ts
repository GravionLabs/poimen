// @vitest-environment jsdom
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { redo, undo } from "@codemirror/commands";
import { EditorView } from "@codemirror/view";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorDocuments } from "../core/editor-documents";
import { tauri } from "../core/tauri.mock";
import { FilePreview } from "./file-preview";
import { replacement } from "../changes/replacement";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));
vi.mock("@tauri-apps/plugin-opener", () => ({ openUrl: vi.fn() }));
vi.mock("@tauri-apps/plugin-dialog", () => ({ open: vi.fn() }));
vi.mock("../github/markdown-diagrams", () => ({ renderDiagrams: vi.fn() }));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

/** What the file holds. */
let onDisk = "one\n";

beforeEach(() => {
  tauri.reset();
  TestBed.resetTestingModule();
  onDisk = "one\n";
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

type Fixture = ComponentFixture<FilePreview>;

async function settle(f: Fixture) {
  for (let i = 0; i < 3; i++) {
    f.detectChanges();
    await new Promise<void>((r) => queueMicrotask(r));
    await f.whenStable();
  }
  f.detectChanges();
}

async function render(path = "/r/a.txt") {
  const f = TestBed.createComponent(FilePreview);
  f.componentRef.setInput("path", path);
  document.body.append(f.nativeElement);
  await settle(f);
  return f;
}

const find = <T extends Element = HTMLElement>(f: Fixture, selector: string) =>
  (f.nativeElement as HTMLElement).querySelector<T>(selector);

async function press(f: Fixture, selector: string) {
  const button = find<HTMLButtonElement>(f, selector);
  if (!button) throw new Error(`no ${selector}`);
  button.click();
  await settle(f);
}

/** The editor of the source view (it loads lazily). */
async function editor(f: Fixture, selector = "app-source-view .cm-editor") {
  return vi.waitFor(() => {
    f.detectChanges();
    const element = find(f, selector);
    if (!element) throw new Error("no editor yet");
    return EditorView.findFromDOM(element)!;
  });
}

/** Types `text` at the end of the document. */
async function type(f: Fixture, text: string) {
  const view = await editor(f);
  view.dispatch({ changes: { from: view.state.doc.length, insert: text }, userEvent: "input" });
  await settle(f);
}

async function change(f: Fixture, text: string) {
  onDisk = text;
  tauri.emit("file-preview", { path: "/r/a.txt" });
  await settle(f);
}

async function shown(f: Fixture, text: string) {
  const view = await editor(f);
  await vi.waitFor(() => {
    f.detectChanges();
    expect(view.state.doc.toString()).toBe(text);
  });
}

const save = (f: Fixture) => find<HTMLButtonElement>(f, "button.save");
const dirty = () => TestBed.inject(EditorDocuments).dirtyPaths();

describe("editing in the preview tab", () => {
  it("is read-only until Edit is on", async () => {
    const f = await render();
    const view = await editor(f);
    expect(view.state.readOnly).toBe(true);
    expect(save(f)).toBeNull();
    await press(f, "button.edit");
    expect(view.state.readOnly).toBe(false);
    expect(find(f, "button.edit")!.getAttribute("aria-pressed")).toBe("true");
    expect(save(f)!.disabled).toBe(true);
    await press(f, "button.edit");
    expect(view.state.readOnly).toBe(true);
  });

  it("marks the buffer dirty and saves it with the button", async () => {
    const f = await render();
    await press(f, "button.edit");
    await type(f, "two\n");
    expect(dirty()).toEqual(["/r/a.txt"]);
    expect(save(f)!.disabled).toBe(false);
    await press(f, "button.save");
    expect(onDisk).toBe("one\ntwo\n");
    expect(dirty()).toEqual([]);
    expect(save(f)!.disabled).toBe(true);
  });

  it.each([{ ctrlKey: true }, { metaKey: true }])("saves with the S key and %o", async (keys) => {
    const f = await render();
    await press(f, "button.edit");
    await type(f, "two\n");
    const event = new KeyboardEvent("keydown", {
      key: "s",
      bubbles: true,
      cancelable: true,
      ...keys,
    });
    (await editor(f)).contentDOM.dispatchEvent(event);
    await settle(f);
    expect(event.defaultPrevented).toBe(true);
    expect(onDisk).toBe("one\ntwo\n");
  });

  it("keeps the undo history over a save and over leaving the tab", async () => {
    const first = await render();
    await press(first, "button.edit");
    await type(first, "two\n");
    await press(first, "button.save");
    first.destroy();
    const f = await render();
    const view = await editor(f);
    await shown(f, "one\ntwo\n");
    expect(view.state.readOnly).toBe(false);
    undo(view);
    await settle(f);
    expect(view.state.doc.toString()).toBe("one\n");
    expect(dirty()).toEqual(["/r/a.txt"]);
    redo(view);
    await settle(f);
    expect(dirty()).toEqual([]);
  });

  it("takes a change on disk into a clean buffer as a step of the history", async () => {
    const f = await render();
    await press(f, "button.edit");
    await shown(f, "one\n");
    await change(f, "theirs\n");
    await shown(f, "theirs\n");
    expect(find(f, ".conflict")).toBeNull();
    undo(await editor(f));
    await settle(f);
    expect((await editor(f)).state.doc.toString()).toBe("one\n");
    expect(dirty()).toEqual(["/r/a.txt"]);
  });

  /** A dirty buffer `one mine` over a file that became `theirs`. */
  async function conflicted() {
    const f = await render();
    await press(f, "button.edit");
    await type(f, "mine\n");
    await change(f, "theirs\n");
    expect(find(f, ".conflict")!.textContent).toContain("changed on disk");
    expect(save(f)!.disabled).toBe(true);
    await shown(f, "one\nmine\n");
    return f;
  }

  it("Reload takes the disk version, and undo brings the buffer back", async () => {
    const f = await conflicted();
    await press(f, ".conflict button.reload");
    await shown(f, "theirs\n");
    expect(find(f, ".conflict")).toBeNull();
    expect(dirty()).toEqual([]);
    undo(await editor(f));
    await settle(f);
    expect((await editor(f)).state.doc.toString()).toBe("one\nmine\n");
  });

  it("Keep mine stays dirty and the next save replaces the disk version", async () => {
    const f = await conflicted();
    await press(f, ".conflict button.keep-mine");
    expect(find(f, ".conflict")).toBeNull();
    expect(onDisk).toBe("theirs\n");
    await press(f, "button.save");
    expect(onDisk).toBe("one\nmine\n");
  });

  it("Compare shows the disk version against the buffer and leaves the choice open", async () => {
    const f = await conflicted();
    await press(f, ".conflict button.compare");
    const merge = await vi.waitFor(() => {
      f.detectChanges();
      const sides = (f.nativeElement as HTMLElement).querySelectorAll<HTMLElement>(
        "app-diff-editor .cm-editor",
      );
      if (sides.length !== 2) throw new Error("no merge view yet");
      return [...sides].map((side) => EditorView.findFromDOM(side)!.state.doc.toString());
    });
    expect(merge).toEqual(["theirs\n", "one\nmine\n"]);
    expect(find(f, ".conflict")).not.toBeNull();
    expect(tauri.calls("preview_write")).toEqual([]);
    await press(f, ".conflict button.compare");
    await shown(f, "one\nmine\n");
  });

  it("raises the conflict when a save finds another version", async () => {
    const f = await render();
    await press(f, "button.edit");
    await type(f, "mine\n");
    onDisk = "theirs\n";
    await press(f, "button.save");
    await vi.waitFor(() => {
      f.detectChanges();
      expect(find(f, ".conflict")).not.toBeNull();
    });
    expect(onDisk).toBe("theirs\n");
  });

  it("keeps a dirty buffer visible when the file is deleted", async () => {
    const f = await render();
    await press(f, "button.edit");
    await type(f, "mine\n");
    tauri.answer("preview_read", () => {
      throw "The file does not exist";
    });
    tauri.emit("file-preview", { path: "/r/a.txt" });
    await settle(f);
    expect(find(f, ".conflict")!.textContent).toContain("deleted");
    expect(find(f, ".conflict button.compare")).toBeNull();
    await shown(f, "one\nmine\n");
  });

  it("shows the text again after a save created the deleted file", async () => {
    const f = await render();
    await press(f, "button.edit");
    await type(f, "mine\n");
    const read = () => ({ state: "text", text: onDisk, size: onDisk.length, hash: `h:${onDisk}` });
    tauri.answer("preview_read", () => {
      throw "The file does not exist";
    });
    tauri.emit("file-preview", { path: "/r/a.txt" });
    await settle(f);
    await press(f, ".conflict button.keep-mine");
    tauri.answer("preview_write", (args) => {
      onDisk = args!["text"] as string;
      tauri.answer("preview_read", read);
      return { state: "saved", hash: `h:${onDisk}` };
    });
    await press(f, "button.save");
    expect(onDisk).toBe("one\nmine\n");
    expect(find(f, ".problem")).toBeNull();
    await shown(f, "one\nmine\n");
  });

  it("says why a save was refused", async () => {
    const f = await render();
    await press(f, "button.edit");
    await type(f, "mine\n");
    tauri.answer("preview_write", () => {
      throw "The file is outside the open spaces";
    });
    await press(f, "button.save");
    expect(find(f, ".save-error")!.textContent).toContain("outside the open spaces");
    expect(dirty()).toEqual(["/r/a.txt"]);
  });

  it("edits Markdown in the source and renders the buffer", async () => {
    onDisk = "# One\n";
    const f = await render("/r/PLAN.md");
    expect(find(f, "app-source-view")).toBeNull();
    await press(f, "button.edit");
    expect(find(f, '[data-testid="rendered"]')).toBeNull();
    await type(f, "\n## Two\n");
    f.componentInstance["view"].set("rendered");
    await settle(f);
    expect(find(f, '[data-testid="rendered"] h2')!.textContent).toBe("Two");
    // Edit from the rendered text goes back to the source.
    await press(f, "button.edit");
    expect((await editor(f)).state.readOnly).toBe(false);
  });

  it.each([
    { state: "binary", size: 3 },
    { state: "too_large", size: 2, limit: 1 },
    { state: "image", mime: "image/png", data: "", size: 0 },
  ])("offers no editing for a $state file", async (data) => {
    tauri.answer("preview_read", () => data);
    const f = await render();
    expect(find(f, "button.edit")).toBeNull();
    expect(save(f)).toBeNull();
  });
});

describe("replacement", () => {
  it.each([
    ["abc", "abXc", { from: 2, to: 2, insert: "X" }],
    ["abc", "ac", { from: 1, to: 2, insert: "" }],
    ["aaa", "aa", { from: 2, to: 3, insert: "" }],
    ["", "ab", { from: 0, to: 0, insert: "ab" }],
    ["same", "same", { from: 4, to: 4, insert: "" }],
  ])("changes only what differs: %j to %j", (from, to, expected) => {
    expect(replacement(from, to)).toEqual(expected);
  });
});
