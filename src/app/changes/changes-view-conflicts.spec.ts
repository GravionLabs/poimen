// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it, vi } from "vitest";
import { ConflictView, conflictCount } from "./conflict-view";

vi.mock("@tauri-apps/api/core", async () => ({
  invoke: (await import("../core/tauri.mock")).tauri.invoke,
}));
vi.mock("@tauri-apps/api/event", async () => ({
  listen: (await import("../core/tauri.mock")).tauri.listen,
}));

beforeAll(() => {
  // jsdom has no layout; CodeMirror measures text through ranges.
  const empty = {
    length: 0,
    item: () => null,
    [Symbol.iterator]: [][Symbol.iterator],
  };
  Range.prototype.getClientRects = () => empty as unknown as DOMRectList;
  Range.prototype.getBoundingClientRect = () => new DOMRect();
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

const block = (n: number) => `<<<<<<< HEAD\nmine${n}\n=======\ntheirs${n}\n>>>>>>> other\n`;

function mount(content: string, jump: unknown = null) {
  const fixture = TestBed.createComponent(ConflictView);
  fixture.componentInstance.content = content;
  // As the template binds it: content first, then the jump present at the first binding.
  fixture.componentInstance.jump = jump as never;
  fixture.detectChanges();
  return fixture;
}
const text = (el: HTMLElement, sel: string) => el.querySelector(sel)?.textContent?.trim();

describe("ConflictView", () => {
  it("counts and wraps through the conflicts", () => {
    const fixture = mount(`${block(1)}x\n${block(2)}y\n${block(3)}`);
    const el = fixture.nativeElement as HTMLElement;
    const count = () => text(el, "[data-testid=conflict-count]");
    expect(count()).toBe("1 of 3");
    (el.querySelector(".next") as HTMLElement).click();
    fixture.detectChanges();
    expect(count()).toBe("2 of 3");
    fixture.componentInstance.jump = { step: "next" } as never;
    fixture.componentInstance.jump = { step: "next" } as never;
    fixture.detectChanges();
    expect(count()).toBe("1 of 3");
    (el.querySelector(".prev") as HTMLElement).click();
    fixture.detectChanges();
    expect(count()).toBe("3 of 3");
  });

  it("keeps the same editor across steps", () => {
    const fixture = mount(`${block(1)}x\n${block(2)}`);
    const el = fixture.nativeElement as HTMLElement;
    const content = el.querySelector(".cm-content");
    expect(content).not.toBeNull();
    (el.querySelector(".next") as HTMLElement).click();
    fixture.detectChanges();
    TestBed.tick();
    expect(el.querySelector(".cm-content")).toBe(content);
    expect(el.querySelectorAll(".cm-editor").length).toBe(1);
  });

  it("ignores the jump present at mount", () => {
    const fixture = mount(`${block(1)}x\n${block(2)}`, { step: "previous" });
    expect(text(fixture.nativeElement, "[data-testid=conflict-count]")).toBe("1 of 2");
  });

  it("starts at the first conflict when the content changes", () => {
    const fixture = mount(`${block(1)}x\n${block(2)}x\n${block(3)}`);
    fixture.componentInstance.step(1);
    fixture.componentInstance.step(1);
    fixture.componentInstance.content = `${block(4)}x\n${block(5)}x\n${block(6)}`;
    fixture.detectChanges();
    expect(text(fixture.nativeElement, "[data-testid=conflict-count]")).toBe("1 of 3");
  });

  it("colors the parts and labels the markers", () => {
    const el = mount(block(1)).nativeElement as HTMLElement;
    expect(el.querySelectorAll(".cm-conflict-current").length).toBe(1);
    expect(el.querySelectorAll(".cm-conflict-incoming").length).toBe(1);
    expect(el.querySelectorAll(".cm-conflict-marker").length).toBe(3);
  });

  it("offers Stage when no markers are left", () => {
    const fixture = mount("resolved\n");
    const staged = vi.fn();
    fixture.componentInstance.staged.subscribe(staged);
    const el = fixture.nativeElement as HTMLElement;
    expect(text(el, "[data-testid=no-conflicts]")).toBe("No conflicts left");
    (el.querySelector(".stage-file") as HTMLElement).click();
    expect(staged).toHaveBeenCalledOnce();
  });

  it("formats the count", () => {
    expect(conflictCount(1, 5)).toBe("2 of 5");
  });
});
