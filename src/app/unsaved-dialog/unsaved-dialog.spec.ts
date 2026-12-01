// @vitest-environment jsdom
import { TestBed, getTestBed, type ComponentFixture } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { EditorDocuments } from "../core/editor-documents";
import { EditorTabs, previewTab } from "../core/editor-tabs";
import { QuitGuard } from "../core/quit-guard";
import { tauri } from "../core/tauri.mock";
import {
  dialogOf,
  expectFocusInside,
  focusOpener,
  press,
} from "../ui/dialog-shell/dialog-contract";
import { UnsavedDialog } from "./unsaved-dialog";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

beforeEach(() => {
  localStorage.clear();
  tauri.reset();
  TestBed.resetTestingModule();
  document.body.replaceChildren();
  tauri.answer("preview_read", () => ({ state: "text", text: "one", size: 3, hash: "h" }));
  tauri.answer("preview_write", () => ({ state: "saved", hash: "h2" }));
});

type Fixture = ComponentFixture<UnsavedDialog>;

async function settle(f: Fixture) {
  for (let i = 0; i < 3; i++) {
    f.detectChanges();
    await new Promise<void>((r) => queueMicrotask(r));
    await f.whenStable();
  }
  f.detectChanges();
}

/** The dialog host with the open preview tabs `paths`; `dirty` of them are edited. */
async function setup(paths = ["/r/a.txt"], dirty = paths) {
  const f = TestBed.createComponent(UnsavedDialog);
  document.body.append(f.nativeElement);
  const tabs = TestBed.inject(EditorTabs);
  const docs = TestBed.inject(EditorDocuments);
  for (const path of paths) {
    tabs.openPreview(path);
    await docs.read(path);
  }
  for (const path of dirty) docs.edit(path, "two", null);
  await settle(f);
  return { f, tabs, docs };
}

const root = (f: Fixture) => f.nativeElement as HTMLElement;
const asked = (f: Fixture) => root(f).querySelector("dialog") !== null;

async function answer(f: Fixture, choice: "cancel" | "discard" | "confirm") {
  root(f).querySelector<HTMLButtonElement>(`button.${choice}`)!.click();
  await settle(f);
}

const open = (tabs: EditorTabs, path = "/r/a.txt") => tabs.openIds().has(previewTab(path));

describe("UnsavedDialog", () => {
  it("closes a clean tab at once and forgets its buffer", async () => {
    const { f, tabs, docs } = await setup(["/r/a.txt"], []);
    tabs.close(previewTab("/r/a.txt"));
    expect(open(tabs)).toBe(false);
    expect(docs.document("/r/a.txt")).toBeUndefined();
    await settle(f);
    expect(asked(f)).toBe(false);
  });

  it("asks before a dirty tab closes and keeps the keyboard contract", async () => {
    const { f, tabs } = await setup();
    const opener = focusOpener();
    tabs.close(previewTab("/r/a.txt"));
    await settle(f);
    expect(open(tabs)).toBe(true);
    expectFocusInside(root(f));
    expect(dialogOf(root(f)).textContent).toContain("/r/a.txt");
    press("Escape");
    await settle(f);
    expect(asked(f)).toBe(false);
    expect(open(tabs)).toBe(true);
    expect(document.activeElement).toBe(opener);
  });

  it("Save writes the file, then closes the tab", async () => {
    const { f, tabs, docs } = await setup();
    tabs.close(previewTab("/r/a.txt"));
    await settle(f);
    await answer(f, "confirm");
    expect(tauri.calls("preview_write")).toEqual([
      { path: "/r/a.txt", text: "two", expectedHash: "h" },
    ]);
    expect(open(tabs)).toBe(false);
    expect(docs.document("/r/a.txt")).toBeUndefined();
  });

  it("Discard closes the tab without writing", async () => {
    const { f, tabs, docs } = await setup();
    tabs.close(previewTab("/r/a.txt"));
    await settle(f);
    await answer(f, "discard");
    expect(tauri.calls("preview_write")).toEqual([]);
    expect(open(tabs)).toBe(false);
    expect(docs.dirtyPaths()).toEqual([]);
  });

  it("Cancel keeps the tab and the changes", async () => {
    const { f, tabs, docs } = await setup();
    tabs.close(previewTab("/r/a.txt"));
    await settle(f);
    await answer(f, "cancel");
    expect(open(tabs)).toBe(true);
    expect(docs.dirtyPaths()).toEqual(["/r/a.txt"]);
  });

  it("keeps and shows the tab when Save finds a conflict", async () => {
    const { f, tabs, docs } = await setup(["/r/a.txt", "/r/b.txt"], ["/r/a.txt"]);
    tauri.answer("preview_write", () => ({ state: "conflict" }));
    tauri.answer("preview_read", () => ({ state: "text", text: "theirs", size: 6, hash: "t" }));
    tabs.close(previewTab("/r/a.txt"));
    await settle(f);
    await answer(f, "confirm");
    expect(open(tabs)).toBe(true);
    expect(tabs.activeId()).toBe(previewTab("/r/a.txt"));
    expect(docs.document("/r/a.txt")?.conflict?.text).toBe("theirs");
  });

  it("asks once for Close All Tabs and names every dirty file", async () => {
    const { f, tabs } = await setup(["/r/a.txt", "/r/b.txt", "/r/c.txt"], ["/r/a.txt", "/r/b.txt"]);
    tabs.closeAll();
    await settle(f);
    expect([...root(f).querySelectorAll("li")].map((li) => li.textContent!.trim())).toEqual([
      "/r/a.txt",
      "/r/b.txt",
    ]);
    expect(tabs.openIds().size).toBe(3);
    await answer(f, "discard");
    expect(tabs.openIds().size).toBe(0);
  });

  it("marks the dirty tabs and tells the backend about unsaved files", async () => {
    const { f, tabs, docs } = await setup();
    expect([...tabs.unsaved()]).toEqual([previewTab("/r/a.txt")]);
    expect(tauri.calls("set_unsaved").at(-1)).toEqual({ unsaved: true });
    await docs.save("/r/a.txt");
    await settle(f);
    expect([...tabs.unsaved()]).toEqual([]);
    expect(tauri.calls("set_unsaved").at(-1)).toEqual({ unsaved: false });
  });

  it.each([
    ["confirm", 1, 1],
    ["discard", 1, 0],
    ["cancel", 0, 0],
  ] as const)(
    "on a close of the app, %s quits %i time(s) after %i write(s)",
    async (choice, quits, writes) => {
      const { f } = await setup();
      tauri.emit("close-requested", null);
      await settle(f);
      await answer(f, choice);
      expect(tauri.calls("app_quit")).toHaveLength(quits);
      expect(tauri.calls("preview_write")).toHaveLength(writes);
    },
  );

  it("quits at once when nothing is unsaved any more", async () => {
    const { f } = await setup(["/r/a.txt"], []);
    tauri.emit("close-requested", null);
    await settle(f);
    expect(asked(f)).toBe(false);
    expect(tauri.calls("app_quit")).toHaveLength(1);
  });

  it("guards the actions that end the app and refuses a second question", async () => {
    const { f } = await setup();
    const guard = TestBed.inject(QuitGuard);
    const first = guard.confirm();
    await settle(f);
    expect(await guard.confirm()).toBe(false);
    await answer(f, "cancel");
    expect(await first).toBe(false);
  });
});
