// @vitest-environment jsdom
import { readFileSync } from "node:fs";
import { Component, signal } from "@angular/core";
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, describe, expect, it } from "vitest";
import { SplitLayout, paneSizes } from "./split-layout";

@Component({
  imports: [SplitLayout],
  template: `
    <app-split-layout
      [direction]="direction()"
      [count]="2"
      [sizes]="sizes"
      (sizesChange)="resized($event)"
    >
      <ng-template #pane let-i
        ><span class="content">{{ i }}</span></ng-template
      >
    </app-split-layout>
  `,
})
class Host {
  readonly direction = signal<"row" | "column">("row");
  sizes = [0.5, 0.5];
  readonly log: number[][] = [];

  resized(sizes: number[]): void {
    this.log.push(sizes);
    this.sizes = sizes;
  }
}

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting(), {
    errorOnUnknownElements: true,
  });
});

function setup(sizes = [0.5, 0.5], direction: "row" | "column" = "row") {
  TestBed.resetTestingModule();
  TestBed.overrideComponent(SplitLayout, {
    set: {
      templateUrl: undefined,
      styleUrl: undefined,
      template: readFileSync("src/app/ui/split-layout/split-layout.html", "utf8"),
    },
  });
  const fixture = TestBed.createComponent(Host);
  fixture.componentInstance.sizes = sizes;
  fixture.componentInstance.direction.set(direction);
  fixture.detectChanges();
  const el = fixture.nativeElement as HTMLElement;
  const gutter = el.querySelector<HTMLElement>("hx-splitter")!;
  const last = () => fixture.componentInstance.log.at(-1)?.[0];
  const key = (k: string, shiftKey = false) => {
    gutter.dispatchEvent(new KeyboardEvent("keydown", { key: k, shiftKey, bubbles: true }));
    fixture.changeDetectorRef.markForCheck();
    fixture.detectChanges();
    return last();
  };
  // The splitter captures the pointer: 1 is the mouse, the only one jsdom counts as active.
  const pointer = (type: string, at: number) =>
    gutter.dispatchEvent(
      new PointerEvent(type, { pointerId: 1, clientX: at, clientY: at, bubbles: true }),
    );
  const flip = (to: "row" | "column") => {
    fixture.componentInstance.direction.set(to);
    fixture.detectChanges();
  };
  return { el, gutter, key, pointer, flip, last, log: fixture.componentInstance.log };
}

describe("paneSizes", () => {
  it("uses the given sizes when they match the count", () => {
    expect(paneSizes([0.7, 0.3], 2)).toEqual([0.7, 0.3]);
  });

  it("falls back to equal shares", () => {
    expect(paneSizes(undefined, 4)).toEqual([0.25, 0.25, 0.25, 0.25]);
    expect(paneSizes([1], 2)).toEqual([0.5, 0.5]);
  });
});

describe("SplitLayout", () => {
  it("puts one Helix splitter between the panes", () => {
    const { el, gutter } = setup();
    expect(el.querySelectorAll(".content")).toHaveLength(2);
    expect(el.querySelectorAll("hx-splitter")).toHaveLength(1);
    expect(gutter.getAttribute("role")).toBe("separator");
    expect(gutter.getAttribute("aria-orientation")).toBe("vertical");
    expect(gutter.getAttribute("aria-label")).toBe("Resize split");
  });

  it("moves by 2 percent with an arrow key and by 10 with Shift", () => {
    const { key } = setup([0.3, 0.7]);
    expect(key("ArrowRight")).toBeCloseTo(0.32);
    expect(key("ArrowLeft")).toBeCloseTo(0.3);
    expect(key("ArrowRight", true)).toBeCloseTo(0.4);
    expect(key("ArrowLeft", true)).toBeCloseTo(0.3);
  });

  it("takes the up and down arrows when stacked", () => {
    const { key, gutter, log } = setup([0.5, 0.5], "column");
    expect(gutter.getAttribute("aria-orientation")).toBe("horizontal");
    key("ArrowRight", true);
    expect(log).toEqual([]);
    expect(key("ArrowDown")).toBeCloseTo(0.52);
    expect(key("ArrowUp", true)).toBeCloseTo(0.42);
  });

  it("resizes by the share the pointer is dragged, down to a tenth per pane", () => {
    const { pointer, last } = setup();
    // Unmeasured in jsdom: the panes share 1000 px.
    pointer("pointerdown", 500);
    pointer("pointermove", 700);
    expect(last()).toBeCloseTo(0.7);
    pointer("pointermove", 2000);
    expect(last()).toBeCloseTo(0.9);
    pointer("pointermove", -2000);
    expect(last()).toBeCloseTo(0.1);
  });

  it("measures the new axis when the direction flips without a resize", () => {
    const { el, pointer, flip, last } = setup();
    const layout = el.querySelector("app-split-layout")!;
    Object.defineProperty(layout, "offsetWidth", { value: 1400 });
    Object.defineProperty(layout, "offsetHeight", { value: 700 });
    flip("column");
    pointer("pointerdown", 350);
    pointer("pointermove", 420);
    expect(last()).toBeCloseTo(0.6);
    pointer("pointerup", 420);
    flip("row");
    pointer("pointerdown", 840);
    pointer("pointermove", 980);
    expect(last()).toBeCloseTo(0.7);
  });
});
