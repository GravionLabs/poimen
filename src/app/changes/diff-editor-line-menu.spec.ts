// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";
import { tauri } from "../core/tauri.mock";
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
beforeEach(() => {
  tauri.reset();
  tauri.answer("remote_source", () => ({
    base: "https://github.com/o/r",
    sha: "abc",
    path: "src/a.ts",
    text: "a\nb\nc",
  }));
});
afterEach(() => TestBed.resetTestingModule());

async function open() {
  const f = TestBed.createComponent(DiffEditor);
  f.componentRef.setInput("old", "a\nb\nc");
  f.componentRef.setInput("new", "a\nb\nc\nlocal");
  f.componentRef.setInput("path", "src/a.ts");
  f.componentRef.setInput("repoDir", "/repo");
  f.detectChanges();
  const root = f.nativeElement as HTMLElement;
  const numbers = root.querySelectorAll<HTMLElement>(".cm-lineNumbers");
  const element = numbers[numbers.length - 1].querySelectorAll<HTMLElement>(".cm-gutterElement")[0];
  element.dispatchEvent(new MouseEvent("contextmenu", { bubbles: true, cancelable: true }));
  await vi.waitFor(() => expect(tauri.calls("remote_source")).toHaveLength(1));
  await f.whenStable();
  f.detectChanges();
  return { f, root };
}

const item = (root: HTMLElement, id: string) =>
  root.querySelector<HTMLButtonElement>(`[data-testid="line-copy-${id}"]`)!;

describe("the menu on a line number of the diff", () => {
  it("offers the three copies and reads the upstream of the file", async () => {
    const { root } = await open();
    expect(tauri.calls("remote_source")).toEqual([{ dir: "/repo", path: "src/a.ts" }]);
    expect(item(root, "path")).not.toBeNull();
    expect(item(root, "relative")).not.toBeNull();
    expect(item(root, "remote")).not.toBeNull();
  });

  it("copies the path with the line", async () => {
    const write = vi.fn(() => Promise.resolve());
    vi.stubGlobal("navigator", { clipboard: { writeText: write } });
    const { f, root } = await open();
    item(root, "path").click();
    f.detectChanges();
    expect(write).toHaveBeenCalledWith("/repo/src/a.ts:1");
    vi.unstubAllGlobals();
  });

  it("copies the remote URL of lines that are pushed", async () => {
    const write = vi.fn(() => Promise.resolve());
    vi.stubGlobal("navigator", { clipboard: { writeText: write } });
    const { root } = await open();
    item(root, "remote").click();
    expect(write).toHaveBeenCalledWith("https://github.com/o/r/blob/abc/src/a.ts#L1");
    vi.unstubAllGlobals();
  });
});

describe("the gutter of the diff", () => {
  const gutterElement = (root: HTMLElement) => {
    const numbers = root.querySelectorAll<HTMLElement>(".cm-lineNumbers");
    return numbers[numbers.length - 1].querySelectorAll<HTMLElement>(".cm-gutterElement")[0];
  };

  it("opens no comment draft on a right click, only the menu", async () => {
    const { root } = await open();
    const el = gutterElement(root);
    el.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 2 }));
    expect(root.querySelector(".cm-comment-draft")).toBeNull();
    el.dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true, button: 0 }));
    expect(root.querySelector(".cm-comment-draft")).not.toBeNull();
  });
});
