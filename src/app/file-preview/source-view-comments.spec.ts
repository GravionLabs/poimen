// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { afterEach, beforeAll, describe, expect, it, vi } from "vitest";
import { SourceView } from "./source-view";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});
afterEach(() => TestBed.resetTestingModule());

describe("a comment on the source", () => {
  it("keeps its text and is saved on its new line after a line was inserted above", async () => {
    const f = TestBed.createComponent(SourceView);
    f.componentRef.setInput("text", "a\nb\n");
    f.componentRef.setInput("path", "/repo/a.ts");
    f.componentRef.setInput("commentable", true);
    f.detectChanges();
    const root = f.nativeElement as HTMLElement;
    const added: unknown[] = [];
    f.componentInstance.commentAdded.subscribe((c) => added.push(c));
    // jsdom has no layout: a mousedown on the line numbers is one on line 1.
    root
      .querySelector(".cm-lineNumbers .cm-gutterElement")!
      .dispatchEvent(new MouseEvent("mousedown", { bubbles: true, cancelable: true }));
    const box = () => root.querySelector<HTMLTextAreaElement>(".cm-comment-input")!;
    box().value = "why a?";
    box().dispatchEvent(new Event("input"));
    f.componentRef.setInput("text", "x\na\nb\n");
    f.detectChanges();
    await f.whenStable();
    expect(box().value).toBe("why a?");
    root.querySelector<HTMLButtonElement>(".cm-comment-save")!.click();
    expect(added).toMatchObject([{ start: 2, end: 2, quote: "a", text: "why a?" }]);
  });
});
