// @vitest-environment jsdom
import { TestBed, getTestBed } from "@angular/core/testing";
import { BrowserTestingModule, platformBrowserTesting } from "@angular/platform-browser/testing";
import { beforeAll, beforeEach, describe, expect, it } from "vitest";
import type { BoardLane } from "../core/board-lanes";
import {
  dialogOf,
  expectFocusInside,
  focusOpener,
  press,
} from "../ui/dialog-shell/dialog-contract";
import { BoardLaneRemoveDialog } from "./board-lane-remove-dialog";
import { overrideEditors } from "./settings-editors.mock";

const LANES: BoardLane[] = [
  { id: "todo", name: "Todo" },
  { id: "doing", name: "Doing" },
  { id: "done", name: "Done" },
];

beforeAll(() => {
  getTestBed().initTestEnvironment(BrowserTestingModule, platformBrowserTesting());
});

beforeEach(() => {
  TestBed.resetTestingModule();
  overrideEditors();
  document.body.replaceChildren();
});

function setup(lane: BoardLane, lanes = LANES, count = 3, kept = 0) {
  const opener = focusOpener();
  const f = TestBed.createComponent(BoardLaneRemoveDialog);
  f.componentRef.setInput("lane", lane);
  f.componentRef.setInput("lanes", lanes);
  f.componentRef.setInput("count", count);
  f.componentRef.setInput("kept", kept);
  const cancelled: number[] = [];
  const confirmed: string[] = [];
  f.componentInstance.cancelled.subscribe(() => cancelled.push(1));
  f.componentInstance.confirmed.subscribe((t) => confirmed.push(t));
  document.body.append(f.nativeElement);
  f.detectChanges();
  return {
    f,
    opener,
    cancelled,
    confirmed,
    root: f.nativeElement as HTMLElement,
  };
}

describe("BoardLaneRemoveDialog", () => {
  it("is a dialog shell that offers the first other lane by default", () => {
    const { root } = setup(LANES[0]!);
    expect(root.querySelector("app-dialog-shell")).not.toBeNull();
    expect(dialogOf(root).getAttribute("aria-label") ?? root.textContent).toContain(
      "Remove lane Todo",
    );
    expect(root.textContent).toContain("Move 3 spaces to Doing");
    expectFocusInside(root);
  });

  it("keeps the keyboard contract: Escape cancels and the focus returns to the opener", () => {
    const { f, root, opener, cancelled } = setup(LANES[0]!);
    expectFocusInside(root);
    press("Escape");
    expect(cancelled).toHaveLength(1);
    f.destroy();
    expect(document.activeElement).toBe(opener);
  });

  it("confirms the target lane, the first of the others without a choice", () => {
    const { root, confirmed } = setup(LANES[1]!);
    root.querySelector<HTMLButtonElement>("button.confirm")!.click();
    expect(confirmed).toEqual(["todo"]);
  });

  it("names the spaces that keep their id on an unreachable machine", () => {
    const { root } = setup(LANES[0]!, LANES, 1, 2);
    expect(root.textContent).toContain("Move 1 space to Doing");
    expect(root.textContent).toContain("2 on a machine that is not reachable keep their lane id");
  });

  it("cancels with Escape and the Cancel button, and cannot remove the last lane", () => {
    const { root, cancelled, confirmed } = setup(LANES[0]!);
    press("Escape");
    root.querySelector<HTMLButtonElement>("button.cancel")!.click();
    expect(cancelled).toHaveLength(2);
    expect(confirmed).toEqual([]);

    const last = setup(LANES[0]!, [LANES[0]!]);
    expect(last.root.querySelector<HTMLButtonElement>("button.confirm")!.disabled).toBe(true);
  });
});
