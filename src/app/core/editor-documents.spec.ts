// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorDocuments, isDirty } from "./editor-documents";
import { tauri } from "./tauri.mock";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("./tauri.mock")).tauri.invoke,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

beforeEach(() => {
  tauri.reset();
  TestBed.resetTestingModule();
});

const PATH = "/r/a.txt";
const disk = (text: string) => ({ state: "text", text, size: text.length, hash: `h:${text}` });

/** The service with the file read as `text`. */
async function open(text = "one\n") {
  tauri.answer("preview_read", () => disk(text));
  const docs = TestBed.inject(EditorDocuments);
  await docs.read(PATH);
  return docs;
}

async function change(docs: EditorDocuments, text: string) {
  tauri.answer("preview_read", () => disk(text));
  await docs.read(PATH);
}

const missing = () => {
  throw "The file does not exist";
};

/** A promise the test settles. */
function deferred<T>() {
  let resolve!: (value: T) => void;
  const promise = new Promise<T>((done) => (resolve = done));
  return { promise, resolve };
}

describe("EditorDocuments", () => {
  it("keeps the buffer with \\n line endings, clean until it is edited", async () => {
    const docs = await open("a\r\nb\r\n");
    expect(docs.document(PATH)?.text).toBe("a\nb\n");
    expect(docs.dirtyPaths()).toEqual([]);
    docs.edit(PATH, "a\nc\n", "history");
    expect(docs.dirtyPaths()).toEqual([PATH]);
    expect(docs.history(PATH)).toBe("history");
    docs.edit(PATH, "a\nb\n", "back");
    expect(docs.dirtyPaths()).toEqual([]);
  });

  it("saves over the loaded hash and rests on the new one", async () => {
    const docs = await open();
    tauri.answer("preview_write", () => ({ state: "saved", hash: "h2" }));
    docs.edit(PATH, "two\n", "history");
    expect(await docs.save(PATH)).toBe("saved");
    expect(tauri.calls("preview_write")).toEqual([
      { path: PATH, text: "two\n", expectedHash: "h:one\n" },
    ]);
    expect(docs.document(PATH)).toMatchObject({ saved: "two\n", hash: "h2", saving: false });
    // The history survives the save.
    expect(docs.history(PATH)).toBe("history");
  });

  it("writes nothing for a clean buffer", async () => {
    const docs = await open();
    expect(await docs.save(PATH)).toBe("saved");
    expect(tauri.calls("preview_write")).toEqual([]);
  });

  it("keeps the buffer dirty with the reason when the save fails", async () => {
    const docs = await open();
    tauri.answer("preview_write", () => {
      throw "The file is outside the open spaces";
    });
    docs.edit(PATH, "two\n", null);
    expect(await docs.save(PATH)).toBe("failed");
    expect(docs.document(PATH)).toMatchObject({
      text: "two\n",
      error: "The file is outside the open spaces",
      saving: false,
    });
    expect(docs.dirtyPaths()).toEqual([PATH]);
  });

  it("turns a refused write into a conflict with the disk version", async () => {
    const docs = await open();
    docs.edit(PATH, "mine\n", null);
    tauri.answer("preview_write", () => ({ state: "conflict" }));
    tauri.answer("preview_read", () => disk("theirs\n"));
    expect(await docs.save(PATH)).toBe("conflict");
    expect(docs.document(PATH)).toMatchObject({
      text: "mine\n",
      conflict: { kind: "changed", text: "theirs\n" },
    });
    // While the choice is open nothing is written.
    expect(await docs.save(PATH)).toBe("conflict");
    expect(tauri.calls("preview_write")).toHaveLength(1);
  });

  it("takes a change on disk into a clean buffer", async () => {
    const docs = await open();
    await change(docs, "two\n");
    expect(docs.document(PATH)).toMatchObject({ text: "two\n", saved: "two\n", conflict: null });
  });

  it("asks when the file changes under a dirty buffer, again for a further change", async () => {
    const docs = await open();
    docs.edit(PATH, "mine\n", null);
    await change(docs, "theirs\n");
    docs.keepMine(PATH);
    expect(docs.document(PATH)).toMatchObject({
      text: "mine\n",
      saved: "theirs\n",
      hash: "h:theirs\n",
      conflict: null,
    });
    expect(docs.dirtyPaths()).toEqual([PATH]);
    await change(docs, "again\n");
    expect(docs.document(PATH)?.conflict?.text).toBe("again\n");
  });

  it("reloads the disk version over a dirty buffer on request", async () => {
    const docs = await open();
    docs.edit(PATH, "mine\n", null);
    await change(docs, "theirs\n");
    docs.reload(PATH);
    expect(docs.document(PATH)).toMatchObject({
      text: "theirs\n",
      hash: "h:theirs\n",
      conflict: null,
    });
    expect(docs.dirtyPaths()).toEqual([]);
  });

  it("is clean when the disk holds the buffer, and drops a conflict when the disk goes back", async () => {
    const docs = await open();
    docs.edit(PATH, "mine\n", null);
    await change(docs, "theirs\n");
    await change(docs, "one\n");
    expect(docs.document(PATH)?.conflict).toBeNull();
    await change(docs, "mine\n");
    expect(isDirty(docs.document(PATH)!)).toBe(false);
  });

  it("keeps a dirty buffer of a deleted file and only creates it again after Keep mine", async () => {
    const docs = await open();
    docs.edit(PATH, "mine\n", null);
    tauri.answer("preview_read", missing);
    await expect(docs.read(PATH)).rejects.toBe("The file does not exist");
    expect(docs.document(PATH)?.conflict).toMatchObject({ kind: "deleted", text: null });
    expect(await docs.save(PATH)).toBe("conflict");
    docs.keepMine(PATH);
    await expect(docs.read(PATH)).rejects.toBeDefined();
    expect(docs.document(PATH)?.conflict).toBeNull();
    tauri.answer("preview_write", () => ({ state: "saved", hash: "new" }));
    expect(await docs.save(PATH)).toBe("saved");
    expect(tauri.calls("preview_write")).toEqual([
      { path: PATH, text: "mine\n", expectedHash: null },
    ]);
  });

  it("forgets a buffer whose file is no longer text when the user reloads", async () => {
    const docs = await open();
    docs.edit(PATH, "mine\n", null);
    tauri.answer("preview_read", () => ({ state: "binary", size: 3 }));
    await docs.read(PATH);
    expect(docs.document(PATH)?.conflict?.kind).toBe("unreadable");
    docs.reload(PATH);
    expect(docs.document(PATH)).toBeUndefined();
  });

  it("takes neither its own text read during a save nor a read the save crossed", async () => {
    const docs = await open();
    docs.edit(PATH, "two\n", null);
    const write = deferred<unknown>();
    tauri.answer("preview_write", () => write.promise);
    const saved = docs.save(PATH);
    docs.edit(PATH, "three\n", null);
    await change(docs, "two\n");
    expect(docs.document(PATH)?.conflict).toBeNull();

    // A read that started before the write ended answers with the old text: it is repeated.
    const stale = deferred<unknown>();
    const answers = [stale.promise, Promise.resolve({ ...disk("two\n"), hash: "h2" })];
    tauri.answer("preview_read", () => answers.shift());
    const read = docs.read(PATH);
    write.resolve({ state: "saved", hash: "h2" });
    await saved;
    stale.resolve(disk("one\n"));
    await read;
    expect(docs.document(PATH)).toMatchObject({
      text: "three\n",
      saved: "two\n",
      hash: "h2",
      conflict: null,
    });
  });

  it("drops an answer that a newer read replaced", async () => {
    const docs = await open();
    const slow = deferred<unknown>();
    const answers = [slow.promise, Promise.resolve(disk("new\n"))];
    tauri.answer("preview_read", () => answers.shift());
    const first = docs.read(PATH);
    await docs.read(PATH);
    slow.resolve(disk("old\n"));
    expect(await first).toBeNull();
    expect(docs.document(PATH)?.text).toBe("new\n");
  });

  it("forgets the buffer and its history when it is dropped", async () => {
    const docs = await open();
    docs.edit(PATH, "mine\n", "history");
    docs.drop(PATH);
    expect(docs.document(PATH)).toBeUndefined();
    expect(docs.history(PATH)).toBeUndefined();
    expect(docs.dirtyPaths()).toEqual([]);
  });
});
